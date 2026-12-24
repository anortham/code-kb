"""Check the selected Vitest method on ES modules and CommonJS, outside the holdout."""

import argparse
import json
import os
from pathlib import Path
import shlex
import subprocess
import tempfile

from selection_evidence import Probe, prepare_project
from selection_holdout import verify_extractor, verify_release


def verify_runner(root, runner, args, expected):
    result = subprocess.run(
        ["node", runner, *args, "--reporter=json"], cwd=root,
        capture_output=True, text=True, encoding="utf8", timeout=60,
    )
    if not result.stdout:
        raise ValueError(result.stderr)
    report = json.loads(result.stdout)
    actual = sorted((test["title"], test["status"]) for suite in report["testResults"]
                    for test in suite["assertionResults"])
    if actual != sorted(expected.items()) or result.returncode != int("failed" in expected.values()):
        raise ValueError(f"Unexpected test results {actual} / {result.stderr}")


def check(binary, runner, root, ext, esm):
    path = f"logic.{ext}"
    test = f"logic.test.{ext}"
    source = (
        "const up = x => x;\nconst table = { hot: up, cold: up };\n"
        + ("export " if esm else "") + "function route(key) { return table[key](1); }\n"
        + ("" if esm else "module.exports = {route};\n")
    )
    load = (f"import {{route}} from './{path}';" if esm else f"const {{route}} = require('./{path}');")
    files = {
        "package.json": '{"scripts":{"test":"vitest run"}}',
        "fees.js": "exports.extra = x => x + 7;\n",
        path: source,
        test: (
            "import {test,expect} from 'vitest';\n" + load + "\n"
            "test('warm', () => expect(route('hot')).toBe(1));\n"
            "test('cold', () => expect(route('cold')).toBe(1));\n"
        ),
    }
    probe = Probe("dispatch", "node", files, {"warm"}, path, "hot: up",
                  "hot: x => x + 1", "hot: x => x", ("cold",))
    prepare_project(root, probe)
    for edit, changes in probe.variants():
        (root / path).write_text(source, encoding="utf8")
        for name, content in changes.items():
            (root / name).write_text(content, encoding="utf8")
        outcome = "failed" if edit == "fault" else "passed"
        verify_runner(root, runner, ["run", test], {"warm": outcome, "cold": "passed"})
        result = json.loads(subprocess.check_output(
            [binary, "--root", root, "--json", "blast-radius", "--tests-only"],
            text=True, encoding="utf8", timeout=60,
        ))
        if edit in ("base", "unrelated"):
            if result["tests"]:
                raise ValueError(result)
            continue
        if [row["name"] for row in result["tests"]] != ["warm"]:
            raise ValueError(result)
        command = result["tests"][0]["command"]
        args = shlex.split(command)
        if args != ["npx", "vitest", "run", test, "-t", "warm"]:
            raise ValueError(command)
        verify_runner(root, runner, args[2:], {"warm": outcome, "cold": "skipped"})
        print(json.dumps(dict(extension=ext, esm=esm, edit=edit, command=command,
                              warm=outcome, cold="skipped")), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("extractor", type=Path)
    parser.add_argument("runner_root", type=Path)
    parser.add_argument("--release", help="Check a published Windows x64 extractor by version")
    options = parser.parse_args()
    if options.release:
        verify_release(options.extractor, options.release)
    else:
        verify_extractor(options.extractor)
    os.environ["JULIE_EXTRACT_BIN"] = str(options.extractor.resolve(strict=True))
    vitest = (options.runner_root / "node_modules/vitest/vitest.mjs").resolve(strict=True)
    for module in (False, True):
        for extension in ("js", "jsx", "ts", "tsx"):
            with tempfile.TemporaryDirectory(dir=options.runner_root.resolve()) as temp:
                check(options.binary.resolve(strict=True), vitest, Path(temp), extension, module)
