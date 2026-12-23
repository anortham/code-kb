"""Rotate binaries for each locked fault and measure live calls with a fresh index."""

import argparse
import json
import os
from pathlib import Path
import tempfile

from selection_evidence import prepare_project
from selection_holdout import LOCK, manifest, observe_live, projects, verify_extractor, verify_release


def measure_pairs(baseline, candidate, extractor, previous=None, same_release=None):
    cases = list(projects())
    if json.loads(json.dumps(manifest(cases))) != json.loads(LOCK.read_text()):
        raise ValueError("Evaluation inputs differ from the lock")
    if same_release:
        verify_release(extractor, same_release)
        arms = [("before", baseline, extractor), ("after", candidate, extractor)]
    elif previous:
        old = previous / "julie-extract.exe"
        verify_release(old, "3.15.0")
        verify_release(extractor, "3.16.0")
        arms = [("base", baseline, old), ("3.15.0", previous / "code-kb.exe", old),
                ("3.16.0", candidate, extractor)]
    else:
        verify_extractor(extractor)
        arms = [("base", baseline, None), ("stock", candidate, None),
                ("research", candidate, extractor)]
    for index, probe in enumerate(cases):
        start = index % len(arms)
        for arm, binary, julie in arms[start:] + arms[:start]:
            if julie:
                os.environ["JULIE_EXTRACT_BIN"] = str(julie.resolve(strict=True))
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
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--same-release", help="Use one verified Julie release for both binaries")
    group.add_argument("--previous", type=Path, help="Directory with code-kb and Julie 3.15.0")
    args = parser.parse_args()
    measure_pairs(args.baseline, args.candidate, args.extractor, args.previous, args.same_release)
