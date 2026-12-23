"""Join the sealed test selection trial to its runner inventories without scoring."""

import argparse
import ast
import json
import os
import shlex
import sqlite3
import subprocess
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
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


def inventory_command(runner, item):
    project, target, *names = item["id"].split("::")
    method = item["method"]
    if runner == "pytest":
        args = ["pytest", "::".join([target, *names[:-1], method])]
    elif runner == "node":
        literal = "".join("\\" + c if c in "\\^$.*+?()[]{}|" else c for c in method)
        args = ["node", "--test-name-pattern", f"^{literal}$", target]
    elif runner == "go":
        args = [
            "go",
            "test",
            "-run",
            f"^{method}$",
            "." if target == "." else "./" + target,
        ]
    elif runner == "dotnet":
        args = [
            "dotnet",
            "test",
            project,
            "--filter",
            f"FullyQualifiedName~{target}.{method}",
        ]
    else:
        raise ValueError("unsupported control runner")
    return shlex.join(args)


def method_check(case, full, row, ids, withheld):
    """Require the selector and the source location to identify the very same cases."""
    trial.require(ids, "no registered identity")
    source = next((r for r in full["cases"] if r["id"] == ids[0]), None)
    trial.require(source is not None, "unknown method")
    trial.require(
        not any(part.startswith("-") for part in PurePosixPath(row["path"]).parts),
        "unsafe option path",
    )
    command = (
        inventory_command(case["runner"], source) if withheld is None else withheld
    )
    trial.require(all(c.isprintable() for c in command), "unsafe command text")
    trial.require(
        all(".." not in PurePosixPath(arg).parts for arg in shlex.split(command)),
        "command escapes project",
    )
    resolved = trial.resolve(dict(row, command=command), case, full)
    trial.require(Counter(resolved) == Counter(ids), "wrong method or parameter set")
    return {
        "command": command,
        "ids": resolved,
        "origin": "inventory" if withheld is None else "withheld",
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


def location(row):
    return (row["path"], row["line"], row["name"])


def decisions(key, frozen, trace):
    trial.require(trace["case_key"] == key, "wrong trace key")
    trial.require(trace["report"] == frozen, f"{key} differs from the sealed answer")
    safety = {}
    commands = {}
    displayed = {}
    gates = {
        "candidate_before_unsafe_gate": safety,
        "candidate_before_attribution_gate": commands,
        "candidate_after_attribution_gate": displayed,
    }
    for event in trace["events"]:
        if event["stage"] != "attribution" or event["decision"] not in gates:
            continue
        gate = gates[event["decision"]]
        identity = location(event["candidate"])
        trial.require(identity not in gate, "ambiguous trace decision")
        trial.require("command" in event["details"], "missing command decision")
        if gate is safety:
            trial.require(event["outcome"] == "accepted", "unsafe candidate in trace")
        gate[identity] = event["details"]["command"]
    trial.require(
        safety == commands and commands.keys() == displayed.keys(),
        "missing or inconsistent trace decision",
    )
    for row in frozen["tests"] + frozen["without_command"]:
        identity = location(row)
        trial.require(
            identity in displayed and displayed[identity] == row["command"],
            "trace does not explain displayed command",
        )
        if row["command"]:
            trial.require(row["command"] == commands[identity], "command drift")
    return commands


def attempt(case, full, record, withheld):
    result = {"key": record["key"], "rank": record["rank"], "withheld": withheld}
    if record["identity"] != "unique":
        return result | {"status": record["identity"]}
    try:
        check = method_check(case, full, record["row"], record["ids"], withheld)
    except ValueError as error:
        return result | {"status": "rejected", "error": str(error)}
    result.update(check)
    variant = record["key"].split("-")[1]
    with trial.snapshot(trial.OUT / "private" / case["id"], variant) as tree:
        try:
            actual = trial.run_inventory(tree, case, check["command"])
        except FileNotFoundError as error:
            return result | {"status": "unavailable", "error": str(error)}
        except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as error:
            return result | {"status": "runner_error", "error": str(error)}
    status = "exact" if trial.exact(check["ids"], full, actual) else "different"
    return result | {"status": status, "actual": actual}


def probe_environment(extractor=trial.OUT / "legacy-3.14/julie-extract"):
    trial.require(
        trial.digest(extractor.read_bytes()) == trial.PIN["julie"], "wrong extractor"
    )
    return dict(
        os.environ,
        JULIE_EXTRACT_BIN=str(extractor),
        CODE_KB_NO_TELEMETRY="1",
        PYTHONDONTWRITEBYTECODE="1",
    )


def trace_snapshot(study, out, probe, env, key):
    frozen = trial.load(study, "s3", key)["retained"]
    task, variant = key.split("-")
    path = out / "probes" / (key + ".json")
    with trial.snapshot(trial.OUT / "private" / task, variant) as tree:
        original = trial.call(
            tree,
            trial.OUT / "bin/s3",
            "blast-radius",
            "--tests-only",
            "--limit",
            "200",
            "--json",
            env=env,
        )
        trial.store(out / "original" / path.name, json.loads(original))
        trial.require(json.loads(original) == frozen, f"{key} frozen binary diverged")
        trial.call(
            tree,
            probe,
            "test_selection::diagnosis_probe::selection_diagnosis_probe_exports_report_and_trace",
            "--exact",
            "--nocapture",
            env=dict(
                env,
                CODE_KB_DIAG_ROOT=str(tree),
                CODE_KB_DIAG_KEY=key,
                CODE_KB_DIAG_TRACE=str(path),
            ),
        )
        if variant == "fault":
            index = (tree / ".code-kb/artifact.db").as_uri() + "?mode=ro"
            with (
                closing(sqlite3.connect(index, uri=True)) as source,
                closing(sqlite3.connect(out / "facts" / (key + ".db"))) as backup,
            ):
                source.backup(backup)
                backup.execute("PRAGMA journal_mode=DELETE")
    trace = trial.read(path)
    return trace, decisions(key, frozen, trace)


def investigate(study, out, probe, cases, keys):
    trial.require(probe.is_file(), "missing test-only probe")
    env = probe_environment()
    (out / "probes").mkdir()
    (out / "facts").mkdir()
    commands = {}
    with (
        ThreadPoolExecutor(max_workers=3) as pool,
        (out / "trace.jsonl").open("x") as traces,
    ):
        for key, (trace, decisions_by_row) in zip(
            keys,
            pool.map(lambda key: trace_snapshot(study, out, probe, env, key), keys),
            strict=True,
        ):
            traces.write(trial.encode(trace) + "\n")
            commands[key] = decisions_by_row
    by_task = {case["id"]: case for case in cases}

    def run(record):
        key = record["key"]
        case = by_task[key.split("-")[0]]
        full = trial.load(study, "baseline", key)["full"]
        return attempt(case, full, record, commands[key][location(record["row"])])

    totals = Counter()
    with (
        (out / "candidates.jsonl").open() as source,
        (out / "attempts.jsonl").open("x") as dest,
        ThreadPoolExecutor(max_workers=3) as pool,
    ):
        records = (
            r
            for r in map(json.loads, source)
            if r["stage"] == "s3" and r["list"] == "without_command"
        )
        for result in pool.map(run, records):
            dest.write(trial.encode(result) + "\n")
            totals[result["status"]] += 1
    return {
        "probe_sha256": trial.digest(probe.read_bytes()),
        "traces": len(commands),
        "attempts": dict(totals),
    }


def collect(study, out, probe=None):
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
    evidence = {}
    if probe is not None:
        trial.require(not drift, "cannot probe with environment drift")
        evidence = investigate(study, out.resolve(), probe.resolve(), cases, keys)
        validate_archive(study)
        trial.inputs(trial.OUT / "private", freeze=False)
    trial.store(
        out / "manifest.json",
        {
            **evidence,
            "locks": LOCKS,
            "snapshots": len(keys),
            "drift": drift,
            "unsealed_review_sha256": trial.digest(reviews_path.read_bytes())
            if reviews
            else None,
            "output": trial.files(out),
        },
    )
    return {
        **evidence,
        "snapshots": len(keys),
        "rows": sum(totals.values()),
        "drift": drift,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path, default=trial.OUT / "study")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument(
        "--probe", type=Path, help="Run the trusted test-only probe and method controls"
    )
    args = parser.parse_args()
    try:
        print(json.dumps(collect(args.archive, args.out, args.probe)))
    except (OSError, ValueError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
