import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import selection_diagnosis as diagnosis


class DiagnosisTests(unittest.TestCase):
    def test_rejects_an_unsealed_study_before_writing_any_candidates(self):
        with tempfile.TemporaryDirectory() as temp:
            output = Path(temp) / "output"
            result = subprocess.run(
                [
                    sys.executable,
                    "-B",
                    Path(__file__).with_name("selection_diagnosis.py"),
                    "--archive",
                    Path(temp) / "study",
                    "--out",
                    output,
                ],
                check=False,
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("missing lock", result.stderr)
            self.assertFalse(output.exists())

    def test_tampered_stage_lock_is_not_its_own_authority(self):
        with tempfile.TemporaryDirectory() as temp:
            study = Path(temp)
            (study / "baseline.lock").write_text('{"sha256":"new"}')
            with self.assertRaisesRegex(ValueError, "changed lock"):
                diagnosis.validate_archive(study)

    def test_owner_from_source_disambiguates_an_unqualified_pytest_name(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp)
            (path / "base").mkdir()
            (path / "base/test_a.py").write_text(
                "class TestA:\n    def test_same(self): pass\n"
                "class TestB:\n    @decorate\n    def test_same(self): pass\n"
            )
            group = ".::test_a.py::TestB::test_same"
            ids = [".::test_a.py::TestA::test_same", group + "[2]", group + "[20]"]
            full = [{"id": i, "method": "test_same"} for i in ids]
            row = {"name": "test_same", "path": "test_a.py", "line": 5}
            inventory = diagnosis.Inventory("pytest", full, path, "fault")
            self.assertEqual(inventory.match(row), ("unique", ids[1:]))
            self.assertEqual(inventory.match(dict(row, line=4)), ("unique", ids[1:]))
            self.assertEqual(
                inventory.match(dict(row, name="TestA::test_same")), ("missing", [])
            )
            self.assertEqual(inventory.match(dict(row, line=30))[0], "unverified")

    def test_same_short_owner_in_two_namespaces_stays_ambiguous(self):
        ids = ["tests/T.csproj::" + owner + ".Suite::Run" for owner in ("A", "B")]
        full = [{"id": i, "method": "Run"} for i in ids]
        row = {"name": "Suite::Run", "path": "tests/Suite.cs", "line": 7}
        inventory = diagnosis.Inventory("dotnet", full)
        self.assertEqual(inventory.match(row), ("ambiguous", ids))
        self.assertEqual(
            inventory.match(dict(row, path="other/Suite.cs")), ("missing", [])
        )

    def test_duplicate_case_and_missing_candidate_file_fail_closed(self):
        row = {"id": ".::.::TestCase", "method": "TestCase"}
        with self.assertRaisesRegex(ValueError, "duplicate"):
            diagnosis.Inventory("go", [row, row])
        with (
            tempfile.TemporaryDirectory() as temp,
            self.assertRaisesRegex(ValueError, "missing"),
        ):
            diagnosis.require_snapshots(Path(temp), ["X01-fault"])

    def test_go_package_and_node_file_are_part_of_identity(self):
        for runner, paths in (
            ("go", ["one", "two"]),
            ("node", ["one/a.js", "two/a.js"]),
        ):
            ids = [f".::{path}::TestOne" for path in paths]
            inventory = diagnosis.Inventory(
                runner, [{"id": i, "method": "TestOne"} for i in ids]
            )
            row = {
                "name": "TestOne",
                "path": "one/a.js" if runner == "node" else "one/a_test.go",
            }
            self.assertEqual(inventory.match(row), ("unique", ids[:1]))

    def test_release_cutoff_and_default_commands_use_different_positions(self):
        location = {"name": "test_one", "path": "test_a.py", "line": 3}
        rows = [{"listed": True, "rank": 4, "list": "likely_tests", "row": location}]
        self.assertEqual(diagnosis.retrieval(rows), {"any": True, "first_three": False})
        self.assertEqual(
            diagnosis.retrieval([dict(rows[0], rank=1, list="without_command")]),
            {"any": True, "first_three": False},
        )
        self.assertTrue(
            diagnosis.retrieval([dict(rows[0], rank=1, list="tests")])["first_three"]
        )

    def test_output_cannot_touch_a_frozen_stage(self):
        with tempfile.TemporaryDirectory() as temp:
            study = Path(temp)
            with self.assertRaisesRegex(ValueError, "diagnosis directory"):
                diagnosis.collect(study, study / "s3" / "new")
