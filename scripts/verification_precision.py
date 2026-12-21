"""Freeze, validate and compare explicit test recommendations on trusted private fixtures."""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import tempfile
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from datetime import UTC, datetime
from pathlib import Path

from verification_replay import ROOT, audit_inputs, git, sha256_bytes, sha256_file

DATA = ROOT / "evals/change-verification/precision"
WORK = ROOT / "target/precision"
VARIANTS = ("base", "fault", "valid-01", "valid-02")
FAMILIES = ("marker_removed", "missing_convention", "registration_removed")


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def save_once(path, obj):
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("x", encoding="utf-8") as out:
        json.dump(obj, out, sort_keys=True)
        out.write("\n")


def hashes(root, *, workspace=False):
    entries = {}
    for path in sorted(root.rglob("*")):
        relative = path.relative_to(root)
        if workspace and relative.parts[0] in {".git", ".code-kb"}:
            continue
        if path.is_symlink():
            raise ValueError("symbolic link in replay inputs")
        if path.is_file():
            entries[relative.as_posix()] = sha256_file(path)
    return entries


def tree_digest(root):
    return sha256_bytes(
        json.dumps(hashes(root, workspace=True), sort_keys=True).encode()
    )


def check_source(root, expected):
    if tree_digest(root) != expected:
        raise ValueError("source bytes changed between check and execution")


def unique_tasks(tasks, previous):
    def key(task):
        return tuple(
            sorted(value for name, value in task.items() if name.startswith("base/"))
        )

    bases = {key(task) for task in previous}
    patches = {task["fault.patch"] for task in previous}
    for task in tasks:
        if not key(task) or key(task) in bases:
            raise ValueError("empty or repeated base")
        if task["fault.patch"] in patches:
            raise ValueError("repeated fault patch")
        patches.add(task["fault.patch"])
        bases.add(key(task))


def old_tasks():
    records = {}
    for line in (DATA.parent / "offline/input.sha256").read_text().splitlines():
        digest, name = line.split("  ", 1)
        if name.startswith("cases/"):
            _, case_id, item = name.split("/", 2)
            records.setdefault(case_id, {})[item] = digest
    return list(records.values())


def inventory_text(tasks):
    def opaque(path):
        kind, _, rest = path.partition("/")
        return f"{kind}/{sha256_bytes(rest.encode())}" if rest else path

    return "".join(
        f"{digest}  cases/{key}/{opaque(path)}\n"
        for key, files in tasks.items()
        for path, digest in files.items()
    )


def inputs(root, lock, freeze=False):
    cases = []
    tasks = {}
    for folder in sorted(root.iterdir()):
        if (
            not folder.is_dir()
            or folder.is_symlink()
            or not re.fullmatch(r"[A-Z]{2}\d{2}", folder.name)
        ):
            raise ValueError("unexpected private input")
        case = read(folder / "case.json")
        if case["id"] != folder.name or not all(
            case[k]
            for k in (
                "subject",
                "evidence",
                "request",
                "witness",
                "test_path",
                "runner",
                "language",
            )
        ):
            raise ValueError("invalid case record")
        if set(case["controls"]) != set(VARIANTS[2:]):
            raise ValueError("expected two registered controls")
        files = hashes(folder)
        if len({files[v + ".patch"] for v in VARIANTS[1:]}) != 3:
            raise ValueError("repeated edit within case")
        tasks[folder.name] = files
        cases.append(case)
    if Counter(c["family"] for c in cases) != Counter({key: 8 for key in FAMILIES}):
        raise ValueError("expected eight independent tasks per family")
    if len({c["language"] for c in cases}) < 4:
        raise ValueError("insufficient language diversity")
    unique_tasks(tasks.values(), old_tasks())
    inventory = inventory_text(tasks)
    if freeze:
        with lock.open("x", encoding="utf-8", newline="\n") as stream:
            stream.write(inventory)
    if lock.read_text(encoding="utf-8") != inventory:
        raise ValueError("confirmation inputs differ from freeze")
    audit_inputs(argparse.Namespace(hashes=lock))
    return cases


def overlay(root, protected):
    for rel in hashes(protected):
        target = root / rel
        if target.exists() or Path(rel).parts[0] in {".git", ".code-kb"}:
            raise ValueError("protected files must be additive")
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(protected / rel, target)


def materialize(folder, variant, root):
    shutil.copytree(folder / "base", root)
    git(root, "init", "-q")
    git(root, "config", "core.autocrlf", "false")
    git(root, "add", "-f", ".")
    git(
        root,
        "-c",
        "user.email=replay@example.invalid",
        "-c",
        "user.name=Replay",
        "-c",
        "commit.gpgSign=false",
        "commit",
        "-qm",
        "base",
    )
    if variant != "base":
        git(root, "apply", str((folder / f"{variant}.patch").resolve()))
    return tree_digest(root)


def validate_inventory(case, variant, result):
    cases = result["cases"]
    if len({r["id"] for r in cases}) != len(cases) or any(
        r["outcome"] not in {"passed", "failed", "skipped"} for r in cases
    ):
        raise ValueError("ambiguous test inventory")
    failed = {r["method"] for r in cases if r["outcome"] == "failed"}
    if variant == "fault":
        if sum(r["method"] == case["witness"] for r in cases) > 1:
            raise ValueError("ambiguous witness method across eligible cases")
        if case["witness"] not in failed or result["exit"] != 1:
            raise ValueError("missing failing witness")
    elif result["exit"] or failed:
        raise ValueError("unclean base or control")
    if (
        variant == "base"
        and len({r["method"] for r in cases if r["outcome"] == "passed"}) < 4
    ):
        raise ValueError("fewer than four passing methods")


def compare_discovery(case, variant, base, actual):
    change = case.get("discovery", {}).get(variant, {})
    before = {r["id"]: r["method"] for r in base}
    after = {r["id"]: r["method"] for r in actual}
    if (
        Counter(after[k] for k in after.keys() - before.keys())
        != Counter(change.get("added", []))
        or Counter(before[k] for k in before.keys() - after.keys())
        != Counter(change.get("removed", []))
        or any(after[k] != before[k] for k in before.keys() & after.keys())
    ):
        raise ValueError("unregistered inventory change")


def validate_discovery(cases, rows):
    by_task = {(r["id"], r["variant"]): r["full"]["cases"] for r in rows}
    for case in cases:
        key = case["id"]
        for variant in VARIANTS[1:]:
            compare_discovery(
                case, variant, by_task[key, "base"], by_task[key, variant]
            )


def exact_run(ids, full, actual):
    expected = Counter(ids)
    if not expected or any(n != 1 for n in expected.values()):
        return False
    subset = [r for r in full if r["id"] in expected]
    if Counter(r["id"] for r in subset) != expected:
        return False
    return Counter((r["id"], r["outcome"]) for r in subset) == Counter(
        (r["id"], r["outcome"]) for r in actual
    )


def first_commands(report):
    return list(dict.fromkeys(report["tests"]))[:3]


def finding_tests(report):
    return [test for finding in report.get("findings", []) for test in finding["tests"]]


def commands(report):
    extra = [test["command"] for test in finding_tests(report) if test.get("command")]
    return list(dict.fromkeys(report["tests"] + extra))


def selection(case, report, runs, full=()):
    witness = case["witness"]

    def names(test):
        return (
            test["path"] == case["test_path"]
            and re.split(r"::|[.]", test["name"])[-1] == witness
        )

    witness_ids = {r["id"] for r in full if r["method"] == witness}
    bound = {
        r["command"] for r in runs if witness_ids.intersection(r.get("expected", []))
    }
    hits = {
        run["command"]
        for run in runs
        if run["exact"]
        and any(
            row["method"] == witness and row["outcome"] == "failed"
            for row in run["execution"]["cases"]
        )
    }
    bound.update(hits)
    retained = list(dict.fromkeys(report["tests"]))
    ranked = first_commands(report)
    named = [cmd in bound for cmd in retained]
    named += [names(test) for test in report.get("tests_without_command", [])]
    examples = finding_tests(report)
    specific = list(dict.fromkeys(t["command"] for t in examples if t.get("command")))
    return {
        "anywhere": any(named) or any(map(names, examples)) or bool(hits),
        "named": any(named[:3]),
        "hit": bool(hits.intersection(ranked)),
        "finding_named": any(map(names, examples[:3])),
        "finding_hit": bool(hits.intersection(specific[:3])),
        "rejected": sum(not run["exact"] for run in runs if run["command"] in ranked),
        "fallback": bool(report.get("broader_test_command")),
        "selected_cases": sum(
            len(run["execution"]["cases"])
            for run in runs
            if run["command"] in ranked and "execution" in run
        ),
    }


def require_complete(ids, records):
    pairs = Counter((r["id"], r["variant"]) for r in records)
    if pairs != Counter((key, v) for key in ids for v in VARIANTS):
        raise ValueError("incomplete or repeated observations")


def check(binary, root):
    env = {
        **os.environ,
        "CODE_KB_NO_TELEMETRY": "1",
        "JULIE_EXTRACT_BIN": str(ROOT / ".tools/julie-extract"),
    }

    def invoke(*args):
        result = subprocess.run(
            [binary, "--root", root, "check", "--base", "HEAD", *args],
            cwd=root,
            env=env,
            capture_output=True,
            text=True,
            timeout=120,
            check=False,
        )
        if result.returncode not in (0, 3):
            raise ValueError(f"check failed: {result.stderr[:500]}")
        return result

    data = invoke("--json", "--fail-on-proven")
    text = invoke()
    if text.returncode:
        raise ValueError("ordinary check unexpectedly blocked")
    return {
        "json": json.loads(data.stdout),
        "text": text.stdout,
        "exit": data.returncode,
    }


def exact_attempt(attempt, inventory):
    result = attempt.get("execution")
    if not result:
        return False
    failed = any(row["outcome"] == "failed" for row in result["cases"])
    return result["exit"] == int(failed) and exact_run(
        attempt.get("expected", []), inventory, result["cases"]
    )


def verify_attempt(attempt, inventory):
    if attempt["exact"] != exact_attempt(attempt, inventory):
        raise ValueError("selected outcome no longer matches inventory")


def run_selected(root, case, command, inventory):
    from precision_runner import intended_ids, run_inventory

    attempt = {"command": command, "exact": False}
    try:
        attempt["expected"] = intended_ids(command, case, inventory)
    except ValueError as error:
        attempt["rejected"] = str(error)
    try:
        result = run_inventory(root, case, command)
    except (ValueError, OSError, subprocess.TimeoutExpired) as error:
        attempt["error"] = str(error)
        return attempt
    attempt["execution"] = result
    attempt["exact"] = exact_attempt(attempt, inventory)
    return attempt


def record(folder, case, variant, out, binary, oracle, context):
    from precision_runner import run_inventory

    row = {"id": case["id"], "variant": variant, "development_trace": None, **context}
    path = out / f"{case['id']}-{variant}.json"
    if path.exists():
        raise FileExistsError(path)
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp) / "project"
        row["source"] = materialize(folder, variant, root)
        if binary is None:
            overlay(root, folder / "protected")
            row["test_source"] = tree_digest(root)
            row["full"] = run_inventory(root, case)
            validate_inventory(case, variant, row["full"])
        else:
            truth = read(oracle / path.name)
            if truth["lock"] != row["lock"] or row["source"] != truth["source"]:
                raise ValueError("independent replay inputs changed")
            row["check"] = check(binary, root)
            check_source(root, truth["source"])
            row["selected"] = []
            for index, command in enumerate(commands(row["check"]["json"])):
                work = Path(tmp) / f"run{index}"
                shutil.copytree(
                    root, work, ignore=shutil.ignore_patterns(".code-kb", ".git")
                )
                check_source(work, truth["source"])
                overlay(work, folder / "protected")
                check_source(work, truth["test_source"])
                row["selected"].append(
                    run_selected(work, case, command, truth["full"]["cases"])
                )
    save_once(path, row)
    return row


def proven(report):
    return sorted(
        (change["path"], change["display"], site["path"], site["line"])
        for change in report["changes"]
        for site in change["proven"]
    )


def judge(case, row, verdict, full=()):
    report = row["check"]["json"]
    if row["check"]["exit"] != (3 if proven(report) else 0):
        raise ValueError("exit inconsistent with proven sites")
    findings = report.get("findings", [])
    actions = {
        i
        for i, finding in enumerate(findings)
        if finding.get("disposition", "review") == "review"
    }
    correct = set(verdict["useful"])
    if (
        not correct.issubset(actions)
        or len(correct) != len(verdict["useful"])
        or any(findings[i]["kind"] != case["family"] for i in correct)
        or (correct and row["variant"] != "fault")
        or not isinstance(verdict["instruction"], bool)
    ):
        raise ValueError("invalid review")
    alert = bool(actions) or verdict["instruction"]
    hidden = any(
        f["kind"] == case["family"] for i, f in enumerate(findings) if i not in actions
    )
    result = {
        "alert": alert,
        "alerts": len(actions),
        "useful_diff": bool(correct),
        "useful_findings": len(correct),
        "observations": len(findings) - len(actions),
        "hidden": row["variant"] == "fault" and hidden and not correct,
        "noisy": row["variant"] in VARIANTS[2:] and alert,
        "false_block": row["variant"] != "fault" and row["check"]["exit"] == 3,
    }
    if row["variant"] == "fault":
        result.update(selection(case, report, row["selected"], full))
    return result


def score(cases, args):
    lock = sha256_file(args.lock)
    julie = sha256_file(ROOT / ".tools/julie-extract")
    reviews = read(args.reviews)
    if len(set(reviews["readers"])) < 2 or not reviews["resolved"]:
        raise ValueError("adjudication incomplete")
    totals, proven_sites, exact_hits = {}, {}, {}
    for arm in ("release", "milestone", "candidate"):
        records = [read(path) for path in (args.out / arm).glob("*.json")]
        require_complete([c["id"] for c in cases], records)
        lookup = {case["id"]: case for case in cases}
        if len({row["binary"] for row in records}) != 1:
            raise ValueError("mixed candidate")
        grouped = {family: Counter() for family in FAMILIES}
        hits, sites = [], {}
        for row in records:
            key = f"{row['id']}-{row['variant']}"
            truth = read(args.oracle / f"{key}.json")
            if (
                row["lock"] != lock
                or truth["lock"] != lock
                or row["source"] != truth["source"]
                or row["julie"] != julie
            ):
                raise ValueError("unmatched capture")
            report = row["check"]["json"]
            if commands(report) != [run["command"] for run in row["selected"]]:
                raise ValueError("missing selected execution")
            sites[key] = proven(report)
            if row["variant"] == "base":
                if sites[key] or report.get("findings"):
                    raise ValueError("unexpected clean base alert")
                continue
            case = lookup[row["id"]]
            validate_inventory(case, row["variant"], truth["full"])
            for attempt in row["selected"]:
                verify_attempt(attempt, truth["full"]["cases"])
            result = judge(case, row, reviews[arm][key], truth["full"]["cases"])
            grouped[case["family"]].update(result)
            if result.get("hit"):
                hits.append(row["id"])
        totals[arm] = grouped
        proven_sites[arm], exact_hits[arm] = sites, hits
    lost = {
        arm: sorted(set(exact_hits[arm]) - set(exact_hits["candidate"]))
        for arm in ("release", "milestone")
    }
    changes = {
        arm: [k for k, value in sites.items() if proven_sites["candidate"][k] != value]
        for arm, sites in proven_sites.items()
    }
    save_once(
        args.out / "scores.json",
        {"totals": totals, "displaced": lost, "proven_changes": changes},
    )


def verify_executable(program, expected):
    if sha256_file(program) != expected:
        raise ValueError("executable changed during capture")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["freeze", "validate", "capture", "score"])
    parser.add_argument("--cases", type=Path, default=WORK / "private")
    parser.add_argument("--lock", type=Path, default=DATA / "input.sha256")
    parser.add_argument("--oracle", type=Path, default=WORK / "oracle")
    parser.add_argument("--out", type=Path)
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--reviews", type=Path)
    parser.add_argument("--jobs", type=int, default=3)
    args = parser.parse_args()
    cases = inputs(args.cases, args.lock, args.action == "freeze")
    if args.action == "freeze":
        return
    if args.action == "score":
        if not args.out or not args.reviews:
            parser.error("score requires --out and --reviews")
        score(cases, args)
        return
    context = {"lock": sha256_file(args.lock), "utc": datetime.now(UTC).isoformat()}
    binary, out = None, args.oracle
    if args.action == "capture":
        if not args.binary or not args.out:
            parser.error("capture requires --binary and --out")
        binary, out = args.binary.resolve(), args.out
        context.update(
            binary=sha256_file(binary), julie=sha256_file(ROOT / ".tools/julie-extract")
        )
    out.mkdir(parents=True, exist_ok=False)

    def run(pair):
        case, variant = pair
        return record(
            args.cases / case["id"], case, variant, out, binary, args.oracle, context
        )

    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        rows = list(pool.map(run, [(c, v) for c in cases for v in VARIANTS]))
    require_complete([case["id"] for case in cases], rows)
    if binary is None:
        validate_discovery(cases, rows)
    else:
        verify_executable(binary, context["binary"])
        verify_executable(ROOT / ".tools/julie-extract", context["julie"])
    inputs(args.cases, args.lock)
    if sha256_file(args.lock) != context["lock"]:
        raise ValueError("lock changed during capture")
    print(f"Recorded {len(rows)} independent observations")


if __name__ == "__main__":
    main()
