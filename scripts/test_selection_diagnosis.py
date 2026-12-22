import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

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

    def test_check_preserves_parameter_scope_and_rejects_wrong_identity(self):
        full = {
            "cases": [
                {
                    "id": ".::a.py::Suite::test_x[2]",
                    "method": "test_x",
                    "outcome": "failed",
                },
                {
                    "id": ".::a.py::Suite::test_x[20]",
                    "method": "test_x",
                    "outcome": "passed",
                },
                {
                    "id": ".::a.py::Other::test_x",
                    "method": "test_x",
                    "outcome": "passed",
                },
            ]
        }
        case = {"runner": "pytest"}
        row = {"path": "a.py", "name": "test_x"}
        ids = [r["id"] for r in full["cases"][:2]]
        check = diagnosis.method_check(case, full, row, ids, None)
        self.assertEqual(check["command"], "pytest a.py::Suite::test_x")
        self.assertEqual(check["origin"], "inventory")
        self.assertEqual(check["ids"], ids)
        for command in (
            "pytest a.py::Other::test_x",
            "pytest a.py::Suite::test_x[2]",
            "pytest a.py",
            "pytest ../a.py::Suite::test_x",
            "pytest a.py::test_x && exit",
        ):
            with self.subTest(command=command), self.assertRaises(ValueError):
                diagnosis.method_check(case, full, row, ids, command)

    def test_controls_resolve_literal_names_in_the_correct_project(self):
        for runner, identity, method, path in (
            ("go", ".::core::TestA", "TestA", "core/a_test.go"),
            ("node", ".::a.cjs::test::a (1.2) $", "a (1.2) $", "a.cjs"),
            ("dotnet", "t/X.csproj::Owner.Tests::One", "One", "t/a.cs"),
        ):
            case = {"runner": runner}
            if runner == "dotnet":
                case["project"] = "t/X.csproj"
            row = {"name": method, "path": path}
            full = {"cases": [{"id": identity, "method": method, "outcome": "passed"}]}
            control = diagnosis.method_check(case, full, row, [identity], None)
            self.assertEqual(control["ids"], [identity])
            actual = diagnosis.method_check(
                case, full, row, [identity], control["command"]
            )
            self.assertEqual(actual["origin"], "withheld")

    def test_declines_missing_identities_and_command_substitution(self):
        case = {"runner": "node"}
        row = {"name": "okay", "path": "a.js"}
        for title in ("bad\ntitle", "bad\x1btitle", "okay"):
            match = ".::a.js::test::" + title
            full = {"cases": [{"id": match, "method": title, "outcome": "passed"}]}
            with self.assertRaises(ValueError):
                diagnosis.method_check(
                    case, full, row, [] if title == "okay" else [match], None
                )

    def test_requires_parity_and_an_explicit_unique_decision_per_location(self):
        row = {"path": "test_x.py", "line": 11, "name": "test_one", "command": None}
        report = {"tests": [], "without_command": [row], "limits": []}
        event = {
            "stage": "attribution",
            "decision": "candidate_before_attribution_gate",
            "candidate": dict(row, symbol_id="temp"),
            "details": {"command": "pytest test_x.py::test_one"},
        }
        safety = dict(
            event, decision="candidate_before_unsafe_gate", outcome="accepted"
        )
        after = dict(
            event,
            decision="candidate_after_attribution_gate",
            details={"command": None},
        )
        trace = {"case_key": "X", "report": report, "events": [safety, event, after]}
        decisions = diagnosis.decisions("X", report, trace)
        self.assertEqual(
            decisions, {("test_x.py", 11, "test_one"): "pytest test_x.py::test_one"}
        )
        for change in (
            {"case_key": "Y"},
            {"report": dict(report, limits=["cut"])},
            {"events": []},
            {"events": [safety, event, event, after]},
            {"events": [safety, after]},
            {"events": [dict(safety, outcome="observed"), event, after]},
            {"events": [event, after]},
            {"events": [safety, dict(event, details={}), after]},
            {"events": [safety, dict(event, candidate=dict(row, line=12)), after]},
        ):
            with self.subTest(change=change), self.assertRaises(ValueError):
                diagnosis.decisions("X", report, trace | change)

    def test_unverified_identity_and_wrong_command_never_start_a_runner(self):
        case = {"id": "X", "runner": "go"}
        identity = ".::core::TestA"
        full = {"cases": [{"id": identity, "method": "TestA", "outcome": "passed"}]}
        row = {"name": "TestA", "path": "core/a_test.go", "line": 7}
        key = {"key": "X-fault", "rank": 1, "row": row, "ids": [identity]}
        with patch.object(diagnosis.trial, "snapshot") as snapshot:
            for reason in ("missing", "ambiguous", "unverified"):
                result = diagnosis.attempt(case, full, dict(key, identity=reason), None)
                self.assertEqual(result["status"], reason)
            rejected = diagnosis.attempt(
                case, full, dict(key, identity="unique"), "go test ./..."
            )
            self.assertEqual(rejected["status"], "rejected")
            snapshot.assert_not_called()

    def test_probe_checks_extractor_bytes_and_keeps_the_archived_toolchain(self):
        with tempfile.TemporaryDirectory() as temp:
            executable = Path(temp) / "julie-extract"
            executable.write_text("other version")
            with self.assertRaisesRegex(ValueError, "extractor"):
                diagnosis.probe_environment(executable)
            executable.write_text("pinned")
            with patch.dict(
                diagnosis.trial.PIN, julie=diagnosis.trial.digest(b"pinned")
            ):
                env = diagnosis.probe_environment(executable)
                self.assertEqual(env["JULIE_EXTRACT_BIN"], str(executable))
                self.assertEqual(env["CODE_KB_NO_TELEMETRY"], "1")

    def test_runner_unavailable_is_separate_from_a_malformed_report_or_wrong_scope(
        self,
    ):
        case = {"id": "X", "runner": "go"}
        identity = ".::core::TestA"
        full = {"cases": [{"id": identity, "method": "TestA", "outcome": "passed"}]}
        record = {
            "key": "X-valid",
            "rank": 2,
            "identity": "unique",
            "row": {"name": "TestA", "path": "core/a_test.go"},
            "ids": [identity],
        }
        with (
            patch.object(diagnosis.trial, "snapshot"),
            patch.object(
                diagnosis.trial,
                "run_inventory",
                side_effect=[
                    FileNotFoundError("go"),
                    RuntimeError("invalid report"),
                    {"cases": [], "exit": 0},
                    full | {"exit": 0},
                ],
            ) as run,
        ):
            for status in ("unavailable", "runner_error", "different", "exact"):
                result = diagnosis.attempt(case, full, record, None)
                self.assertEqual(result["status"], status)
                self.assertEqual(result["origin"], "inventory")
            self.assertEqual(run.call_count, 4)
