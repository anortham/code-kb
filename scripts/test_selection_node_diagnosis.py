import json
import os
import shlex
import shutil
import sqlite3
import subprocess
import tempfile
import unittest
from contextlib import closing
from pathlib import Path

import selection_diagnosis as diagnosis
import selection_replay as trial

S3 = trial.OUT / "bin/s3"
S3_SHA = "19e76b518484eeab2e41b35f04f3816741bd2b20172e465fdcbd526eacd31dc0"
CASE = {"runner": "node"}
TARGET_TITLE = "direct target operation"
SIBLING_TITLE = "passing sibling"
ESCAPED_TITLE = "handles a.b (1+2) [3] $4"
NESTED_TITLE = "nested child"
COMMENT_TITLE = "comment decoy"


def write_fixture(folder, module, configured):
    extension = "cjs" if module == "cjs" else "mjs"
    source_path = f"src/operation.{extension}"
    prefix = "export " if module == "esm" else ""
    source = (
        f"{prefix}function apply(value) {{\n  return value;\n}}\n"
        f"{prefix}function untouched(value) {{\n  return value * 2;\n}}\n"
    )
    if module == "cjs":
        source += "module.exports = { apply, untouched };\n"

    def imports(relative, names="apply"):
        path = relative + source_path
        if module == "cjs":
            return (
                "const assert = require('node:assert/strict');\n"
                "const test = require('node:test');\n"
                f"const {{ {names} }} = require('{path}');\n"
            )
        return (
            "import assert from 'node:assert/strict';\n"
            "import test from 'node:test';\n"
            f"import {{ {names} }} from '{path}';\n"
        )

    def example(title, assertion):
        return f"test('{title}', () => {{ assert.equal({assertion}); }});\n"

    def write(path, text):
        file = folder / "base" / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text, encoding="utf-8")

    script = {"test": "node --test"}
    write(
        "package.json",
        json.dumps(
            {
                "name": "node-selection-diagnosis",
                "scripts": script if configured else {},
            }
        ),
    )
    write(source_path, source)
    write(
        f"tests/operation.test.{extension}",
        imports("../", "apply, untouched")
        + f"// test('{COMMENT_TITLE}', () => apply(7));\n"
        + example(TARGET_TITLE, "apply(7), 7")
        + example(SIBLING_TITLE, "untouched(2), 4")
        + example(ESCAPED_TITLE, "apply(3), 3")
        + example(r"line\nseparator", "apply(4), 4")
        + "test('nested parent', async (t) => {\n  await t."
        + example(NESTED_TITLE, "apply(5), 5")
        + "});\n",
    )
    write(
        f"tests/local-lookalike.test.{extension}",
        imports("../").splitlines()[-1] + "\n"
        "function test(title, callback) { callback(); }\n"
        "test('local lookalike decoy', () => { if (false) apply(1); });\n",
    )
    for suffix in ("a", "b"):
        write(
            f"tests/duplicate-{suffix}.test.{extension}",
            imports("../") + example("duplicate title", "apply(1), 1"),
        )
    for name, title in (
        ("child", "nested package direct call"),
        ("competing", "competing runner case"),
    ):
        package = {"name": "node-" + name, "scripts": script}
        if name == "competing":
            package["devDependencies"] = {"jest": "^30"}
        write(f"packages/{name}/package.json", json.dumps(package))
        write(
            f"packages/{name}/tests/{name}.test.{extension}",
            imports("../../../") + example(title, "apply(9), 9"),
        )
    overlay = folder / "fault" / source_path
    overlay.parent.mkdir(parents=True)
    overlay.write_text(
        source.replace("return value;", "return value + 1;", 1), encoding="utf-8"
    )
    return f"tests/operation.test.{extension}"


def observe(folder, variant):
    with trial.snapshot(folder, variant) as root:
        actual = trial.run_inventory(root, CASE)
    return {
        "exit": actual["exit"],
        "cases": sorted(actual["cases"], key=lambda row: row["id"]),
    }


def inspect_selection(folder):
    with trial.snapshot(folder, "fault") as root:
        env = diagnosis.probe_environment(trial.ROOT / ".tools/julie-extract")
        page = json.loads(
            trial.call(
                root,
                S3,
                "blast-radius",
                "--tests-only",
                "--json",
                "--limit",
                "200",
                env=env,
            )
        )
        database = (root / ".code-kb/artifact.db").as_uri() + "?mode=ro"
        with closing(sqlite3.connect(database, uri=True)) as db:
            db.row_factory = sqlite3.Row
            facts = [
                dict(r)
                for r in db.execute("""
                SELECT path, name, kind, start_line, is_test, test_container, signature,
                       json_extract(metadata_json,'$.source') AS source
                FROM symbols WHERE path LIKE 'tests/%' OR path LIKE 'packages/%/tests/%'
                ORDER BY path, start_line, name, kind
            """)
            ]
    return {"selection": page, "facts": facts}


def run_displayed(folder, full, path, command):
    words = shlex.split(command)
    trial.require(
        words == ["node", "--test-name-pattern", r"^direct target operation\$", path],
        "unexpected Node selector",
    )
    try:
        trial.intended_ids(command, CASE, full["cases"])
    except ValueError as error:
        rejection = str(error)
    else:
        rejection = None
    with trial.snapshot(folder, "fault") as root:
        run = subprocess.run(
            words, cwd=root, capture_output=True, text=True, timeout=30, check=False
        )
    return {
        "rejection": rejection,
        "argv": words,
        "exit": run.returncode,
        "stdout": run.stdout,
        "stderr": run.stderr,
    }


def method_controls(folder, full):
    controls = []
    for item in full["cases"]:
        path = item["id"].split("::")[1]
        title = item["method"]
        if not path.startswith("tests/") or title == path or not title.isprintable():
            continue
        row = {"name": title, "path": path}
        check = diagnosis.method_check(CASE, full, row, [item["id"]], None)
        with trial.snapshot(folder, "fault") as root:
            actual = trial.run_inventory(root, CASE, check["command"])
        controls.append(
            {
                "method": title,
                "path": path,
                **check,
                "actual": actual,
                "exact": trial.exact(check["ids"], full, actual),
            }
        )
    return controls


def collect_node_diagnosis(output):
    if S3.is_file():
        trial.require(trial.digest(S3.read_bytes()) == S3_SHA, "wrong S3 binary")
    pairs = {}
    with (output / "node.jsonl").open("x", encoding="utf-8") as log:
        for module in ("cjs", "esm"):
            pairs[module] = {}
            for variant in ("configured", "scriptless"):
                folder = output / "projects" / f"{module}-{variant}"
                path = write_fixture(folder, module, variant == "configured")
                base = observe(folder, "base")
                full = observe(folder, "fault")
                trial.compare_inventory(base, full)
                result = {
                    "control": module,
                    "variant": variant,
                    "path": path,
                    "base": base,
                    "full": full,
                    "method_controls": method_controls(folder, full),
                }
                pairs[module][variant] = result
                if S3.is_file():
                    result.update(inspect_selection(folder))
                    page = result["selection"]
                    (target,) = [
                        r
                        for r in page["tests"] + page["without_command"]
                        if r["path"] == path and r["name"] == TARGET_TITLE
                    ]
                    result["target"] = target
                    command = pairs[module]["configured"]["target"]["command"]
                    result["literal"] = run_displayed(folder, full, path, command)
                log.write(trial.encode(result) + "\n")
    return {"pairs": pairs}


@unittest.skipUnless(shutil.which("node"), "Node is unavailable")
class NodeSelectionDiagnosisTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        destination = os.environ.get("CODE_KB_NODE_DIAG_DIR")
        if destination:
            output = Path(destination).resolve()
            trial.require(
                output.is_relative_to((trial.OUT / "diagnosis").resolve()),
                "use a private diagnosis directory",
            )
            output.mkdir(parents=True, exist_ok=False)
        else:
            temp = tempfile.TemporaryDirectory(prefix="node-selection-")
            cls.addClassCleanup(temp.cleanup)
            output = Path(temp.name)
        cls.result = collect_node_diagnosis(output)

    def test_runner_executes_the_same_registered_cases_without_a_package_script(self):
        for pair in self.result["pairs"].values():
            configured, scriptless = pair["configured"], pair["scriptless"]
            for state, code in (("base", 0), ("full", 1)):
                self.assertEqual(configured[state], scriptless[state])
                self.assertEqual(configured[state]["exit"], code)
                self.assertEqual(len(configured[state]["cases"]), 10)
            outcomes = {r["method"]: r["outcome"] for r in configured["full"]["cases"]}
            self.assertEqual(outcomes[TARGET_TITLE], "failed")
            self.assertEqual(outcomes[SIBLING_TITLE], "passed")
            self.assertIn("line\nseparator", outcomes)
            self.assertNotIn("local lookalike decoy", outcomes)

    @unittest.skipUnless(S3.is_file(), "frozen S3 executable missing")
    def test_manifest_changes_the_command_while_facts_and_link_stay_fixed(self):
        for pair in self.result["pairs"].values():
            configured, scriptless = pair["configured"], pair["scriptless"]
            self.assertTrue(configured["target"]["command"])
            self.assertIsNone(scriptless["target"]["command"])
            self.assertEqual(configured["facts"], scriptless["facts"])
            self.assertEqual(
                configured["target"]["evidence"], scriptless["target"]["evidence"]
            )
            for item in pair.values():
                (evidence,) = item["target"]["evidence"]
                self.assertEqual(
                    (evidence["binding"], evidence["relation"]), ("proven", "direct")
                )
                raw = item["literal"]
                self.assertEqual(
                    raw["rejection"], "broad command has no method-level identity"
                )
                self.assertEqual(raw["exit"], 0)
                self.assertNotIn(TARGET_TITLE, raw["stdout"])
                self.assertRegex(raw["stdout"], r"\btests\s+0\b")
                (target,) = [
                    r for r in item["method_controls"] if r["method"] == TARGET_TITLE
                ]
                self.assertTrue(target["exact"])
                self.assertEqual(target["actual"]["exit"], 1)

    @unittest.skipUnless(S3.is_file(), "frozen S3 executable missing")
    def test_real_imports_local_lookalikes_and_package_boundaries(self):
        for pair in self.result["pairs"].values():
            for item in pair.values():
                facts = item["facts"]
                (direct,) = [
                    f
                    for f in facts
                    if f["path"] == item["path"]
                    and f["kind"] == "import"
                    and f["name"] == "test"
                ]
                self.assertEqual(direct["source"], "node:test")
                self.assertIn("node:test", direct["signature"])
                self.assertFalse(
                    any(
                        f["path"] == item["path"] and f["start_line"] == 4
                        for f in facts
                    )
                )
                local = [
                    f
                    for f in facts
                    if "local-lookalike" in f["path"] and f["name"] == "test"
                ]
                self.assertEqual([f["kind"] for f in local], ["function"])
                self.assertTrue(
                    any("local-lookalike" in r["id"] for r in item["full"]["cases"])
                )
                page = item["selection"]
                rows = page["tests"] + page["without_command"]
                self.assertFalse(any("local-lookalike" in r["path"] for r in rows))
                for title, count in (
                    (NESTED_TITLE, 1),
                    (ESCAPED_TITLE, 1),
                    ("duplicate title", 2),
                    ("nested package direct call", 1),
                    ("competing runner case", 1),
                ):
                    self.assertEqual(sum(f["name"] == title for f in facts), count)
                    self.assertEqual(
                        sum(r["method"] == title for r in item["full"]["cases"]), count
                    )
                    self.assertEqual(sum(r["name"] == title for r in rows), count)
                commands = {r["name"]: r["command"] for r in page["tests"]}
                self.assertTrue(
                    commands["nested package direct call"].startswith(
                        "cd packages/child && node "
                    )
                )
                self.assertTrue(
                    commands["competing runner case"].startswith(
                        "cd packages/competing && npx jest "
                    )
                )

    def test_controls_check_observed_membership_in_both_module_formats(self):
        for module, pair in self.result["pairs"].items():
            for variant, item in pair.items():
                with self.subTest(module=module, variant=variant):
                    controls = item["method_controls"]
                    self.assertEqual(len(controls), 6)
                    duplicates = [
                        c for c in controls if c["method"] == "duplicate title"
                    ]
                    self.assertEqual(len({c["path"] for c in duplicates}), 2)
                    for control in controls:
                        if control["method"] == NESTED_TITLE:
                            self.assertFalse(control["exact"])
                            self.assertEqual(control["actual"]["cases"], [])
                        else:
                            self.assertTrue(control["exact"])
                            self.assertEqual(
                                control["actual"]["exit"],
                                int(control["method"] != SIBLING_TITLE),
                            )
