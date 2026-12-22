"""Join the sealed test selection trial to its runner inventories without scoring."""

import argparse
import ast
import json
import subprocess
from collections import Counter, defaultdict
from pathlib import Path, PurePosixPath

import selection_replay as trial

LOCKS = {
    "baseline": "3ff24b93c828f0bd3d39d82b2982e278709774feefdfa0f3d6617a05986d7b80",
    "s1": "6624cecc0a6a72f86fa973f0039f4b00c64a6365330bffd125b42e35e36bd723",
    "s2": "abae8f68daec9a2a74ca12df41cff87ef19560bbc835d7da75dba93131d0758c",
    "s3": "242c149b01a4ced72594f5dd341044665adf978b32e0af01581a8505b0faf6ce",
    "execute": "5b1638186edd7e37abe4f4e15f607e45dab2d749e8e1447f928c048b45bdf0bf",
    "timing": "4386f7300db690cdc26ba0f99977f4b1995b16a0871f86f945e2ef086e2d524e",
    "score": "3e76dd5798e6e67af6811c6ffacb7e9b77c01c39f96d4ede333e4fb6e15faa85",
}


def validate_archive(study):
    context = None
    for stage, sha in LOCKS.items():
        path = study / f"{stage}.lock"
        trial.require(path.is_file(), f"missing lock for {stage}")
        trial.require(
            trial.digest(path.read_bytes()) == sha, f"changed lock for {stage}"
        )
        if context is None:
            context = trial.read(path)["environment"]
        trial.validate_stage(study, stage, context)
    for field, path in (
        ("input", trial.LOCK),
        ("evaluator", Path(trial.__file__)),
        ("runner", trial.ROOT / "scripts/precision_runner.py"),
    ):
        trial.require(
            trial.digest(path.read_bytes()) == context[field], f"changed {field}"
        )
    return context


def require_snapshots(stage, keys):
    present = {path.stem for path in stage.glob("*.json")}
    trial.require(present == set(keys), f"missing or extra snapshots in {stage.name}")


def python_owners(path):
    owners = {}
    try:
        root = ast.parse(path.read_bytes())
    except (OSError, SyntaxError, ValueError):
        return owners

    def visit(body, chain):
        for node in body:
            if isinstance(node, ast.ClassDef):
                visit(node.body, (*chain, node.name))
            elif isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
                for start in [node, *node.decorator_list]:
                    owners[node.name, start.lineno] = chain

    visit(root.body, ())
    return owners


class Inventory:
    """Match a location to all parameter cases of a single independently collected method."""

    def __init__(self, runner, cases, folder=None, variant=None):
        self.runner = runner
        self.folder = folder
        self.variant = variant
        self.methods = defaultdict(list)
        self.owners = {}
        seen = set()
        for item in cases:
            case_id = item["id"]
            trial.require(case_id not in seen, "duplicate inventory ID")
            seen.add(case_id)
            project, target, *rest = case_id.split("::")
            trial.require(rest, "incomplete runner identity")
            self.methods[item["method"]].append(
                (project, target, tuple(rest[:-1]), case_id)
            )

    def source(self, path):
        if self.folder is None or path.is_absolute() or ".." in path.parts:
            return None
        for variant in (self.variant, "base"):
            candidate = self.folder / variant / path
            if candidate.is_file():
                return candidate
        return None

    def match(self, row):
        name, path = row["name"], PurePosixPath(row["path"])
        owner, _, method = name.rpartition("::")
        if self.runner == "node":
            owner, method = "", name
        expected = None
        if self.runner == "pytest":
            if path not in self.owners:
                source = self.source(path)
                self.owners[path] = python_owners(source) if source else {}
            expected = self.owners[path].get((method, row["line"]))
            if expected is not None and owner and expected[-1:] != (owner,):
                return "missing", []

        matches = defaultdict(list)
        for project, target, chain, case_id in self.methods[method]:
            if self.runner == "dotnet":
                if not path.is_relative_to(PurePosixPath(project).parent):
                    continue
                if owner and owner not in (target, target.rsplit(".", 1)[-1]):
                    continue
            elif self.runner == "go":
                if path.parent.as_posix() != target:
                    continue
            elif path.as_posix() != target or (
                expected is not None and chain != expected
            ):
                continue
            matches[project, target, chain].append(case_id)
        ids = [case_id for group in matches.values() for case_id in group]
        if not ids:
            return "missing", []
        if self.runner == "pytest" and expected is None:
            return "unverified", ids
        if len(matches) > 1:
            return "ambiguous", ids
        return "unique", ids


def retrieval(records):
    matches = [r for r in records if r["listed"]]
    return {
        "any": bool(matches),
        "first_three": any(
            r["list"] != "without_command" and r["rank"] <= 3 for r in matches
        ),
    }


def snapshot_records(study, case, variant, reviews):
    key = case["id"] + "-" + variant
    baseline = trial.load(study, "baseline", key)
    full = baseline["full"]
    fault = variant == "fault"
    witnesses = set(case["witnesses"]) if fault else set()
    trial.inventory(full, witnesses)
    inventory = Inventory(
        case["runner"], full["cases"], trial.OUT / "private" / case["id"], variant
    )
    attempts = trial.load(study, "execute", key)
    rows = []
    summary = {
        "key": key,
        "runner": case["runner"],
        "family": case["family"],
        "real": case["real"],
        "witnesses": sorted(witnesses),
        "stages": {},
        "attempts": {},
        "reviews": {},
    }
    for stage in (*trial.BASES, *trial.ARMS):
        answer = (
            baseline[stage] if stage in trial.BASES else trial.load(study, stage, key)
        )
        if stage in trial.ARMS:
            trial.check_page(answer["default"], answer["retained"])
            if variant != "base" and reviews:
                summary["reviews"][stage] = trial.review_for(reviews, stage, key)
        commands = trial.first(answer["default"]["tests"])
        checked = []
        for row, attempt in zip(commands, attempts[stage], strict=True):
            trial.verify_run(case, full, row, attempt)
            checked.append(
                {
                    "command": row["command"],
                    "exact": attempt["exact"],
                    "ids": attempt["ids"],
                    "observed": [
                        r["id"] for r in attempt.get("run", {}).get("cases", [])
                    ],
                    "error": attempt.get("error"),
                    "rejected": attempt.get("rejected"),
                }
            )
        summary["attempts"][stage] = checked

    impact = baseline["impact"]
    for stage in ("impact", *trial.ARMS):
        if stage == "impact":
            page, sections = impact, ("likely_tests",)
        else:
            page = trial.load(study, stage, key)["retained"]
            sections = ("tests", "without_command")
        records = []
        for section in sections:
            for rank, row in enumerate(page[section], 1):
                match, ids = inventory.match(row)
                records.append(
                    {
                        "key": key,
                        "stage": stage,
                        "list": section,
                        "rank": rank,
                        "row": row,
                        "listed": fault and trial.listed(case, full, [row]),
                        "identity": match,
                        "ids": ids,
                        "witness_ids": sorted(witnesses.intersection(ids)),
                    }
                )
        rows.extend(records)
        summary["stages"][stage] = {
            **retrieval(records),
            "counts": {section: len(page[section]) for section in sections},
            "limits": page.get("limits", []),
            "broader": page.get("broader_commands", []),
            "identities": dict(Counter(r["identity"] for r in records)),
        }
    return summary, rows


def collect(study, out):
    trial.require(
        not out.resolve().is_relative_to(study.resolve()),
        "use a separate diagnosis directory",
    )
    recorded = validate_archive(study)
    root = (trial.OUT / "diagnosis").resolve()
    trial.require(
        out.resolve().is_relative_to(root) and out.resolve() != root,
        "use a new diagnosis directory",
    )
    cases = trial.inputs(trial.OUT / "private", freeze=False)
    keys = [case["id"] + "-" + v for case in cases for v in trial.VARIANTS]
    for stage in ("baseline", *trial.ARMS, "execute"):
        require_snapshots(study / stage, keys)
    try:
        current = trial.metadata()
        drift = [k for k in recorded if recorded[k] != current.get(k)]
    except (KeyError, OSError, subprocess.SubprocessError) as error:
        drift = [str(error)]
    reviews_path = trial.OUT / "reviews.json"
    reviews = trial.read(reviews_path) if reviews_path.exists() else None
    out.mkdir(parents=True, exist_ok=False)
    totals = Counter()
    with (
        (out / "cases.jsonl").open("x") as summaries,
        (out / "candidates.jsonl").open("x") as candidates,
    ):
        for case in cases:
            for variant in trial.VARIANTS:
                summary, rows = snapshot_records(study, case, variant, reviews)
                summaries.write(trial.encode(summary) + "\n")
                for row in rows:
                    candidates.write(trial.encode(row) + "\n")
                    totals[row["stage"], row["identity"]] += 1
    trial.store(
        out / "manifest.json",
        {
            "locks": LOCKS,
            "snapshots": len(keys),
            "drift": drift,
            "unsealed_review_sha256": trial.digest(reviews_path.read_bytes())
            if reviews
            else None,
            "output": trial.files(out),
        },
    )
    return {"snapshots": len(keys), "rows": sum(totals.values()), "drift": drift}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path, default=trial.OUT / "study")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(collect(args.archive, args.out)))
    except (OSError, ValueError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
