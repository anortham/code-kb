import hashlib
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts/verification_replay.py"


class VerificationReplayTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.manifest_path = self.root / "development.json"
        self.results_path = self.root / "results.json"
        self.manifest = self.make_manifest()
        self.results = self.make_results(self.manifest)
        self.write_inputs()

    def tearDown(self):
        self.temp.cleanup()

    def make_manifest(self):
        patch = "diff --git a/file.py b/file.py\n"
        patch_digest = hashlib.sha256(patch.encode()).hexdigest()
        return {
            "schema": 1,
            "cases": [
                {
                    "id": "case-a",
                    "repo": "flask",
                    "revision": "d73fa1cdcbd8b1465c151db8924ba58b1dd14e35",
                    "path": "file.py",
                    "patch": patch,
                    "patch_sha256": patch_digest,
                }
            ],
        }

    def make_results(self, manifest):
        case = manifest["cases"][0]
        source = "\0".join(
            (case["repo"], case["revision"], case.get("project_root", "."), case["path"], case["patch_sha256"])
        )
        input_digest = hashlib.sha256(source.encode()).hexdigest()
        return {
            "schema": 1,
            "cases": [
                {
                    "id": case["id"],
                    "patch_sha256": case["patch_sha256"],
                    "confirmation_input_sha256": input_digest,
                    "baseline": {"clean_check": {"status": "ok"}, "test": {"returncode": 0}},
                    "checks": {
                        "text": {"returncode": 0},
                        "json": {"returncode": 0},
                        "blast_radius": {"returncode": 0},
                        "blast_radius_json": {"returncode": 0},
                        "context": {"returncode": 0},
                        "context_json": {"returncode": 0},
                        "fail_on_proven": {"passed_expectation": True},
                        "mcp": {"status": "ok"},
                        "stop": {"ran": True, "passed_expectation": True},
                    },
                    "test": {"passed_expectation": True},
                    "result": {"status": "complete"},
                }
            ],
        }

    def write_inputs(self):
        self.manifest_path.write_text(json.dumps(self.manifest), encoding="utf-8")
        self.results_path.write_text(json.dumps(self.results), encoding="utf-8")

    def validate(self):
        return subprocess.run(
            [
                sys.executable,
                str(SCRIPT),
                "validate",
                "--manifest",
                str(self.manifest_path),
                "--results",
                str(self.results_path),
            ],
            capture_output=True,
            text=True,
            check=False,
        )

    def test_validation_rejects_a_missing_baseline(self):
        self.results["cases"][0].pop("baseline")
        self.write_inputs()

        result = self.validate()

        self.assertNotEqual(result.returncode, 0)
        self.assertIn("case-a has no baseline record", result.stderr)

    def test_validation_accepts_a_complete_replay(self):
        result = self.validate()

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("validated 1 development cases", result.stdout)

    def test_validation_rejects_a_changed_patch(self):
        self.results["cases"][0]["patch_sha256"] = "0" * 64
        self.write_inputs()

        result = self.validate()

        self.assertNotEqual(result.returncode, 0)
        self.assertIn("case-a patch digest differs from the frozen case", result.stderr)

    def test_validation_rejects_reused_confirmation_input(self):
        first = self.manifest["cases"][0]
        second = dict(first, id="case-b", patch="different patch\n")
        second["patch_sha256"] = hashlib.sha256(second["patch"].encode()).hexdigest()
        self.manifest["cases"].append(second)
        self.results["cases"].append(
            dict(self.results["cases"][0], id="case-b")
        )
        self.write_inputs()

        result = self.validate()

        self.assertNotEqual(result.returncode, 0)
        self.assertIn("confirmation input is reused", result.stderr)

    def test_validation_rejects_a_missing_result(self):
        self.results["cases"].clear()
        self.write_inputs()

        result = self.validate()

        self.assertNotEqual(result.returncode, 0)
        self.assertIn("missing result for case-a", result.stderr)

    def test_validation_rejects_a_case_id_that_can_escape_output_directories(self):
        self.manifest["cases"][0]["id"] = "../case-a"
        self.write_inputs()

        result = self.validate()

        self.assertNotEqual(result.returncode, 0)
        self.assertIn("case id is not a safe short identifier", result.stderr)

    def test_validation_rejects_a_failed_clean_test(self):
        self.results["cases"][0]["baseline"]["test"]["returncode"] = 1
        self.write_inputs()

        result = self.validate()

        self.assertNotEqual(result.returncode, 0)
        self.assertIn("case-a baseline tests did not pass", result.stderr)


class ConfirmationInventoryTests(unittest.TestCase):
    def audit(self, rows):
        with tempfile.TemporaryDirectory() as tmp:
            manifest = Path(tmp) / "input.sha256"
            manifest.write_text("".join(
                f"{hashlib.sha256(data.encode()).hexdigest()}  {path}\n"
                for path, data in rows
            ), encoding="utf-8")
            return subprocess.run(
                [sys.executable, "-B", str(SCRIPT), "audit-inputs", "--hashes", str(manifest)],
                text=True, capture_output=True, check=False,
            )

    def test_rejects_the_same_base_and_fault_under_two_ids_even_with_different_controls(self):
        result = self.audit([
            ("cases/A/base/app.py", "base"), ("cases/A/fault.patch", "fault"),
            ("cases/A/valid-01.patch", "format"),
            ("cases/B/fault.patch", "fault"), ("cases/B/base/app.py", "base"),
            ("cases/B/valid-01.patch", "rename"),
        ])
        self.assertEqual(result.returncode, 1)
        self.assertIn("A and B", result.stderr)

    def test_shared_patch_context_with_distinct_base_sources_is_flagged_for_review(self):
        result = self.audit([
            ("cases/A/base/app.py", "first"), ("cases/A/fault.patch", "fault"),
            ("cases/B/base/app.py", "second"), ("cases/B/fault.patch", "fault"),
        ])
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("review shared patch", result.stdout)

    def test_rejects_an_incomplete_case_inventory(self):
        result = self.audit([("cases/A/fault.patch", "fault")])
        self.assertEqual(result.returncode, 1)
        self.assertIn("missing base or fault", result.stderr)


if __name__ == "__main__":
    unittest.main()
