"""Measure test selection on generated development projects."""

from dataclasses import dataclass
import argparse
import json
import os
import re
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from precision_runner import intended_ids, run_inventory

IDS = {f".::tests/test_{name}.py::test_{name}" for name in ("direct", "alias")}
RATES = "tariffs/rates.py"


def project_files(stub, rival):
    files = {
        "pyproject.toml": "[project]\nname='tariffs'\nversion='1.0'\n",
        "tariffs/__init__.py": "from .rates import *\n",
        RATES: "__all__ = ['charge']\n\ndef charge(units: int) -> int:\n    return units * 2\n",
        "fees.py": "def surcharge(units):\n    return units + 7\n",
        "tests/test_direct.py": (
            "from tariffs.rates import charge\n\ndef test_direct():\n    assert charge(3) == 6\n"
        ),
        "tests/test_alias.py": (
            "import tariffs as quote\n\ndef test_alias():\n    assert quote.charge(5) == 10\n"
        ),
    }
    if stub:
        files["tariffs/rates.pyi"] = "def charge(units: int) -> int: ...\n"
    if rival:
        files["tariffs/other.py"] = "def charge(units: int) -> int:\n    return units * 7\n"
    return files


def check_inventory(run, expected):
    actual = [(row["id"], row["outcome"]) for row in run["cases"]]
    exit_code = int("failed" in expected.values())
    if run["exit"] != exit_code or sorted(actual) != sorted(expected.items()):
        raise ValueError(f"Expected {expected}, got {run}")


@dataclass
class Probe:
    name: str
    runner: str
    files: dict[str, str]
    affected: set[str]
    target: str
    original: str
    fault: str
    valid: str
    unaffected: tuple[str, ...] = ()

    def variants(self):
        source = self.files[self.target]
        if source.count(self.original) != 1:
            raise ValueError(self.name)
        yield "base", {}
        yield "fault", {self.target: source.replace(self.original, self.fault)}
        yield "valid", {self.target: source.replace(self.original, self.valid)}
        path = {"pytest": "fees.py", "go": "fees.go", "node": "fees.js"}[self.runner]
        yield "unrelated", {path: self.files[path].replace("+ 7", "+ 9")}


def python_probes():
    for stub in (False, True):
        for rival in (False, True):
            yield Probe(
                f"imports-stub-{stub}-rival-{rival}", "pytest", project_files(stub, rival),
                IDS, RATES, "* 2", "* 3", "+ units",
            )
        files = project_files(stub, False)
        files.pop("tests/test_alias.py")
        files["tests/test_direct.py"] = (
            "from tariffs.rates import charge\n\ndef subtotal():\n    return charge(3)\n"
            "\ndef test_direct():\n    assert subtotal() == 6\n"
        )
        yield Probe(
            f"helper-stub-{stub}", "pytest", files, {".::tests/test_direct.py::test_direct"},
            RATES, "* 2", "* 3", "+ units",
        )
    price = "class Price:\n    def total(self):\n        return 12\n"
    field = (
        "\ndef make_price() -> Price:\n    return Price()\n\n"
        "class Base:\n    rate: Price = make_price()\n\nclass Cart(Base):\n    pass\n"
    )
    attribute = (
        "class Price:\n    amount = 12\n\n    @property\n"
        "    def total(self):\n        return self.amount\n"
    )
    for name, source, setup, call in [
        ("inline", price, "", "Price().total()"),
        ("local", price, "item = Price()", "item.total()"),
        ("field", price + field, "item = Cart()", "item.rate.total()"),
        ("typed", price + field, "item: Cart = Cart()", "item.rate.total()"),
        (
            "loader", price + "    def load(self):\n        return self.total()\n" + field,
            "item = Cart()", "item.rate.load()",
        ),
        ("attribute", attribute, "item = Price()", "item.total"),
    ]:
        for rival in (False, True):
            files = {
                "pyproject.toml": "[tool.pytest.ini_options]\n",
                "fees.py": "def surcharge(n):\n    return n + 7\n",
                "price.py": source,
                "test_price.py": (
                    f"from price import {'Cart' if field in source else 'Price'}\n\n"
                    f"def test_price():\n    {setup}\n    assert {call} == 12\n"
                ),
            }
            if rival:
                other = attribute if name == "attribute" else price
                files["other.py"] = other.replace("Price", "Fee").replace("12", "17")
            change = ("amount = 12", "cost = 12", "amount = 6 + 6") if name == "attribute" else (
                "return 12", "return 13", "return 6 + 6",
            )
            yield Probe(f"{name}-rival-{rival}", "pytest", files,
                        {".::test_price.py::test_price"}, "price.py", *change)


def go_probes():
    for mode in ("inline", "local", "qualified", "wrapper"):
        for rival in (False, True):
            imported = mode in ("qualified", "wrapper")
            package = "rates" if imported else "cart"
            path = "rates/price.go" if imported else "price.go"
            function = ("func Total() int" if mode == "wrapper" else
                        "type Price struct{}\nfunc (Price) Total() int")
            call = {"inline": "(Price{}).Total()", "local": "item.Total()",
                    "qualified": "(r.Price{}).Total()", "wrapper": "Quote()"}[mode]
            setup = "item := Price{}\n" if mode == "local" else ""
            binding = 'import r "example.org/cart/rates"\n'
            files = {
                "go.mod": "module example.org/cart\n\ngo 1.21\n",
                "fees.go": "package cart\nfunc fee(n int) int { return n + 7 }\n",
                path: f"package {package}\n{function} {{ return 12 }}\n",
                "price_test.go": (
                    'package cart\nimport "testing"\n'
                    + (binding if mode == "qualified" else "")
                    + f'func TestPrice(t *testing.T) {{\n{setup}if {call} != 12 {{ t.Fatal("price") }}\n}}\n'
                ),
            }
            if mode == "wrapper":
                files["quote.go"] = "package cart\n" + binding + "func Quote() int { return r.Total() }\n"
            if rival:
                files["other/price.go"] = f"package other\n{function} {{ return 17 }}\n"
            yield Probe(f"go-{mode}-rival-{rival}", "go", files, {".::.::TestPrice"},
                        path, "return 12", "return 13", "return 6 + 6")


def node_probes():
    for configured in (False, True):
        files = {
            "package.json": '{"scripts":{"test":"node --test"}}' if configured else "{}",
            "fees.js": "exports.fee = n => n + 7;\n",
            "price.js": (
                "function rate() { return 12; }\nfunction fee() { return 13; }\n"
                "const prices = { normal: rate, other: rate };\n"
                "function quote(key) { return prices[key](); }\nmodule.exports = { quote };\n"
            ),
            "price.test.js": (
                "const test = require('node:test');\nconst assert = require('node:assert/strict');\n"
                "const { quote } = require('./price');\n"
                "test('normal', () => assert.equal(quote('normal'), 12));\n"
                "test('other', () => assert.equal(quote('other'), 12));\n"
            ),
        }
        yield Probe(f"node-configured-{configured}", "node", files, {".::price.test.js::test::normal"},
                    "price.js", "normal: rate", "normal: fee", "normal: () => rate()",
                    (".::price.test.js::test::other",))
        direct = files.copy()
        direct["price.js"] = "function quote() { return 12; }\nmodule.exports = { quote };\n"
        direct["price.test.js"] = files["price.test.js"].split("test('other'")[0]
        yield Probe(
            f"node-direct-{configured}", "node", direct, {".::price.test.js::test::normal"},
            "price.js", "return 12", "return 13", "return 6 + 6",
        )


def probes():
    yield from python_probes()
    yield from go_probes()
    yield from node_probes()


def runner_command(command):
    # POSIX double quotes consume the escape on the end anchor. shlex keeps it.
    return re.sub(
        r'^node --test-name-pattern "(\^[a-zA-Z0-9_]+)\\\$" ',
        r'node --test-name-pattern "\1$" ',
        command,
    )


def prepare_project(root, probe):
    for name, source in probe.files.items():
        path = root / name
        path.parent.mkdir(exist_ok=True)
        path.write_text(source, encoding="utf-8")
    for args in (["init", "-q"], ["add", "."], ["commit", "-qm", "base"]):
        subprocess.run(
            ["git", "-c", "user.name=Probe", "-c", "user.email=probe@example.invalid",
             "-c", "core.autocrlf=false", *args],
            cwd=root, check=True, timeout=30,
        )


def measure(binary, root, probe, observe=None):
    case = {"runner": probe.runner}
    prepare_project(root, probe)
    for edit, changes in probe.variants():
        for name, source in changes.items():
            (root / name).write_text(source, encoding="utf-8")
        expected = dict.fromkeys(probe.affected, "failed" if edit == "fault" else "passed")
        expected.update(dict.fromkeys(probe.unaffected, "passed"))
        suite = run_inventory(root, case)
        check_inventory(suite, expected)
        start = time.perf_counter()
        report = json.loads(subprocess.check_output(
            [binary, "--root", root, "--json", "blast-radius", "--tests-only"],
            cwd=root, timeout=60,
        ))
        query_seconds = time.perf_counter() - start
        command_seconds = 0.0
        membership = {}
        for test in report["tests"]:
            command = test["command"]
            invocation = runner_command(command)
            ids = intended_ids(invocation, case, suite["cases"])
            selected = run_inventory(root, case, invocation)
            check_inventory(selected, {key: expected[key] for key in ids})
            command_seconds += selected["seconds"]
            membership[command] = selected["cases"]
        record = {
            "probe": probe.name,
            "edit": edit,
            "files": list(changes),
            "suite": suite["cases"],
            "report": report,
            "membership": membership,
        }
        if observe:
            record.update(query_seconds=query_seconds, suite_seconds=suite["seconds"],
                          command_seconds=command_seconds)
            observe(binary, root, probe, record)
        print(json.dumps(record), flush=True)
        for name in changes:
            (root / name).write_text(probe.files[name], encoding="utf-8")


def check_selection(binary, root, probe, record):
    relevant = record["edit"] in ("fault", "valid")
    expected = sorted(probe.affected) if relevant else []
    actual = sorted(case["id"] for cases in record["membership"].values() for case in cases)
    report = record["report"]
    if (actual != expected or len(report["tests"]) != len(record["membership"])
            or (not relevant and report["broader_commands"])):
        raise ValueError(f"{probe.name} {record['edit']}: expected {expected}, got {actual}")


if __name__ == "__main__":
    os.environ.update(CODE_KB_PYTHON=sys.executable, PYTHONDONTWRITEBYTECODE="1",
                      PYTEST_DISABLE_PLUGIN_AUTOLOAD="1", PYTEST_ADDOPTS="-p no:cacheprovider",
                      GOWORK="off", GOFLAGS="-count=1")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--require-exact", action="store_true",
                        help="Require each affected test exactly once and no unrelated commands")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    for probe in probes():
        with tempfile.TemporaryDirectory() as directory:
            measure(binary, Path(directory), probe, check_selection if args.require_exact else None)
