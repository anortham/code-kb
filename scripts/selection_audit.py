"""Audit the complete locked replay before reporting hits or timings."""

import argparse
from collections import Counter
import json
import math
from pathlib import Path
import statistics

from selection_holdout import LOCK


def audit(rows, cases):
    expected = {(name, edit) for name, case in cases.items() for edit in case["variants"]}
    indexed = {}
    for row in rows:
        name, edit = key = row["probe"], row["edit"]
        if key not in expected or key in indexed:
            raise ValueError(f"Unexpected or repeated record {key}")
        indexed[key] = row
        case = cases[name]
        relevant = set(case["affected"]) if edit in ("fault", "valid") else set()
        inventory = {test: "passed" for test in case["affected"] + case["controls"]}
        if edit == "fault":
            inventory.update(dict.fromkeys(relevant, "failed"))
        actual = [(test["id"], test["outcome"]) for test in row["suite"]]
        if sorted(inventory.items()) != sorted(actual):
            raise ValueError(f"Runner inventory changed for {key}")
        report = row["report"]
        if report["clean"] != (edit == "base") or report["offset"] or report["limit"] != 3:
            raise ValueError(f"Incorrect diff or page for {key}")
        commands = [test["command"] for test in report["tests"]]
        if Counter(commands) != Counter(row["membership"].keys()) or len(commands) > 3:
            raise ValueError(f"Missing command membership for {key}")
        if not relevant and report["broader_commands"]:
            raise ValueError(f"Unexpected broader command for {key}")
        for test in report["tests"]:
            members = row["membership"][test["command"]]
            if len(members) != 1 or members[0]["id"] not in relevant:
                raise ValueError(f"Wrong selected identity for {key}")
            member = members[0]
            if member["method"] != test["name"] or member["outcome"] != inventory[member["id"]]:
                raise ValueError(f"Wrong selected method or result for {key}")
            if not any(
                evidence["binding"] == "proven"
                and test["changes"][evidence["change_index"]]["path"] in row["files"]
                for evidence in test["evidence"]
            ):
                raise ValueError(f"No proof for {key}")
        if row["hit"] != bool(commands) or row["wrong"]:
            raise ValueError(f"Incorrect score for {key}")
        if edit == "fault" and len(row["warm_ms"]) != 5:
            raise ValueError(f"Missing MCP calls for {key}")
    if expected != set(indexed):
        raise ValueError(f"Missing records {expected - set(indexed)}")
    return indexed


def summarize(records):
    faults = [row for (_, edit), row in records.items() if edit == "fault"]
    warm = sorted(t for row in faults for t in row["warm_ms"])
    rss = [row["rss"] for row in faults if row["rss"]]
    return {
        "hits": [row["probe"] for row in faults if row["hit"]],
        "passing": [name for (name, edit), row in records.items() if edit == "valid" and row["hit"]],
        "warm_p95_ms": round(warm[math.ceil(len(warm) * 0.95) - 1]),
        "warm_median_ms": round(statistics.median(warm)),
        "median_fault_seconds": round(statistics.median(r["elapsed"] for r in faults), 3),
        "total_fault_seconds": round(sum(r["elapsed"] for r in faults), 3),
        "suite_seconds": round(sum(r["suite_seconds"] for r in faults), 3),
        "peak_final_mib": round(max(r[-1] for r in rss) / 2**20, 2) if rss else None,
        "median_growth_mib": round(statistics.median(r[-1] - r[0] for r in rss) / 2**20, 2) if rss else None,
    }


def paired_summary(replays, cases, *, published=False, same_release=False):
    arms = ("base", "3.15.0", "3.16.0") if published else ("base", "stock", "research")
    if same_release:
        arms = ("before", "after")
    expected = {(arm, name) for arm in arms for name in cases}
    timings = {arm: [] for arm in arms}
    memory = {arm: [] for arm in arms}
    for replay in replays:
        seen = set()
        for row in replay:
            arm = row["arm"]
            key = (arm, row["probe"])
            if key not in expected or key in seen:
                raise ValueError(f"Unexpected repeated or unknown pair {key}")
            seen.add(key)
            warm, rss = row["warm_ms"], row["rss"]
            if len(warm) != 5 or len(rss) not in (0, 2):
                raise ValueError(f"Incomplete live measurements for {key}")
            if any(not math.isfinite(value) or value <= 0 for value in warm + rss):
                raise ValueError(f"Invalid live measurement for {key}")
            timings[arm].extend(warm)
            if rss:
                memory[arm].append(rss)
        if seen != expected:
            raise ValueError(f"Missing live pairs {expected - seen}")
    result = {}
    for arm, calls in timings.items():
        readings = memory[arm]
        if not calls or (readings and len(readings) * 5 != len(calls)):
            raise ValueError(f"Inconsistent sample count for {arm}")
        result[arm] = {
            "calls": len(calls),
            "median_ms": round(statistics.median(calls)),
            "p95_ms": round(sorted(calls)[math.ceil(0.95 * len(calls)) - 1]),
            "peak_final_mib": round(max(r[-1] for r in readings) / 2**20, 2) if readings else None,
            "median_growth_mib": round(statistics.median(b - a for a, b in readings) / 2**20, 2)
            if readings else None,
        }
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--pairs", action="store_true", help="Combine complete live replays")
    group.add_argument("--published-pairs", action="store_true", help="Compare released extractors")
    group.add_argument("--same-release", action="store_true", help="Audit two builds with one Julie release")
    parser.add_argument("reports", nargs="+", type=Path)
    args = parser.parse_args()
    cases = json.loads(LOCK.read_text())
    if args.pairs or args.published_pairs or args.same_release:
        replays = [map(json.loads, path.read_text().splitlines()) for path in args.reports]
        result = paired_summary(replays, cases, published=args.published_pairs,
                                same_release=args.same_release)
        print(json.dumps(result, indent=2))
        raise SystemExit(0)
    baseline = None
    for report in args.reports:
        result = summarize(audit(map(json.loads, report.read_text().splitlines()), cases))
        if baseline is None:
            baseline = set(result["hits"])
        elif not baseline < set(result["hits"]):
            raise ValueError("No net gain or an earlier fault hit was lost")
        print(report.name, json.dumps(result))
