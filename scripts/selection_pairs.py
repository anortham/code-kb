"""Rotate binaries for each locked fault and measure live calls with a fresh index."""

import argparse
import json
import os
from pathlib import Path
import tempfile

from selection_evidence import prepare_project
from selection_holdout import LOCK, manifest, observe_live, projects, verify_extractor


def measure_pairs(baseline, candidate, extractor):
    cases = list(projects())
    if json.loads(json.dumps(manifest(cases))) != json.loads(LOCK.read_text()):
        raise ValueError("Evaluation inputs differ from the lock")
    verify_extractor(extractor)
    arms = [("base", baseline), ("stock", candidate), ("research", candidate)]
    for index, probe in enumerate(cases):
        start = index % len(arms)
        for arm, binary in arms[start:] + arms[:start]:
            if arm == "research":
                os.environ["JULIE_EXTRACT_BIN"] = str(extractor.resolve(strict=True))
            else:
                os.environ.pop("JULIE_EXTRACT_BIN", None)
            with tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                prepare_project(root, probe)
                for name, source in dict(probe.variants())["fault"].items():
                    (root / name).write_text(source, encoding="utf8")
                record = {"arm": arm, "probe": probe.name}
                observe_live(binary.resolve(strict=True), root, probe, record)
                print(json.dumps(record), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("extractor", type=Path)
    args = parser.parse_args()
    measure_pairs(args.baseline, args.candidate, args.extractor)
