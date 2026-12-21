import json
import tempfile
import unittest
from pathlib import Path

import verification_precision as trial


def observation(name="price", outcome="passed", project="shop"):
    return {"id": f"{project}::{name}", "method": name, "outcome": outcome}


class PrecisionTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.case = {"id": "EX01", "runner": "pytest", "witness": "test_price"}
        self.invoice = self.root / "invoice.py"
        self.invoice.write_text("tax = 5\n")

    def test_rejects_test_only_correction_after_capture(self):
        path = self.root / "test_invoice.py"
        path.write_text("assert status == 404\n")
        captured = trial.tree_digest(self.root)
        path.write_text("assert status == 405\n")
        with self.assertRaisesRegex(ValueError, "source"):
            trial.check_source(self.root, captured)

    def test_rejects_identical_base_under_new_id_and_previous_fault(self):
        digest = "a" * 64
        first = {"base/app": digest, "fault.patch": "b" * 64}
        second = {"base/app": digest, "fault.patch": "c" * 64}
        with self.assertRaisesRegex(ValueError, "base"):
            trial.unique_tasks([first, second], [])
        with self.assertRaisesRegex(ValueError, "patch"):
            trial.unique_tasks(
                [first], [{"base/main": "f" * 64, "fault.patch": "b" * 64}]
            )

    def test_independent_inventory_requires_four_visible_methods_and_failing_witness(
        self,
    ):
        cases = [observation(f"test_{i}") for i in range(4)]
        self.assertRaises(
            ValueError,
            trial.validate_inventory,
            self.case,
            "fault",
            {"exit": 1, "cases": cases},
        )
        self.assertRaises(
            ValueError,
            trial.validate_inventory,
            self.case,
            "base",
            {"exit": 0, "cases": cases[:3]},
        )
        cases.append(observation("test_price", "failed"))
        trial.validate_inventory(self.case, "fault", {"exit": 1, "cases": cases})
        self.assertRaises(
            ValueError,
            trial.validate_inventory,
            self.case,
            "valid-02",
            {"exit": 1, "cases": cases},
        )

    def test_membership_rejects_missing_extra_wrong_target_repeat_and_changed_outcome(
        self,
    ):
        wanted = observation("Choice(2)", "failed")
        collision = observation("Choice(20)")
        full = [wanted, collision]
        ids = [wanted["id"]]
        for actual in (
            [],
            full,
            [wanted, wanted],
            [observation("Choice(2)", "failed", "other")],
            [observation("Choice(2)")],
        ):
            self.assertFalse(trial.exact_run(ids, full, actual))
        self.assertTrue(trial.exact_run(ids, full, [wanted]))
        self.assertFalse(trial.exact_run(ids, [wanted, wanted], [wanted]))
        self.assertFalse(trial.exact_run([], full, []))

    def test_ranking_preserves_first_three_distinct_commands_and_ignores_broad_fallback(
        self,
    ):
        report = {"tests": ["a", "a", "b", "c", "d"], "broader_test_command": "all"}
        self.assertEqual(trial.first_commands(report), ["a", "b", "c"])
        self.assertEqual(
            trial.first_commands({"tests": [], "broader_test_command": "all"}), []
        )

    def test_incomplete_or_repeated_records_cannot_be_summarized(self):
        valid = [{"id": "EX01", "variant": v} for v in trial.VARIANTS]
        trial.require_complete(["EX01"], valid)
        for rows in [
            valid[:-1],
            valid + valid[:1],
            [{**v, "id": "different"} for v in valid],
        ]:
            self.assertRaises(ValueError, trial.require_complete, ["EX01"], rows)

    def test_protected_files_cannot_rewrite_a_checked_file(self):
        overlay = self.root / "protected"
        overlay.mkdir()
        (overlay / "invoice.py").write_text("tax = 4")
        self.assertRaises(ValueError, trial.overlay, self.root, overlay)
        self.assertEqual(self.invoice.read_text(), "tax = 5\n")

    def test_observations_are_write_once(self):
        path = self.root / "run.json"
        trial.save_once(path, self.case)
        self.assertRaises(FileExistsError, trial.save_once, path, {})
        self.assertEqual(json.loads(path.read_text()), self.case)


class DiscoveryAndRankingTests(unittest.TestCase):
    def test_discovery_change_requires_exact_predeclared_method_difference(self):
        base = [observation("before"), observation("unchanged")]
        fault = [observation("after"), observation("unchanged", "failed")]
        case = {"discovery": {"fault": {"added": ["after"], "removed": ["before"]}}}
        trial.compare_discovery(case, "fault", base, fault)
        for record in ({}, case):
            self.assertRaises(
                ValueError, trial.compare_discovery, record, "fault", base, fault[:1]
            )
        self.assertRaises(
            ValueError,
            trial.compare_discovery,
            case,
            "fault",
            base,
            [observation("after"), observation("unchanged", project="other")],
        )

    def test_one_method_identity_cannot_select_an_unrelated_parameter(self):
        before = [observation("given")]
        after = [{**observation("given"), "id": "shop::given[20]"}]
        self.assertRaises(
            ValueError, trial.compare_discovery, {}, "fault", before, after
        )

    def test_unsupported_commands_take_a_slot_and_rejected_runs_earn_no_credit(self):
        case = {"witness": "wanted", "test_path": "one.py"}
        test = {"name": "wanted", "path": "one.py", "command": "run wanted"}
        report = {
            "findings": [{"tests": [test]}],
            "tests": ["first", "bad", "third", "run wanted"],
        }
        run = {
            "command": "run wanted",
            "exact": True,
            "execution": {"cases": [observation("wanted", "failed")]},
        }
        invalid = {"command": "bad", "exact": False, "execution": run["execution"]}
        result = trial.selection(case, report, [invalid, run])
        self.assertTrue(result["anywhere"])
        self.assertFalse(result["hit"])
        self.assertTrue(result["finding_hit"])
        report["tests"] = ["bad", "run wanted"]
        self.assertTrue(trial.selection(case, report, [invalid, run])["hit"])

    def test_named_commandless_test_requires_exact_path(self):
        case = {"witness": "wanted", "test_path": "one.py"}
        test = {"name": "wanted", "path": "two.py"}
        report = {"tests_without_command": [test], "tests": []}
        self.assertFalse(trial.selection(case, report, [])["named"])
        test["path"] = "one.py"
        result = trial.selection(case, report, [])
        self.assertTrue(result["named"])
        self.assertFalse(result["hit"])

    def test_opaque_inventory_binds_paths_without_disclosing_names(self):
        task = {"base/secret.py": "a" * 64, "fault.patch": "b" * 64}
        original = trial.inventory_text({"EX01": task})
        self.assertNotIn("secret", original)
        task["base/new.py"] = task.pop("base/secret.py")
        self.assertNotEqual(original, trial.inventory_text({"EX01": task}))


class ReviewedScoresTests(unittest.TestCase):
    def setUp(self):
        self.report = {
            "tests": [],
            "findings": [
                {"kind": "marker_removed", "disposition": "observed", "tests": []}
            ],
            "changes": [],
        }
        self.case = {
            "family": "marker_removed",
            "witness": "needed",
            "test_path": "module.py",
        }
        self.record = {
            "variant": "fault",
            "selected": [],
            "check": {"exit": 0, "json": self.report},
        }
        self.verdict = {"useful": [], "instruction": False}

    def test_observations_never_earn_fault_credit(self):
        result = trial.judge(self.case, self.record, self.verdict)
        self.assertEqual(result["hidden"], 1)
        self.assertFalse(result["alert"])
        with self.assertRaises(ValueError):
            trial.judge(self.case, self.record, {**self.verdict, "useful": [0]})

    def test_mixed_report_credits_only_reviewed_useful_finding(self):
        self.report["findings"] += [
            {"kind": "marker_removed", "tests": []} for _ in range(2)
        ]
        result = trial.judge(
            self.case, self.record, {"useful": [1], "instruction": True}
        )
        self.assertEqual(result["useful_diff"], 1)
        self.assertEqual(result["useful_findings"], 1)
        self.assertEqual(result["alerts"], 2)
        self.assertFalse(result["hidden"])

    def test_valid_footer_alone_counts_as_noise(self):
        self.record["variant"] = "valid-01"
        result = trial.judge(
            self.case, self.record, {"useful": [], "instruction": True}
        )
        self.assertEqual(result["noisy"], 1)
        self.assertTrue(result["alert"])
        self.assertFalse(result["alerts"])

    def test_a_proven_site_cannot_be_removed_silently_by_the_grader(self):
        self.report["changes"] = [
            {"path": "lib", "display": "A", "proven": [{"path": "use", "line": 1}]}
        ]
        self.assertRaises(ValueError, trial.judge, self.case, self.record, self.verdict)


class IdentityTests(unittest.TestCase):
    def test_name_credit_is_independent_of_executable_success(self):
        case = {"witness": "needed", "test_path": "test_shape.py"}
        report = {"tests": ["pytest test_shape.py::needed"]}
        full = [observation("needed", "failed")]
        attempt = {
            "command": report["tests"][0],
            "expected": [full[0]["id"]],
            "exact": False,
            "error": "runner unavailable",
        }
        result = trial.selection(case, report, [attempt], full)
        self.assertTrue(result["named"])
        self.assertFalse(result["hit"])
        self.assertEqual(result["rejected"], 1)

    def test_witness_must_be_unambiguous_in_the_eligible_inventory(self):
        case = {"witness": "same"}
        duplicate = [
            observation("same", "failed", "first"),
            observation("same", "failed", "second"),
        ]
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            trial.validate_inventory(case, "fault", {"exit": 1, "cases": duplicate})

    def test_each_capture_rechecks_the_oracle_before_grading(self):
        row = {
            "command": "test",
            "exact": True,
            "expected": ["a"],
            "execution": {"exit": 1, "cases": [observation("wrong", "failed")]},
        }
        with self.assertRaisesRegex(ValueError, "selected"):
            trial.verify_attempt(row, [observation("right", "failed")])


class LockTests(unittest.TestCase):
    def test_modified_binary_during_capture_rejects_the_arm(self):
        with tempfile.TemporaryDirectory() as path:
            executable = Path(path) / "program"
            executable.write_bytes(b"initial")
            first = trial.sha256_file(executable)
            trial.verify_executable(executable, first)
            executable.write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError, "changed"):
                trial.verify_executable(executable, first)
