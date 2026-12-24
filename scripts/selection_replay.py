"""Record a locked comparison of tests suggested for uncommitted changes."""

import argparse
import hashlib
import json
import os
import platform
import re
import shutil
import statistics
import subprocess
import tempfile
import time
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from datetime import UTC, datetime
from pathlib import Path

from precision_runner import intended_ids, run_inventory

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "target/selection"
LOCK = ROOT / "evals/test-selection/input.sha256"
VARIANTS = ("base", "fault", "valid", "restraint")
ARMS = ("s1", "s2", "s3")
BASES = ("release", "research")
PIN = {
    "release": "724c9f5b728fba7a2272ea6169132a6aa68d7ca8d85f524b721123e0f7d4041e",
    "research": "b284d73daa0d797220b675ab4db5eff8fc1e69303dc496b3dd1b8ebb58701fad",
    "julie": "1d1d8c8392b2846ef186a797fd84e01ee84149bd797ef672b30eb0c45ecdf077",
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def encode(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"))


def read(path):
    return json.loads(path.read_text())


def store(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("x", encoding="utf-8") as out:
        out.write(encode(value) + "\n")


def digest(data):
    return hashlib.sha256(data).hexdigest()


def files(root, workspace=False):
    result = {}
    for path in root.rglob("*"):
        key = path.relative_to(root)
        if workspace and key.parts[0] in {".git", ".code-kb"}:
            continue
        require(not path.is_symlink(), "link in input")
        if path.is_file():
            require(not set(key.parts) & {".git", ".code-kb"}, "nested repository")
            result[key.as_posix()] = digest(path.read_bytes())
    return result


def check_tree(root, lock):
    current = files(root, True)
    extras = set(current) - set(lock)
    require(
        all(
            {".pytest_cache", "__pycache__", "obj", "bin", "TestResults"}
            & set(Path(p).parts)
            for p in extras
        ),
        "unregistered output",
    )
    require(all(current.get(k) == v for k, v in lock.items()), "source changed")


def inputs(root, freeze):
    folders = sorted(root.iterdir())
    keys = []
    cases = []
    for folder in folders:
        case = read(folder / "case.json")
        require(
            folder.name == case["id"] and re.fullmatch("[A-Z][0-9]{2}", folder.name),
            "case identity",
        )
        require(all((folder / v).is_dir() for v in VARIANTS), "missing source")
        require(
            len(set(case["competitors"])) >= 5
            and case["rationale"]
            and case["witnesses"],
            "missing expectations",
        )
        require(
            case["relevant"]["valid"]
            and (case["restraint"] != "none" or not case["relevant"]["restraint"]),
            "control registration",
        )
        for field in ("multi", "real", "ambiguous", "direct"):
            require(isinstance(case[field], bool), field)
        if case["real"]:
            require(re.fullmatch("[a-f0-9]{40}", case["revision"]), "unpinned source")
        hashes = files(folder)
        for v in VARIANTS:
            sample = {
                k[len(v) + 1 :]: val
                for k, val in hashes.items()
                if k.startswith(v + "/")
            }
            require(sample, "empty variant")
            if v == "base":
                base = sample
            else:
                require(base | sample != base, "unchanged source")
            keys.append(
                digest(encode(base | sample).encode()) + "  " + folder.name + "/" + v
            )
        keys.append(digest(encode(hashes).encode()) + "  " + folder.name + "/manifest")
        cases.append(case)
    require(
        Counter(c["family"] for c in cases) == {"body": 8, "member": 8, "indirect": 8},
        "families",
    )
    require(
        Counter(c["restraint"] for c in cases) == {"cosmetic": 12, "none": 12},
        "restraint",
    )
    require(
        {c["runner"] for c in cases} == {"pytest", "go", "node", "dotnet"}, "runners"
    )
    require(len({c["repository"] for c in cases if c["real"]}) >= 3, "projects")
    for field, count in (("real", 8), ("multi", 6), ("ambiguous", 4)):
        require(sum(c[field] for c in cases) >= count, field)
    require(
        len({k.split()[0] for k in keys if k.endswith("/fault")}) == 24,
        "repeated fault",
    )
    data = "\n".join(keys) + "\n"
    if freeze:
        with LOCK.open("x") as f:
            f.write(data)
    require(LOCK.read_text() == data, "changed input lock")
    return cases


def inventory(run, witnesses):
    cases = run["cases"]
    ids = {c["id"] for c in cases}
    require(cases and len(cases) == len(ids), "empty or duplicate ID")
    require(
        {c["id"] for c in cases if c["outcome"] == "failed"} == set(witnesses),
        "witness mismatch",
    )
    require(run["exit"] == int(bool(witnesses)), "unexpected exit")
    require(
        all(c["outcome"] in ("passed", "skipped", "failed") for c in cases),
        "unexpected outcome",
    )
    return ids


def compare_inventory(base, run):
    def keys(r):
        return Counter(
            (x["id"], x["method"], x["outcome"] == "skipped") for x in r["cases"]
        )

    require(keys(base) == keys(run), "inventory changed")


def exact(ids, full, actual):
    wanted = set(ids)
    expected = [row for row in full["cases"] if row["id"] in wanted]
    return (
        bool(wanted)
        and len(expected) == len(wanted) == len(ids)
        and all(r["outcome"] != "skipped" for r in expected)
        and actual["exit"] == int(any(r["outcome"] == "failed" for r in expected))
        and Counter(map(encode, expected)) == Counter(map(encode, actual["cases"]))
    )


def resolve(row, case, full):
    ids = intended_ids(row["command"], case, full["cases"])
    if "name" in row:
        seen = [r for r in full["cases"] if r["id"] in ids]
        for r in seen:
            name = r["method"]
            require(
                row["name"] in (name, r["id"].split("::")[-2] + "::" + name)
                or row["name"].endswith("::" + name)
                and row["name"][: -len(name) - 2]
                == r["id"].split("::")[-2].split(".")[-1],
                "wrong displayed method",
            )
            if case["runner"] in ("pytest", "node"):
                require(row["path"] == r["id"].split("::")[1], "wrong displayed path")
            if case["runner"] == "go":
                require(
                    Path(row["path"]).parent.as_posix() == r["id"].split("::")[1],
                    "wrong package",
                )
            if case["runner"] == "dotnet":
                require(
                    Path(row["path"]).is_relative_to(
                        Path(r["id"].split("::")[0]).parent
                    ),
                    "wrong project",
                )
    return ids


def check_page(page, retained):
    for key in ("tests", "without_command"):
        require(page[key] == retained[key][:3], "default and retained order differ")
    for key in ("limits", "broader_commands", "tests_found", "without_command_found"):
        require(page.get(key) == retained.get(key), "page metadata differs")


def first(rows):
    unique = {}
    for row in rows:
        unique.setdefault(row["command"], row)
    return list(unique.values())[:3]


def pool(page):
    return {key: sorted(map(encode, page[key])) for key in ("tests", "without_command")}


def time_ratio(query, commands, full, hit):
    return (query + sum(commands) + (0 if hit else full)) / full


def call(root, *args, env=None):
    return subprocess.run(
        args, cwd=root, env=env, capture_output=True, text=True, check=True, timeout=120
    ).stdout


@contextmanager
def snapshot(folder, variant):
    with tempfile.TemporaryDirectory(prefix="selection-") as d:
        tree = Path(d) / "repo"
        shutil.copytree(folder / "base", tree)
        call(tree, "git", "init", "-q")
        call(tree, "git", "add", "-f", ".")
        call(
            tree,
            "git",
            "-c",
            "user.name=Replay",
            "-c",
            "user.email=offline@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "base",
            env=dict(
                os.environ,
                GIT_AUTHOR_DATE="2026-12-21T00:00:00Z",
                GIT_COMMITTER_DATE="2026-12-21T00:00:00Z",
            ),
        )
        original = files(folder / "base")
        overlay = files(folder / variant)
        expected = original | overlay
        changed = {p for p in overlay if original.get(p) != overlay[p]}
        if variant != "base":
            shutil.copytree(folder / variant, tree, dirs_exist_ok=True)
            for name in changed & original.keys():
                stamp = int((folder / "base" / name).stat().st_mtime) + 2
                os.utime(tree / name, (stamp, stamp))
        tracked = call(tree, "git", "diff", "--no-renames", "--name-only", "-z", "HEAD")
        other = call(tree, "git", "ls-files", "--others", "--exclude-standard", "-z")
        visible = set((tracked + other).split(chr(0))) - {""}
        require(visible == changed, "Git diff does not match registered changes")
        check_tree(tree, expected)
        yield tree
        check_tree(tree, expected)


def query(tree, arm):
    binary = OUT / "bin" / arm
    if arm in BASES:
        report = json.loads(call(tree, binary, "check", "--base", "HEAD", "--json"))
        default = {
            "tests": [{"command": cmd} for cmd in report["tests"]],
            "without_command": report.get("tests_without_command", []),
        }
        return {"default": default, "retained": default, "report": report}
    args = (binary, "blast-radius", "--tests-only")
    default = json.loads(call(tree, *args, "--json"))
    retained = json.loads(call(tree, *args, "--limit", "200", "--json"))
    check_page(default, retained)
    text = call(tree, *args)
    require(all(t["command"] in text for t in default["tests"]), "invisible command")
    return {"default": default, "retained": retained, "text": text}


def eligible_suite(tree, case):
    command = case.get("command")
    if command is not None:
        path = case["test_path"]
        require(
            case["runner"] == "pytest"
            and path.endswith(".py")
            and "::" not in path
            and command == "pytest " + path,
            "invalid registered suite",
        )
    return run_inventory(tree, case, command)


def baseline(case, folder, variant):
    with snapshot(folder, variant) as tree:
        full = eligible_suite(tree, case)
    ids = inventory(full, case["witnesses"] if variant == "fault" else [])
    require(
        sum(r["outcome"] != "skipped" for r in full["cases"]) >= 12,
        "too few eligible tests",
    )
    if variant in ("valid", "restraint"):
        require(set(case["relevant"][variant]) <= ids, "unknown control")
    answers = {}
    for arm in BASES:
        with snapshot(folder, variant) as tree:
            if arm == "release":
                answers["impact"] = json.loads(
                    call(
                        tree,
                        OUT / "bin" / arm,
                        "blast-radius",
                        "--json",
                        "--limit",
                        "200",
                    )
                )
            answers[arm] = query(tree, arm)
    return {"full": full, **answers}


def observe(tree, case, full, row):
    try:
        ids = resolve(row, case, full)
    except ValueError as error:
        ids = []
        rejected = str(error)
    else:
        rejected = None
    try:
        run = run_inventory(tree, case, row["command"])
    except (ValueError, RuntimeError, OSError, subprocess.TimeoutExpired) as error:
        return {"exact": False, "error": str(error), "rejected": rejected, "ids": []}
    return {
        "exact": exact(ids, full, run),
        "ids": ids,
        "run": run,
        "rejected": rejected,
    }


def capture(case, folder, variant, arm):
    with snapshot(folder, variant) as tree:
        return query(tree, arm)


def runs(case, folder, variant, answers, full):
    results = {}
    done = {}
    for arm in (*BASES, *ARMS):
        attempts = []
        for row in first(answers[arm]["default"]["tests"]):
            key = encode([row.get("path"), row.get("name"), row["command"]])
            if key not in done:
                with snapshot(folder, variant) as tree:
                    done[key] = observe(tree, case, full, row)
            attempts.append(done[key])
        results[arm] = attempts
    return results


def timed(case, folder, arm, full, answer, repetition):
    def suite():
        with snapshot(folder, "fault") as tree:
            start = time.monotonic()
            run = eligible_suite(tree, case)
            seconds = time.monotonic() - start
            inventory(run, case["witnesses"])
            compare_inventory(full, run)
            return seconds

    def selected():
        with snapshot(folder, "fault") as tree:
            args = (OUT / "bin" / arm, "blast-radius", "--tests-only", "--json")
            call(tree, *args)
            start = time.monotonic()
            page = json.loads(call(tree, *args))
            query_seconds = time.monotonic() - start
            require(page == answer["default"], "timed results changed")
            seconds = []
            for row in first(page["tests"]):
                start = time.monotonic()
                result = observe(tree, case, full, row)
                seconds.append(time.monotonic() - start)
                if hit(case, result):
                    return query_seconds, seconds, True
            return query_seconds, seconds, False

    if repetition % 2:
        q, commands, found = selected()
        total = suite()
    else:
        total = suite()
        q, commands, found = selected()
    fallback = 0 if found else suite()
    return {
        "query": q,
        "commands": commands,
        "hit": found,
        "full": total,
        "fallback": fallback,
        "ratio": time_ratio(q, commands + [fallback], total, True),
    }


def passing_cost(case, folder, variant, arm, full, answer):
    with snapshot(folder, variant) as tree:
        args = (OUT / "bin" / arm, "blast-radius", "--tests-only", "--json")
        call(tree, *args)
        start = time.monotonic()
        page = json.loads(call(tree, *args))
        require(page == answer["default"], "timed results changed")
        for row in first(page["tests"]):
            observe(tree, case, full, row)
        return time.monotonic() - start


def hit(case, result):
    return result["exact"] and bool(set(result["ids"]) & set(case["witnesses"]))


def verify_run(case, full, row, run):
    if "run" not in run:
        require(not run["exact"] and "error" in run, "missing attempt")
        return
    try:
        ids = resolve(row, case, full)
    except ValueError:
        ids = []
    require(
        ids == run["ids"] and exact(ids, full, run["run"]) == run["exact"],
        "altered outcome",
    )


def listed(case, full, rows):
    for r in full["cases"]:
        if r["id"] not in case["witnesses"]:
            continue
        parts = r["id"].split("::")
        for t in rows:
            owner, _, method = t["name"].rpartition("::")
            if method != r["method"] or (
                owner and owner not in (parts[-2], parts[-2].split(".")[-1])
            ):
                continue
            path = Path(t["path"])
            if case["runner"] == "go" and path.parent.as_posix() != parts[1]:
                continue
            if case["runner"] in ("pytest", "node") and path.as_posix() != parts[1]:
                continue
            if case["runner"] == "dotnet" and not path.is_relative_to(
                Path(parts[0]).parent
            ):
                continue
            return True
    return False


def load(out, stage, key):
    return read(out / stage / (key + ".json"))


def answers_for(out, key):
    base = load(out, "baseline", key)
    return {**base, **{arm: load(out, arm, key) for arm in ARMS}}


def review_for(reviews, arm, key):
    verdict = reviews["resolved"][arm][key]
    require(
        isinstance(verdict["noise"], bool) and isinstance(verdict["overclaim"], bool),
        "missing review",
    )
    return verdict


def score(cases, out, reviews):
    require(len(set(reviews["readers"])) >= 2, "independent readers required")
    result = {}
    for arm in (*BASES, *ARMS):
        counts = Counter()
        breadth = []
        latency = []
        gained = []
        direct = []
        diagnostics = {}
        overhead = []
        passing = []
        for case in cases:
            for v in VARIANTS:
                key = case["id"] + "-" + v
                data = answers_for(out, key)
                full = data["full"]
                answer = data[arm]
                attempts = load(out, "execute", key)[arm]
                rows = first(answer["default"]["tests"])
                for row, attempt in zip(rows, attempts, strict=True):
                    verify_run(case, full, row, attempt)
                    counts["commands"] += 1
                    if not attempt["exact"]:
                        counts["invalid"] += 1
                if v == "base":
                    counts["base_commands"] += len(rows)
                    continue
                if arm in ARMS:
                    verdict = review_for(reviews, arm, key)
                    counts["overclaim"] += verdict["overclaim"]
                if v != "fault":
                    selected = set().union(*(a["ids"] for a in attempts if a["exact"]))
                    counts["relevant_" + v] += bool(
                        selected.intersection(case["relevant"][v])
                    )
                    if v == "restraint" and case["restraint"] == "none":
                        counts["neutral_commands"] += bool(rows)
                    overhead.append(
                        sum(a.get("run", {}).get("seconds", 0) for a in attempts)
                    )
                    if arm in ARMS:
                        counts["noise"] += verdict["noise"]
                        if case["real"]:
                            passing.append(load(out, "timing", key)[arm])
                    continue
                rank = next((i for i, a in enumerate(attempts, 1) if hit(case, a)), 0)
                selected = {
                    row["id"]
                    for attempt in attempts
                    for row in attempt.get("run", {}).get("cases", [])
                    if row["outcome"] != "skipped"
                }
                eligible = sum(r["outcome"] != "skipped" for r in full["cases"])
                breadth.append(len(selected) / eligible)
                counts["selected"] += len(selected)
                counts["eligible"] += eligible
                counts["no_specific"] += not attempts
                counts["real_hits"] += case["real"] and bool(rank)
                if rank:
                    counts["hits"] += 1
                    counts["rank_" + str(rank)] += 1
                    counts[case["family"]] += 1
                    gained.append(case["id"])
                    if case["direct"]:
                        direct.append(case["id"])
                if arm in ARMS:
                    retained = answer["retained"]
                    named = listed(case, full, retained["tests"])
                    location = listed(case, full, retained["without_command"])
                    counts["any_name"] += named or location
                    counts["top_names"] += listed(case, full, rows)
                    if not rank:
                        loss = (
                            "incorrect_scope"
                            if listed(case, full, rows)
                            else "ranking"
                            if named
                            else "commandless"
                            if location
                            else "absent"
                        )
                        counts[loss] += 1
                    if case["real"]:
                        times = load(out, "timing", key)[arm]
                        require(
                            len(times) == 3
                            and all(x["hit"] == bool(rank) for x in times),
                            "unstable timing",
                        )
                        latency.append(statistics.median(x["ratio"] for x in times))
                diagnostics[case["id"]] = {"rank": rank, "share": breadth[-1]}
        result[arm] = {
            "counts": counts,
            "hits": gained,
            "direct": direct,
            "diagnostics": diagnostics,
            "median_share": statistics.median(breadth),
            "median_ratio": statistics.median(latency) if latency else None,
            "median_passing_command_seconds": statistics.median(overhead),
            "median_real_passing_seconds": statistics.median(passing)
            if passing
            else None,
        }
    result["impact"] = {
        "first_three_names": sum(
            listed(
                c,
                load(out, "baseline", c["id"] + "-fault")["full"],
                load(out, "baseline", c["id"] + "-fault")["impact"]["likely_tests"][:3],
            )
            for c in cases
        )
    }
    return result


def metadata():
    commands = {
        "git": ["git", "--version"],
        "python": [os.environ["CODE_KB_PYTHON"], "--version"],
        "pytest": [os.environ["CODE_KB_PYTHON"], "-m", "pytest", "--version"],
        "go": ["go", "version"],
        "dotnet": ["dotnet", "--version"],
        "node": ["node", "--version"],
    }
    return {
        "tools": {key: call(ROOT, *cmd).strip() for key, cmd in commands.items()},
        "platform": platform.platform(),
        "input": digest(LOCK.read_bytes()),
        "evaluator": digest(Path(__file__).read_bytes()),
        "runner": digest((ROOT / "scripts/precision_runner.py").read_bytes()),
        "python": os.environ["CODE_KB_PYTHON"],
        "env": {
            k: os.environ.get(k)
            for k in (
                "PYTHONPATH",
                "GOTOOLCHAIN",
                "GOFLAGS",
                "DOTNET_ROOT",
                "PYTEST_ADDOPTS",
                "NODE_OPTIONS",
            )
        },
    }


def seal(out, stage):
    return digest(encode(files(out / stage)).encode())


def validate_stage(out, stage, context):
    marker = read(out / (stage + ".lock"))
    require(
        marker["environment"] == context and marker["sha256"] == seal(out, stage),
        "stage mismatch: " + stage,
    )
    for arm, sha in marker["builds"].items():
        require(sha == digest((OUT / "bin" / arm).read_bytes()), "build drift")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument(
        "stage", choices=("freeze", "baseline", *ARMS, "execute", "timing", "score")
    )
    p.add_argument("--out", type=Path, default=OUT / "study")
    p.add_argument("--jobs", type=int, default=3)
    p.add_argument("--reviews", type=Path)
    args = p.parse_args()
    stage = args.stage
    out = args.out.resolve()
    require(
        out.is_relative_to(OUT.resolve()),
        "scratch directory must stay under target/selection",
    )
    os.environ.update(
        JULIE_EXTRACT_BIN=str(ROOT / ".tools/julie-extract"),
        CODE_KB_NO_TELEMETRY="1",
        PYTHONDONTWRITEBYTECODE="1",
    )
    require(
        digest(Path(os.environ["JULIE_EXTRACT_BIN"]).read_bytes()) == PIN["julie"],
        "wrong extractor",
    )
    cases = inputs(OUT / "private", stage == "freeze")
    if stage == "freeze":
        return
    context = metadata()
    start = datetime.now(UTC).isoformat()
    for prior in ("baseline", *ARMS, "execute", "timing", "score"):
        if prior == stage:
            break
        validate_stage(out, prior, context)
    builds = {}
    for arm in BASES if stage == "baseline" else [stage] if stage in ARMS else []:
        binary = OUT / "bin" / arm
        sha = digest(binary.read_bytes())
        if arm in BASES:
            require(sha == PIN[arm], "incorrect baseline")
        builds[arm] = sha
    output = out / stage
    output.mkdir(parents=True, exist_ok=False)

    def record(pair):
        case, v = pair
        folder = OUT / "private" / case["id"]
        key = case["id"] + "-" + v
        if stage == "baseline":
            row = baseline(case, folder, v)
        elif stage in ARMS:
            row = capture(case, folder, v, stage)
            if stage == "s2":
                require(
                    pool(row["retained"]) == pool(load(out, "s1", key)["retained"]),
                    "ranker changed pool",
                )
        else:
            data = answers_for(out, key)
            if stage == "execute":
                row = runs(case, folder, v, data, data["full"])
            elif v != "fault":
                row = {
                    arm: passing_cost(case, folder, v, arm, data["full"], data[arm])
                    for arm in ARMS
                }
            else:
                row = {
                    arm: [
                        timed(case, folder, arm, data["full"], data[arm], i)
                        for i in range(3)
                    ]
                    for arm in ARMS
                }
        store(output / (key + ".json"), row)

    if stage == "score":
        store(output / "scores.json", score(cases, out, read(args.reviews)))
    else:
        jobs = [
            (c, v)
            for c in cases
            for v in VARIANTS
            if stage != "timing" or c["real"] and v != "base"
        ]
        with ThreadPoolExecutor(
            max_workers=1 if stage == "timing" else args.jobs
        ) as executor:
            for i, _ in enumerate(executor.map(record, jobs), 1):
                print(f"{stage} {i}/{len(jobs)}", flush=True)
        if stage == "baseline":
            for c in cases:
                for v in VARIANTS[1:]:
                    compare_inventory(
                        load(out, stage, c["id"] + "-base")["full"],
                        load(out, stage, c["id"] + "-" + v)["full"],
                    )
    inputs(OUT / "private", False)
    require(metadata() == context, "environment drift")
    for arm, sha in builds.items():
        require(
            digest((OUT / "bin" / arm).read_bytes()) == sha,
            "binary changed during replay",
        )
    store(
        out / (stage + ".lock"),
        {
            "environment": context,
            "start": start,
            "end": datetime.now(UTC).isoformat(),
            "builds": builds,
            "sha256": seal(out, stage),
        },
    )


if __name__ == "__main__":
    main()
