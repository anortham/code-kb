import copy
import os
import tempfile
import unittest
from pathlib import Path

import selection_replay as trial


def result(ids, failed=()):
    return {
        "exit": int(bool(failed)),
        "cases": [
            {
                "id": i,
                "method": "sample",
                "outcome": "failed" if i in failed else "passed",
            }
            for i in ids
        ],
    }


class SelectionReplayTests(unittest.TestCase):
    def test_git_sees_equal_size_overlays_even_when_timestamps_match(self):
        with tempfile.TemporaryDirectory() as d:
            folder = Path(d)
            for variant, body in (("base", "one"), ("valid", "two")):
                path = folder / variant / "file.py"
                path.parent.mkdir()
                path.write_text(body)
                os.utime(path, (1700000000, 1700000000))
            with trial.snapshot(folder, "valid") as tree:
                self.assertEqual(
                    trial.call(tree, "git", "diff", "--name-only", "HEAD").strip(),
                    "file.py",
                )

    def test_plausible_filter_reaching_another_parameter_fails(self):
        two, twenty = "test(2)", "test(20)"
        full = result([two, twenty], [two])
        self.assertFalse(trial.exact([two], full, full))
        self.assertTrue(trial.exact([two, twenty], full, full))

    def test_exit_outcome_and_multiplicity_must_match(self):
        full = result(["a", "b"], ["b"])
        for bad in (
            result([]),
            result(["a", "a"]),
            result(["b"]),
            dict(result(["a"]), exit=1),
            result(["a"], ["a"]),
        ):
            self.assertFalse(trial.exact(["a"], full, bad))
        self.assertTrue(trial.exact(["a"], full, result(["a"])))

    def test_unrelated_test_file_change_invalidates_archive(self):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "test.py"
            path.write_text("one")
            lock = trial.files(Path(d))
            path.write_text("two")
            with self.assertRaises(ValueError):
                trial.check_tree(Path(d), lock)
            path.unlink()
            path.symlink_to("absent")
            with self.assertRaises(ValueError):
                trial.files(Path(d))

    def test_project_or_display_mismatch_loses_credit(self):
        full = {
            "cases": [
                {
                    "id": ".::tests/test_x.py::test_x",
                    "method": "test_x",
                    "outcome": "passed",
                }
            ],
            "exit": 0,
        }
        command = "pytest tests/test_x.py::test_x"
        for name in ("test_x_other", "test"):
            row = {"name": name, "path": "tests/test_x.py", "command": command}
            with self.assertRaises(ValueError):
                trial.resolve(row, {"runner": "pytest"}, full)
        with self.assertRaises(ValueError):
            trial.resolve(
                {"command": "dotnet test b.csproj --filter FullyQualifiedName~X.test"},
                {"runner": "dotnet", "project": "a.csproj"},
                full,
            )

    def test_wrong_runner_exit_and_duplicate_ids_invalidate_truth(self):
        for run in (result(["a", "a"]), dict(result(["a"]), exit=1), result([])):
            with self.assertRaises(ValueError):
                trial.inventory(run, [])

    def test_rejects_command_reordered_without_evidence(self):
        page = {"tests": [{"command": "A"}, {"command": "B"}], "without_command": []}
        reversed_page = copy.deepcopy(page)
        reversed_page["tests"].reverse()
        with self.assertRaises(ValueError):
            trial.check_page(page, reversed_page)
        trial.check_page(page, page)

    def test_closed_protocol_counts_corrections_not_broad_fallback(self):
        rows = [{"command": str(i)} for i in range(4)]
        self.assertEqual(trial.first(rows + [rows[0]]), rows[:3])
        self.assertEqual(trial.first([rows[0], *rows]), rows[:3])

    def test_overhead_of_a_miss_includes_fallback(self):
        self.assertEqual(trial.time_ratio(1, [2, 3], 10, False), 1.6)
        self.assertEqual(trial.time_ratio(1, [2, 3], 10, True), 0.6)
        self.assertEqual(trial.time_ratio(1, [], 10, False), 1.1)

    def test_eligibility_excludes_changed_discovery(self):
        with self.assertRaises(ValueError):
            trial.compare_inventory(result(["x"]), result(["y"]))

    def test_builds_cannot_change_evidence_to_rerank(self):
        a = {
            "tests": [{"name": "A", "reason": "one"}, {"name": "B", "reason": "two"}],
            "without_command": [],
        }
        b = copy.deepcopy(a)
        b["tests"].reverse()
        self.assertEqual(trial.pool(a), trial.pool(b))
        b["tests"][0]["reason"] = "three"
        self.assertNotEqual(trial.pool(a), trial.pool(b))

    def test_retrieval_rejects_an_explicitly_different_owner(self):
        witness = ".::tests.py::First::sample"
        full = result([witness], [witness])
        case = {"runner": "pytest", "witnesses": [witness]}
        other = {"name": "Other::sample", "path": "tests.py"}
        self.assertFalse(trial.listed(case, full, [other]))
        self.assertTrue(trial.listed(case, full, [dict(other, name="First::sample")]))

    def test_inventory_and_paired_time_use_the_registered_module(self):
        from unittest.mock import patch

        case = {
            "runner": "pytest",
            "command": "pytest tests/test_unit.py",
            "test_path": "tests/test_unit.py",
        }
        with patch.object(trial, "run_inventory") as run:
            trial.eligible_suite(Path("repo"), case)
            run.assert_called_once_with(Path("repo"), case, case["command"])
            with self.assertRaises(ValueError):
                trial.eligible_suite(
                    Path("repo"),
                    dict(case, command="pytest tests/test_unit.py::test_x"),
                )
