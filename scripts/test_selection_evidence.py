import os
import unittest
from unittest import mock

import selection_holdout
from selection_audit import paired_summary
from selection_evidence import check_inventory, check_selection, probes, project_files, runner_command


class EvidenceTests(unittest.TestCase):
    def test_live_probe_server_gets_an_isolated_telemetry_folder(self):
        with (mock.patch.object(selection_holdout.subprocess, "check_output", return_value=""),
              mock.patch.object(selection_holdout.subprocess, "Popen", side_effect=OSError) as server,
              mock.patch.dict(os.environ, {"CODE_KB_TELEMETRY_DIR": "real-home"})):
            with self.assertRaises(OSError):
                selection_holdout.observe_live("code-kb", ".", None, {})
        self.assertNotEqual(server.call_args.kwargs["env"]["CODE_KB_TELEMETRY_DIR"], "real-home")

    def test_exact_selection_rejects_missing_duplicate_and_unrelated_tests(self):
        probe = next(probes())
        expected = sorted(probe.affected)
        for edit, ids in [("fault", expected[:-1]), ("valid", expected * 2), ("unrelated", expected)]:
            record = dict(edit=edit, membership={"cmd": [{"id": i} for i in ids]},
                          report={"tests": [{}], "broader_commands": []})
            with self.assertRaises(ValueError):
                check_selection(None, None, probe, record)

    def test_same_release_requires_both_builds(self):
        rows = [dict(arm=arm, probe="sample", warm_ms=[1, 2, 3, 4, 5], rss=[])
                for arm in ("before", "after")]
        result = paired_summary([rows], ["sample"], same_release=True)
        self.assertEqual(result["after"]["calls"], 5)
        with self.assertRaises(ValueError):
            paired_summary([rows[:1]], ["sample"], same_release=True)

    def test_published_replays_cannot_mix_in_research_results(self):
        rows = [dict(arm=arm, probe="sample", warm_ms=[1, 2, 3, 4, 5], rss=[])
                for arm in ("base", "3.15.0", "3.16.0")]
        result = paired_summary([rows], ["sample"], published=True)
        self.assertEqual(result["3.16.0"]["calls"], 5)
        rows[-1]["arm"] = "research"
        with self.assertRaises(ValueError):
            paired_summary([rows], ["sample"], published=True)

    def test_live_replay_requires_every_arm_once_per_project_and_checks_each_run(self):
        rows = [dict(arm=arm, probe="sample", warm_ms=[1, 2, 3, 4, 5], rss=[])
                for arm in ("base", "stock", "research")]
        result = paired_summary([rows, rows], ["sample"])
        self.assertEqual(result["research"]["calls"], 10)
        self.assertEqual(result["research"]["p95_ms"], 5)
        for invalid in [rows[:-1], rows + rows[:1], rows[:2] + [dict(rows[2], warm_ms=[1])],
                        rows[:2] + [dict(rows[2], warm_ms=[float("nan")] * 5)]]:
            with self.assertRaises(ValueError):
                paired_summary([rows, invalid], ["sample"])

    def test_pairs_change_one_input(self):
        base = project_files(False, False)
        for stub, rival in [(True, False), (False, True)]:
            pair = project_files(stub, rival)
            self.assertEqual(len(pair), len(base) + 1)
            self.assertLessEqual(base.items(), pair.items())

    def test_all_edits_change_one_file_and_keep_the_test_inventory_fixed(self):
        projects = list(probes())
        self.assertEqual(len({p.name for p in projects}), len(projects))
        for probe in projects:
            with self.subTest(probe=probe.name):
                self.assertTrue(probe.affected)
                self.assertTrue(probe.affected.isdisjoint(probe.unaffected))
                edits = dict(probe.variants())
                self.assertEqual(set(edits), {"base", "fault", "valid", "unrelated"})
                self.assertEqual(edits.pop("base"), {})
                for name, change in edits.items():
                    self.assertEqual(len(change), 1)
                    path, source = next(iter(change.items()))
                    self.assertEqual(path == probe.target, name != "unrelated")
                    self.assertNotIn("test", path)
                    self.assertNotEqual(source, probe.files[path])

    def test_only_a_double_quoted_node_anchor_loses_its_shell_escape(self):
        self.assertEqual(
            runner_command(r'node --test-name-pattern "^case\$" a.js'),
            'node --test-name-pattern "^case$" a.js',
        )
        for command in (r"node --test-name-pattern '^case\$' a.js", r'pytest "a\$"'):
            self.assertEqual(runner_command(command), command)

    def test_runner_must_execute_each_expected_identity_once(self):
        row = {"id": "a", "outcome": "failed"}
        for rows in ([], [row, row], [dict(row, id="b")], [dict(row, outcome="skipped")]):
            with self.subTest(rows=rows), self.assertRaises(ValueError):
                check_inventory({"exit": 1, "cases": rows}, {"a": "failed"})
        with self.assertRaises(ValueError):
            check_inventory({"exit": 2, "cases": [row]}, {"a": "failed"})
        check_inventory({"exit": 1, "cases": [row]}, {"a": "failed"})


class HoldoutAuditTests(unittest.TestCase):
    def setUp(self):
        from selection_audit import audit
        self.audit = audit
        self.cases = {"sample": {"affected": ["a"], "controls": ["b"], "variants": {"fault": {}}}}
        test = {"command": "run", "name": "test", "changes": [{"path": "src"}],
                "evidence": [{"binding": "proven", "change_index": 0}]}
        self.row = {
            "probe": "sample", "edit": "fault", "files": ["src"], "hit": True,
            "wrong": [], "warm_ms": [1] * 5,
            "suite": [{"id": "a", "outcome": "failed"}, {"id": "b", "outcome": "passed"}],
            "report": {"clean": False, "offset": 0, "limit": 3, "tests": [test]},
            "membership": {"run": [{"id": "a", "method": "test", "outcome": "failed"}]},
        }

    def test_requires_exactly_one_result_per_locked_edit(self):
        self.audit([self.row], self.cases)
        for rows in ([], [self.row, self.row]):
            with self.assertRaises(ValueError):
                self.audit(rows, self.cases)

    def test_rejects_wrong_membership_and_unproven_calls(self):
        self.row["membership"]["run"][0]["id"] = "b"
        with self.assertRaisesRegex(ValueError, "Wrong selected identity"):
            self.audit([self.row], self.cases)
        self.row["membership"]["run"][0]["id"] = "a"
        self.row["report"]["tests"][0]["evidence"][0]["binding"] = "likely"
        with self.assertRaisesRegex(ValueError, "No proof"):
            self.audit([self.row], self.cases)
