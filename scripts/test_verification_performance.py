import tempfile
import unittest
from pathlib import Path

import verification_performance as performance


class FixtureTest(unittest.TestCase):
    def test_all_fixed_fixtures_have_the_named_inputs_and_expected_behavior(self):
        specs = performance.load_fixture_specs()

        self.assertEqual(set(specs), {"clean", "small", "mixed", "cut"})
        self.assertEqual(specs["small"]["expected_advisories"], 1)
        self.assertEqual(specs["mixed"]["expected_shape_changes"], 1)
        self.assertTrue(specs["cut"]["cut_expected"])

    def test_advisory_fixtures_keep_their_real_source_evidence(self):
        _, small = performance.fixture_inputs("small")
        _, mixed = performance.fixture_inputs("mixed")

        self.assertIn("[Parameter]", small["src/Rating.cs"]["before"])
        self.assertNotIn("[Parameter]", small["src/Rating.cs"]["after"])
        self.assertIn("Stars = 12", performance.fixture_inputs("small")[0]["tests/RatingTests.cs"])
        self.assertIn('"POST"', mixed["src/flaskr/blog.py"]["before"])
        self.assertNotIn('"POST"', mixed["src/flaskr/blog.py"]["after"])
        self.assertEqual(mixed["src/MathOps.cs"]["before"].count("[Pure]"), 3)
        self.assertIn("Divide", mixed["src/MathOps.cs"]["after"])
        self.assertIn("strict: bool", mixed["src/payload.py"]["after"])

    def test_fixture_git_bases_and_diff_hashes_are_reproducible(self):
        with tempfile.TemporaryDirectory() as temporary:
            first = performance.build_fixture("mixed", Path(temporary) / "first")
            second = performance.build_fixture("mixed", Path(temporary) / "second")

        self.assertEqual(first, second)
        self.assertEqual(first["changed_files"], 3)
        self.assertEqual(first["languages"], ["csharp", "python"])

    def test_materialized_fixture_validation_rejects_changed_source_and_an_index(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "fixture"
            performance.build_fixture("small", root)
            performance.write_text(root / "src/Rating.cs", "changed\n")

            with self.assertRaises(performance.PerformanceError):
                performance.inspect_fixture("small", root)

            (root / ".code-kb").mkdir()
            with self.assertRaises(performance.PerformanceError):
                performance.inspect_fixture("small", root)


class MeasurementTest(unittest.TestCase):
    def test_changed_symbol_cut_and_numeric_unchecked_fields_are_recorded(self):
        report = {
            "files_changed": 1,
            "changes": [{"unresolved": 2}],
            "cuts": ["Checked 30 of 40 changed symbols, those with the most uses of their name first."],
            "report_symbols_unchecked": 5,
            "tests": ["pytest -q"],
            "tests_found": 1,
        }

        result = performance.summarize_check(report, 1200)

        self.assertEqual(result["unchecked_counts"]["changed_symbols"], 10)
        self.assertEqual(result["unchecked_counts"]["numeric_fields"]["$.report_symbols_unchecked"], 5)
        self.assertEqual(result["output_bytes"], 1200)
        self.assertEqual(result["unresolved_sites"], 2)

    def test_pairing_and_percentile_keep_the_frozen_repetition_count(self):
        pairs = performance.paired_order(30, 7)

        self.assertEqual(len(pairs), 30)
        self.assertTrue(all(set(pair) == {"old", "candidate"} for pair in pairs))
        self.assertEqual(performance.nearest_rank([1, 2, 3, 4], 0.95), 4)
        self.assertEqual(performance.timing_summary([{"status": "ok", "elapsed_ms": n} for n in range(1, 31)]),
                         {"count": 30, "expected_count": 30, "median_ms": 15.5, "p95_ms": 29})

    def test_cli_checks_use_the_selected_julie_extractor(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            root.mkdir()
            marker = root / "julie-path.txt"
            binary = Path(temporary) / "code-kb"
            binary.write_text(
                "#!/usr/bin/env python3\n"
                "import json, os, pathlib, sys\n"
                "root = pathlib.Path(sys.argv[sys.argv.index('--root') + 1])\n"
                "(root / 'julie-path.txt').write_text(os.environ.get('JULIE_EXTRACT_BIN', ''))\n"
                "print(json.dumps({'files_changed': 0, 'changes': [], 'cuts': [], 'tests': []}))\n",
                encoding="utf-8",
            )
            binary.chmod(0o755)

            result = performance.run_check(binary, root, Path(temporary) / "julie-extract")

            self.assertEqual(marker.read_text(encoding="utf-8"), str(Path(temporary) / "julie-extract"))
            self.assertEqual(result["changes_reported"], 0)

    def test_live_server_keeps_one_process_for_repeated_check_edit_requests(self):
        if not Path("/proc/self/status").exists():
            self.skipTest("live RSS sampling requires Linux")
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            root.mkdir()
            marker = root / "julie-path.txt"
            binary = Path(temporary) / "code-kb"
            binary.write_text(
                "#!/usr/bin/env python3\n"
                "import json, os, pathlib, sys\n"
                "args = sys.argv\n"
                "root = pathlib.Path(args[args.index('--root') + 1])\n"
                "(root / 'julie-path.txt').write_text(os.environ.get('JULIE_EXTRACT_BIN', ''))\n"
                "for line in sys.stdin:\n"
                "    request = json.loads(line)\n"
                "    if 'id' not in request:\n"
                "        continue\n"
                "    result = {'content': [{'type': 'text', 'text': 'ok'}]}\n"
                "    print(json.dumps({'jsonrpc': '2.0', 'id': request['id'], 'result': result}), flush=True)\n",
                encoding="utf-8",
            )
            binary.chmod(0o755)

            result = performance.run_live_serve(binary, root, Path(temporary) / "julie-extract")

            self.assertEqual(marker.read_text(encoding="utf-8"), str(Path(temporary) / "julie-extract"))
            self.assertEqual(result["request_count"], performance.WARM_REPETITIONS)
            self.assertEqual(len(result["request_elapsed_ms"]), performance.WARM_REPETITIONS)
            self.assertEqual(len(result["output_bytes"]), performance.WARM_REPETITIONS)
            self.assertIn("retained_growth_bytes", result)


if __name__ == "__main__":
    unittest.main()
