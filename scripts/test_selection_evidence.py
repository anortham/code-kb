import unittest

from selection_evidence import check_inventory, probes, project_files, runner_command


class EvidenceTests(unittest.TestCase):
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
