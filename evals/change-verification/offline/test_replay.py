from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

import replay


class OfflineReplayTests(unittest.TestCase):
    def test_private_inputs_match_the_registered_hashes(self):
        cases = replay.verify_inputs()
        self.assertEqual(len(cases), 24)
        self.assertEqual(
            {family: sum(row["family"] == family for row in cases) for family in ("marker_removed", "missing_convention", "registration_removed")},
            {"marker_removed": 8, "missing_convention": 8, "registration_removed": 8},
        )

    def test_every_fault_has_two_valid_patches(self):
        cases = json.loads((replay.PRIVATE / "expected.json").read_text(encoding="utf-8"))
        initial_manifest = replay.REPO / "evals" / "change-verification" / "offline" / "input-v0.sha256"
        initial_hashes = {
            line.split("  ", 1)[1]: line.split("  ", 1)[0]
            for line in initial_manifest.read_text(encoding="utf-8").splitlines()
        }
        for row in cases:
            case_dir = replay.CASES / row["case_id"]
            self.assertTrue((case_dir / "fault.patch").is_file())
            self.assertTrue((case_dir / "valid-01.patch").is_file())
            self.assertTrue((case_dir / "valid-02.patch").is_file())
            self.assertTrue((case_dir / "base" / row["changed_source_path"]).is_file())
            for variant in ("fault", "valid-01", "valid-02"):
                patch = case_dir / f"{variant}.patch"
                rel = patch.relative_to(replay.PRIVATE).as_posix()
                self.assertEqual(replay.sha256(patch), initial_hashes[rel])
        supplemental = json.loads((replay.PRIVATE / "supplemental" / "expected.json").read_text(encoding="utf-8"))
        self.assertEqual(len(supplemental), 8)
        self.assertTrue(all((replay.PRIVATE / "supplemental" / row["patch"]).is_file() for row in supplemental))

    def test_frozen_patch_applies_to_clean_base(self):
        row = json.loads((replay.PRIVATE / "expected.json").read_text(encoding="utf-8"))[0]
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp) / "project"
            replay.materialize(replay.CASES / row["case_id"] / "base", root)
            result = replay.apply_patch(root, replay.CASES / row["case_id"] / "fault.patch")
            self.assertEqual(result["exit_code"], 0, result["stderr"])


if __name__ == "__main__":
    unittest.main()
