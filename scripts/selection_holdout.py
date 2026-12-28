"""Freeze independent inputs before changing reference resolution."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from selection_evidence import Probe, measure

LOCK = Path(__file__).resolve().parents[1] / "evals/test-selection/evidence/inputs.json"


def projects():
    fractions = (Path(os.__file__).parent / "fractions.py").read_text(encoding="utf8")
    for name, files, body, original, fault, valid in [
        ("stub", {
            "ledger/__init__.py": "",
            "ledger/units.py": "def adjust(n):\n    return n - 4\n",
            "ledger/units.pyi": "def adjust(n: int) -> int: ...\n",
        }, "from ledger.units import adjust\n\ndef test_amount():\n    assert adjust(9) == 5",
         "n - 4", "n - 3", "n + (-4)"),
        ("fraction", {"ratio.py": fractions},
         "from ratio import Fraction\n\ndef test_amount():\n    assert Fraction(5, 8).limit_denominator(10) == Fraction(5, 8)",
         "return Fraction(self)", "return Fraction(0)", "return Fraction(self.numerator, self.denominator)"),
        ("field", {"office.py": "class Bank:\n    def balance(self):\n        return 31\n\ndef create() -> Bank:\n    return Bank()\n\nclass Branch:\n    account: Bank = create()\n\nclass Office(Branch):\n    pass\n"},
         "from office import Office\n\ndef test_amount():\n    branch = Office()\n    assert branch.account.balance() == 31",
         "return 31", "return 32", "return 30 + 1"),
        ("attribute", {"invoice.py": "class Invoice:\n    tax = 3\n\n    @property\n    def gross(self):\n        return 10 + self.tax\n"},
         "from invoice import Invoice\n\ndef test_amount():\n    bill = Invoice()\n    assert bill.gross == 13",
         "tax = 3", "levy = 3", "tax = 1 + 2"),
    ]:
        target = next(path for path in files if original in files[path])
        files.update({"test_invoice.py": body + "\n", "fees.py": "def unused(x):\n    return x + 7\n",
                      "pyproject.toml": "[tool.pytest.ini_options]\n"})
        yield Probe(name, "pytest", files, {".::test_invoice.py::test_amount"}, target, original, fault, valid)

    goroot = Path(subprocess.check_output(["go", "env", "GOROOT"], text=True).strip())
    geometry = (goroot / "src/image/geom.go").read_text(encoding="utf8")
    for name, path, expression, source, original, fault, valid in [
        ("point", "geom.go", "(Point{X: 3}).Mul(4).X", geometry, "p.X * k", "p.X + k", "k * p.X"),
        ("qualified", "axis/geom.go", "(axis.Point{Y: 6}).Mul(2).Y", geometry, "p.Y * k", "p.Y - k", "k * p.Y"),
        ("wrapper", "axis/grid.go", "Scale(3)", "package axis\nfunc Zoom(n int) int { return n * 4 }\n",
         "n * 4", "n * 3", "4 * n"),
    ]:
        binding = 'import axis "example.net/plot/axis"\n'
        files = {"go.mod": "module example.net/plot\n\ngo 1.23\n", path: source,
                 "fees.go": "package image\nfunc unused(n int) int { return n + 7 }\n",
                 "plot_test.go": 'package image\nimport "testing"\n' + (binding if name == "qualified" else "") +
                 f'func TestGrid(t *testing.T) {{\n if {expression} != 12 {{ t.Fatal("grid") }}\n}}\n'}
        if name == "wrapper":
            files["scale.go"] = "package image\n" + binding + "func Scale(n int) int { return axis.Zoom(n) }\n"
        yield Probe(name, "go", files, {".::.::TestGrid"}, path, original, fault, valid)

    yield Probe("dispatch", "node", {
        "package.json": '{"scripts":{"test":"node --test"}}',
        "fees.js": "exports.extra = x => x + 7;\n",
        "codec.js": "const upper = s => s.toUpperCase();\nconst codecs = { hex: upper, text: upper };\nexports.encode = (k, s) => codecs[k](s);\n",
        "codec.test.js": """const test = require('node:test');
const assert = require('node:assert/strict');
const { encode } = require('./codec');
test('hex', () => assert.equal(encode('hex', 'af'), 'AF'));
test('text', () => assert.equal(encode('text', 'af'), 'AF'));
""",
    }, {".::codec.test.js::test::hex"}, "codec.js", "hex: upper", "hex: String",
        "hex: s => upper(s)", (".::codec.test.js::test::text",))


def color_package():
    goroot = Path(subprocess.check_output(["go", "env", "GOROOT"], text=True).strip())
    files = {path.name: path.read_text(encoding="utf8")
             for path in (goroot / "src/image/color").glob("*.go")}
    files["go.mod"] = "module example.net/color\n\ngo 1.23\n"
    files["fees.go"] = "package color\nfunc unused(n int) int { return n + 7 }\n"
    controls = (
        "YCbCrRoundtrip", "YCbCrToRGBConsistency", "YCbCrGray", "NYCbCrAAlpha",
        "NYCbCrAYCbCr", "CMYKRoundtrip", "CMYKToRGBConsistency", "CMYKGray", "SqDiff",
    )
    return Probe(
        "color-package", "go", files, {".::.::TestPalette"}, "color.go",
        "return i\n", "return 0\n", "return i + 0\n",
        tuple(f".::.::Test{name}" for name in controls),
    )


def manifest(cases):
    return {p.name: dict(runner=p.runner, affected=sorted(p.affected), controls=p.unaffected,
                         variants={edit: {path: hashlib.sha256(src.encode()).hexdigest()
                                          for path, src in (p.files | changes).items()}
                                   for edit, changes in p.variants()}) for p in cases}


def observe(binary, root, probe, record):
    actual = [case["id"] for cases in record["membership"].values() for case in cases]
    expected = probe.affected if record["edit"] in ("fault", "valid") else set()
    record["wrong"] = sorted(set(actual) - expected)
    record["hit"] = bool(expected.intersection(actual))
    record["elapsed"] = record["query_seconds"] + record["command_seconds"]
    if not record["hit"]:
        record["elapsed"] += record["suite_seconds"]
    if record["edit"] != "fault":
        return
    observe_live(binary, root, probe, record)


def observe_live(binary, root, probe, record):
    text = subprocess.check_output(
        [binary, "--root", root, "blast-radius", "--tests-only"],
        cwd=root, text=True, encoding="utf8", timeout=60,
    )
    with tempfile.TemporaryDirectory() as telemetry, subprocess.Popen(
        [binary, "serve", "--root", root], cwd=root, stdin=subprocess.PIPE,
        stdout=subprocess.PIPE, text=True, encoding="utf8",
        env=dict(os.environ, CODE_KB_TELEMETRY_DIR=telemetry),
    ) as child:
        def request(number, method, params):
            packet = dict(jsonrpc="2.0", id=number, method=method, params=params)
            child.stdin.write(json.dumps(packet) + "\n")
            child.stdin.flush()
            return json.loads(child.stdout.readline())["result"]

        try:
            request(1, "initialize", dict(protocolVersion="2024-11-05", capabilities={},
                                         clientInfo=dict(name="selection", version="1")))
            args = dict(name="blast_radius", arguments=dict(project_root=str(root), tests_only=True))
            record["warm_ms"] = []
            record["rss"] = []
            for number in range(2, 8):
                start = time.perf_counter()
                response = request(number, "tools/call", args)
                elapsed = 1000 * (time.perf_counter() - start)
                if response.get("isError") or response["content"][0]["text"].strip() != text.strip():
                    raise ValueError(f"CLI and MCP differ for {probe.name}: {response} / {text}")
                if number > 2:
                    record["warm_ms"].append(elapsed)
                if os.name == "nt" and number in (2, 7):
                    record["rss"].append(int(subprocess.check_output([
                        "powershell.exe", "-NoProfile", "-Command",
                        f"(Get-Process -Id {child.pid}).WorkingSet64",
                    ], timeout=10)))
        finally:
            child.kill()
            child.wait()


def verify_release(path, version):
    pins = json.loads(LOCK.with_name("julie-releases.json").read_text())
    if hashlib.sha256(path.read_bytes()).hexdigest() != pins[version]["windows_x64_sha256"]:
        raise ValueError(f"Expected the published Windows x64 Julie {version} executable")


def verify_extractor(path):
    pins = [json.loads(LOCK.with_name(name).read_text())["windows_debug_sha256"]
            for name in ("julie-research.json", "julie-research-v2.json")]
    if hashlib.sha256(path.read_bytes()).hexdigest() not in pins:
        raise ValueError("Unverified research extractor")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--freeze", action="store_true")
    group.add_argument("--binary", type=Path)
    parser.add_argument("--color-package", action="store_true")
    parser.add_argument("--research-extractor", type=Path)
    args = parser.parse_args()
    if args.research_extractor:
        verify_extractor(args.research_extractor)
        os.environ["JULIE_EXTRACT_BIN"] = str(args.research_extractor.resolve(strict=True))
    else:
        os.environ.pop("JULIE_EXTRACT_BIN", None)
    cases = [color_package()] if args.color_package else list(projects())
    lock = LOCK.with_name("color.json") if args.color_package else LOCK
    data = json.dumps(manifest(cases), sort_keys=True, indent=2) + "\n"
    if args.freeze:
        with lock.open("x", encoding="utf8") as out:
            out.write(data)
    else:
        if lock.read_text(encoding="utf8") != data:
            raise ValueError("Evaluation inputs differ from the lock")
        os.environ.update(CODE_KB_PYTHON=sys.executable, PYTHONDONTWRITEBYTECODE="1",
                          PYTEST_DISABLE_PLUGIN_AUTOLOAD="1", PYTEST_ADDOPTS="-p no:cacheprovider",
                          GOWORK="off", GOFLAGS="-count=1")
        for project in cases:
            with tempfile.TemporaryDirectory() as directory:
                measure(args.binary.resolve(strict=True), Path(directory), project, observe)
