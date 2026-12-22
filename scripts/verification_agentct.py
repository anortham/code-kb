"""Compare static test suggestions with prior AgentCt coverage on trusted .NET fixtures."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import platform
import re
import shlex
import shutil
import subprocess
import sys
import threading
import time
import urllib.parse
import xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor, as_completed
from datetime import UTC, datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "evals/change-verification/precision/dotnet"
WORK = ROOT / "target/precision/agentct"
CODE_KB = ROOT / "target/verification/final/code-kb"
FROZEN_CODE_KB = ROOT / "target/precision/frozen/code-kb"
FROZEN_CODE_KB_SHA256 = (
    "b284d73daa0d797220b675ab4db5eff8fc1e69303dc496b3dd1b8ebb58701fad"
)
FROZEN_CODE_KB_REVISION = "2dd224ad6944e94cf00bd0fde8cab987483c14dc"
SOURCE_ROOT = (
    ROOT.parent.parent.parent if ROOT.parent.name == ".worktrees" else ROOT.parent
)
AGENTCT_REPO = SOURCE_ROOT / "agent-ct"
AGENTCT_REVISION = "9f70c39"
AGENTCT_DLL = AGENTCT_REPO / "src/AgentCt/bin/Release/net10.0/AgentCt.dll"
SOURCE_EXCLUDES = {
    ".git",
    ".code-kb",
    ".agentct",
    "bin",
    "obj",
    "TestResults",
    "__pycache__",
}
TRX_NAMESPACE = "http://microsoft.com/schemas/VisualStudio/TeamTest/2010"


def digest_bytes(value: bytes) -> str:
    return hashlib.sha256(value).hexdigest()


def digest_file(path: Path) -> str:
    hasher = hashlib.sha256()
    with path.open("rb") as source:
        for block in iter(lambda: source.read(1024 * 1024), b""):
            hasher.update(block)
    return hasher.hexdigest()


def canonical_json(value: object) -> bytes:
    return json.dumps(
        value, ensure_ascii=False, sort_keys=True, separators=(",", ":")
    ).encode()


def tree_files(root: Path) -> dict[str, str]:
    files = {}
    for path in sorted(root.rglob("*")):
        relative = path.relative_to(root)
        if any(part in SOURCE_EXCLUDES for part in relative.parts):
            continue
        if path.is_symlink():
            raise ValueError(f"symbolic link in fixture: {relative.as_posix()}")
        if path.is_file():
            files[relative.as_posix()] = digest_file(path)
    return files


def tree_digest(root: Path) -> str:
    return digest_bytes(canonical_json(tree_files(root)))


def require_source(root: Path, expected: str) -> None:
    if tree_digest(root) != expected:
        raise ValueError(f"fixture source changed in {root}")


def matches_run(observed: dict, expected: dict, exit_code: int) -> bool:
    return (
        bool(observed)
        and observed == expected
        and exit_code == int("Failed" in expected.values())
    )


def parse_case_id(value: str) -> dict[str, str]:
    parts = value.split("|")
    if len(parts) != 5:
        raise ValueError("invalid AgentCt case id")
    project, framework, class_name, method, display_name = (
        urllib.parse.unquote(part) for part in parts
    )
    if not all((project, framework, class_name, method, display_name)):
        raise ValueError("empty AgentCt case id field")
    return {
        "project": project.replace("\\", "/"),
        "framework": framework,
        "class_name": class_name,
        "method": method,
        "method_fqn": f"{class_name}.{method}",
        "display_name": display_name,
    }


def build_inventory(rows: list[dict], allowed_projects: set[str]) -> dict[str, dict]:
    inventory = {}
    identities = set()
    for row in rows:
        case_id = row.get("id")
        outcome = row.get("outcome")
        if not isinstance(case_id, str) or outcome not in {
            "Passed",
            "Failed",
            "Skipped",
        }:
            raise ValueError("invalid AgentCt case inventory row")
        if case_id in inventory:
            raise ValueError("duplicate AgentCt case id")
        parsed = parse_case_id(case_id)
        if parsed["project"] not in allowed_projects:
            raise ValueError(f"unlisted AgentCt project: {parsed['project']}")
        identity = parsed["project"], parsed["display_name"]
        if identity in identities:
            raise ValueError("ambiguous AgentCt case identity")
        identities.add(identity)
        inventory[case_id] = {"id": case_id, "outcome": outcome, **parsed}
    if not inventory:
        raise ValueError("empty AgentCt case inventory")
    return inventory


def _filter_value(case: dict, field: str) -> str:
    fields = {
        "FullyQualifiedName": case["method_fqn"],
        "DisplayName": case["display_name"],
        "Name": case["method"],
        "ClassName": case["class_name"],
    }
    if field not in fields:
        raise ValueError(f"unsupported VSTest filter field: {field}")
    return fields[field]


def _filter_term(term: str, case: dict) -> bool:
    match = re.fullmatch(r"([A-Za-z][A-Za-z0-9.]*)\s*(!=|!~|=|~)\s*(.*)", term.strip())
    if not match:
        raise ValueError("unsupported VSTest filter expression")
    field, operator, encoded = match.groups()
    expected = urllib.parse.unquote(encoded)
    actual = _filter_value(case, field)
    if operator == "=":
        return actual == expected
    if operator == "!=":
        return actual != expected
    if operator == "~":
        return expected in actual
    return expected not in actual


def _filter_matches(expression: str, case: dict) -> bool:
    return any(
        all(_filter_term(term, case) for term in conjunction.split("&"))
        for conjunction in expression.split("|")
    )


def _project_from_command(value: str, allowed_projects: set[str]) -> str | None:
    normalized = value.replace("\\", "/")
    for project in allowed_projects:
        if normalized == project or normalized.endswith("/" + project):
            return project
    return None


def resolve_command(
    command: str | list[str], inventory: dict[str, dict], allowed_projects: set[str]
) -> dict:
    try:
        args = (
            list(command)
            if isinstance(command, list)
            else shlex.split(command, posix=True)
        )
    except (TypeError, ValueError) as error:
        return {"state": "rejected", "reason": str(error), "case_ids": []}
    if args and args[0] == "cd":
        if len(args) < 5 or args[2] != "&&" or args[3:5] != ["dotnet", "test"]:
            return {
                "state": "rejected",
                "reason": "only a single known-project cd prefix is allowed",
                "case_ids": [],
            }
        directory = args[1].replace("\\", "/")
        if directory.startswith("/") or any(
            part in {"", ".", ".."} for part in directory.split("/")
        ):
            return {
                "state": "unlisted",
                "reason": "project directory is not a safe relative path",
                "case_ids": [],
            }
        projects = [
            project
            for project in allowed_projects
            if project.rsplit("/", 1)[0] == directory
        ]
        if len(projects) != 1:
            return {
                "state": "unlisted",
                "reason": "cd directory does not select one listed test project",
                "case_ids": [],
            }
        args = ["dotnet", "test", projects[0], *args[5:]]
    if len(args) < 2 or args[0] != "dotnet" or args[1] != "test":
        return {
            "state": "rejected",
            "reason": "not an allowlisted dotnet test command",
            "case_ids": [],
        }
    project_tokens = [
        token for token in args[2:] if token.replace("\\", "/").endswith(".csproj")
    ]
    if len(project_tokens) > 1:
        return {"state": "rejected", "reason": "multiple project paths", "case_ids": []}
    project = (
        _project_from_command(project_tokens[0], allowed_projects)
        if project_tokens
        else None
    )
    filters = []
    runner_flags = []
    index = 2
    while index < len(args):
        token = args[index]
        if token in project_tokens:
            index += 1
            continue
        if token == "--filter":
            if index + 1 >= len(args):
                return {
                    "state": "rejected",
                    "reason": "missing --filter value",
                    "case_ids": [],
                }
            filters.append(args[index + 1])
            index += 2
            continue
        if token.startswith("--filter="):
            filters.append(token[len("--filter=") :])
            index += 1
            continue
        if token in {"--no-build", "--no-restore"}:
            runner_flags.append(token)
            index += 1
            continue
        if token.startswith("-"):
            return {
                "state": "rejected",
                "reason": f"unsupported runner option: {token}",
                "case_ids": [],
            }
        if token.endswith((".sln", ".slnx")):
            index += 1
            continue
        return {
            "state": "rejected",
            "reason": "unexpected dotnet test argument",
            "case_ids": [],
        }
    if len(filters) > 1:
        return {"state": "rejected", "reason": "multiple filters", "case_ids": []}
    if project_tokens and project is None:
        return {
            "state": "unlisted",
            "reason": "project is outside the fixture inventory",
            "case_ids": [],
        }
    rows = [
        case
        for case in inventory.values()
        if project is None or case["project"] == project
    ]
    expression = filters[0] if filters else None
    if expression:
        try:
            rows = [case for case in rows if _filter_matches(expression, case)]
        except ValueError as error:
            return {"state": "rejected", "reason": str(error), "case_ids": []}
    if not rows:
        return {
            "state": "rejected",
            "reason": "command matches no discovered cases",
            "case_ids": [],
        }
    ids = sorted(case["id"] for case in rows)
    if expression is None:
        return {
            "state": "broad",
            "reason": "project or solution run has no exact test filter",
            "project": project,
            "case_ids": ids,
            "runner_flags": runner_flags,
        }
    if len(rows) == 1:
        state = "exact"
    elif (
        len({(case["project"], case["method_fqn"]) for case in rows}) == 1
        and all(field in expression for field in ("FullyQualifiedName",))
        and "DisplayName" not in expression
    ):
        state = "method"
    else:
        state = "ambiguous"
    return {
        "state": state,
        "reason": None
        if state != "ambiguous"
        else "filter matches multiple test identities",
        "project": project,
        "filter": expression,
        "case_ids": ids,
        "runner_flags": runner_flags,
    }


def assess_coverage(
    coverage: dict,
    expected_snapshot: str,
    inventory: dict[str, dict],
    expected_path: str,
    expected_line: int,
    evidence_kind: str = "method",
) -> dict:
    if coverage.get("historical") or coverage.get("snapshot") != expected_snapshot:
        return {
            "state": "stale",
            "reason": "coverage is historical or from a different snapshot",
            "hits": [],
        }
    if coverage.get("path") != expected_path or coverage.get("line") != expected_line:
        return {
            "state": "mismatched",
            "reason": "coverage query does not match the bound target",
            "hits": [],
        }
    if coverage.get("complete") is not True:
        return {"state": "partial", "reason": "coverage map is incomplete", "hits": []}
    if coverage.get("problems"):
        return {
            "state": "unknown",
            "reason": "coverage map reports mapping problems",
            "hits": [],
        }
    if coverage.get("status") not in {"covered", "uncovered"}:
        return {
            "state": "unknown",
            "reason": "coverage status is not complete evidence",
            "hits": [],
        }
    method = coverage.get("method")
    mappings = coverage.get("mappings")
    if (
        not isinstance(method, str)
        or not method
        or not isinstance(mappings, list)
        or not mappings
    ):
        return {
            "state": "unknown",
            "reason": "coverage has no unique mapped method",
            "hits": [],
        }
    if any(
        not isinstance(mapping, dict)
        or mapping.get("path") != expected_path
        or mapping.get("method") != method
        or not isinstance(mapping.get("target"), str)
        for mapping in mappings
    ):
        return {
            "state": "mismatched",
            "reason": "coverage method mapping does not match the bound target",
            "hits": [],
        }
    if len({mapping["method"] for mapping in mappings}) != 1:
        return {
            "state": "ambiguous",
            "reason": "coverage line maps to multiple methods",
            "hits": [],
        }
    raw_cases = coverage.get("cases")
    if not isinstance(raw_cases, list):
        return {
            "state": "unknown",
            "reason": "coverage case list is absent",
            "hits": [],
        }
    seen = set()
    hits = []
    for item in raw_cases:
        case_id = item.get("id") if isinstance(item, dict) else None
        if not isinstance(case_id, str) or case_id in seen:
            return {
                "state": "ambiguous",
                "reason": "coverage case mapping is repeated or malformed",
                "hits": [],
            }
        seen.add(case_id)
        if case_id not in inventory:
            return {
                "state": "unlisted",
                "reason": "coverage case is absent from the bound inventory",
                "hits": [],
            }
        if item.get("partial"):
            return {
                "state": "partial",
                "reason": "coverage hit has a partial recording",
                "hits": [],
            }
        case = inventory[case_id]
        mapping = (item.get("path"), item.get("method"), item.get("target"))
        if mapping not in {
            (row["path"], row["method"], row["target"]) for row in mappings
        }:
            return {
                "state": "mismatched",
                "reason": "coverage case does not match its method or project mapping",
                "hits": [],
            }
        if item.get("target") != f"{case['project']}|{case['framework']}":
            return {
                "state": "mismatched",
                "reason": "coverage case project does not match the bound inventory",
                "hits": [],
            }
        hits.append(
            {"case_id": case_id, "project": case["project"], "evidence": evidence_kind}
        )
    return {"state": "compatible", "reason": None, "hits": hits}


def _deduplicate(candidates: list[dict]) -> list[dict]:
    seen = set()
    output = []
    for item in candidates:
        case_id = item.get("case_id")
        if not isinstance(case_id, str) or case_id in seen:
            continue
        seen.add(case_id)
        output.append(item)
    return output


def rank_static(candidates: list[dict], limit: int = 3) -> list[dict]:
    return _deduplicate(candidates)[:limit]


def rank_coverage(candidates: list[dict], limit: int = 3) -> list[dict]:
    priority = {"method": 0, "component": 1}
    return sorted(
        _deduplicate(candidates),
        key=lambda item: (
            priority.get(item.get("evidence"), 2),
            item.get("project", ""),
            item["case_id"],
        ),
    )[:limit]


def rank_replay(
    candidates: list[dict], compatible_hits: set[str], limit: int = 3
) -> list[dict]:
    ranked = _deduplicate(candidates)
    positions_by_tier: dict[int, list[int]] = {}
    for position, item in enumerate(ranked):
        tier = item.get("tier")
        if item.get("evidence_tier_known") is True and isinstance(tier, int):
            positions_by_tier.setdefault(tier, []).append(position)
    for positions in positions_by_tier.values():
        reordered = sorted(
            (ranked[position] for position in positions),
            key=lambda item: (
                0 if item["case_id"] in compatible_hits else 1,
                item.get("order", 10**9),
                item.get("project", ""),
                item["case_id"],
            ),
        )
        for position, item in zip(positions, reordered, strict=True):
            ranked[position] = item
    return ranked[:limit]


def read_trx(
    path: Path, project: str, inventory: dict[str, dict]
) -> tuple[dict[str, str], list[str]]:
    root = ET.parse(path).getroot()
    result_tag = f"{{{TRX_NAMESPACE}}}UnitTestResult"
    by_identity = {
        (case["project"], case["display_name"]): case_id
        for case_id, case in inventory.items()
    }
    results = {}
    unknown = []
    for item in root.iter(result_tag):
        display_name = item.attrib.get("testName")
        matches = [
            case_id
            for (case_project, case_name), case_id in by_identity.items()
            if case_project == project and case_name == display_name
        ]
        if len(matches) != 1:
            unknown.append(display_name or "<missing testName>")
            continue
        case_id = matches[0]
        if case_id in results:
            raise ValueError("duplicate test result in TRX")
        outcome = item.attrib.get("outcome", "").lower()
        if outcome not in {"passed", "failed", "notexecuted", "skipped"}:
            raise ValueError("unknown TRX test outcome")
        results[case_id] = (
            "Passed"
            if outcome == "passed"
            else "Failed"
            if outcome == "failed"
            else "Skipped"
        )
    return results, unknown


def report_commands(report: dict) -> tuple[list[str], list]:
    commands = []
    uncommanded = report.get("tests_without_command", [])
    for value in (
        report.get("tests", []) if isinstance(report.get("tests", []), list) else []
    ):
        command = value.get("command") if isinstance(value, dict) else value
        if isinstance(command, list):
            command = shlex.join(command)
        if isinstance(command, str) and command not in commands:
            commands.append(command)
    return commands, uncommanded if isinstance(uncommanded, list) else []


def evidence_tiers(report: dict) -> dict[str, int]:
    tiers = {}
    for finding in (
        report.get("findings", [])
        if isinstance(report.get("findings", []), list)
        else []
    ):
        for test in (
            finding.get("tests", [])
            if isinstance(finding, dict) and isinstance(finding.get("tests", []), list)
            else []
        ):
            if not isinstance(test, dict) or not isinstance(test.get("command"), str):
                continue
            reason = (test.get("reason") or "").lower()
            if test.get("name_only") or "name only" in reason:
                tier = 3
            elif "declaring type" in reason or "registration callable" in reason:
                tier = 2
            elif "through a caller" in reason:
                tier = 1
            elif "direct call or use" in reason or " directly" in reason:
                tier = 0
            else:
                continue
            command = test["command"]
            tiers[command] = min(tiers.get(command, tier), tier)
    return tiers


def command_candidates(
    commands: list[str],
    inventory: dict[str, dict],
    projects: set[str],
    tiers: dict[str, int] | None = None,
) -> tuple[list[dict], list[dict]]:
    candidates = []
    records = []
    tiers = tiers or {}
    for order, command in enumerate(commands):
        resolved = resolve_command(command, inventory, projects)
        tier = tiers.get(command, 1000 + order)
        record = {
            "tier": tier,
            "order": order,
            "evidence_tier_known": command in tiers,
            "command": command,
            **resolved,
        }
        records.append(record)
        if resolved["state"] not in {"exact", "method"}:
            continue
        for case_id in resolved["case_ids"]:
            case = inventory[case_id]
            candidates.append(
                {
                    "case_id": case_id,
                    "project": case["project"],
                    "tier": tier,
                    "evidence_tier_known": command in tiers,
                    "order": order,
                    "command": command,
                }
            )
    return candidates, records


def summarize_selection(
    candidates: list[dict],
    inventory: dict[str, dict],
    outcomes: dict[str, str],
    witness_id: str,
) -> dict:
    ids = [item["case_id"] for item in candidates]
    selected = set(ids)
    failed = sorted(
        case_id for case_id in selected if outcomes.get(case_id) == "Failed"
    )
    return {
        "selected_case_ids": ids,
        "selected_case_count": len(selected),
        "eligible_case_count": len(inventory),
        "failed_selected_case_ids": failed,
        "witness_hit": witness_id in selected and outcomes.get(witness_id) == "Failed",
    }


def run_process(
    argv: list[str], cwd: Path, env: dict[str, str], timeout: int = 600
) -> dict:
    start = time.perf_counter()
    try:
        result = subprocess.run(
            [str(part) for part in argv],
            cwd=cwd,
            env=env,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=timeout,
            check=False,
        )
        return {
            "argv": [str(part) for part in argv],
            "cwd": str(cwd),
            "returncode": result.returncode,
            "elapsed_seconds": round(time.perf_counter() - start, 6),
            "stdout": result.stdout,
            "stderr": result.stderr,
        }
    except (OSError, subprocess.TimeoutExpired) as error:
        return {
            "argv": [str(part) for part in argv],
            "cwd": str(cwd),
            "returncode": None,
            "elapsed_seconds": round(time.perf_counter() - start, 6),
            "stdout": "",
            "stderr": str(error),
            "error": str(error),
        }


def call_agentct(
    dll: Path, action: str, root: Path, home: Path, *args: str, timeout: int = 180
) -> dict:
    env = {
        **os.environ,
        "AGENTCT_HOME": str(home),
        "AGENTCT_MAX_WORKERS": "1",
        "AGENTCT_CPU_BUDGET": "1",
        "AGENTCT_MEMORY_MB": "1024",
        "DOTNET_PROCESSOR_COUNT": "2",
    }
    command = ["dotnet", str(dll), action]
    if action == "covering":
        command.extend(args)
    else:
        command.extend([str(root), *args])
    invocation = run_process(command, ROOT, env, timeout)
    try:
        invocation["response"] = json.loads(invocation["stdout"])
    except json.JSONDecodeError as error:
        invocation["json_error"] = str(error)
    return invocation


def run_fixture_generator(destination: Path, scenario: str | None = None) -> dict:
    destination.parent.mkdir(parents=True, exist_ok=True)
    argv = [
        sys.executable,
        "-B",
        str(FIXTURE / "prepare.py"),
        "--destination",
        str(destination),
    ]
    if scenario is not None:
        argv.extend(["--scenario", scenario])
    result = run_process(argv, ROOT, os.environ.copy(), 30)
    if result.get("returncode") != 0:
        raise ValueError(
            f"fixture generation failed for {scenario or 'base'}: {result['stderr'][:300]}"
        )
    return result


def git(root: Path, *args: str) -> str:
    result = subprocess.run(
        ["git", "-C", str(root), *args],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        check=False,
    )
    if result.returncode:
        raise ValueError(f"git {' '.join(args)} failed: {result.stderr[:300]}")
    return result.stdout.strip()


def commit_fixture(root: Path) -> str:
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
    return git(root, "rev-parse", "HEAD")


def fixture_projects(manifest: dict) -> dict[str, str]:
    labels = {
        "DevelopmentFixture.Tests": "main",
        "TransitiveConsumer.Tests": "transitive",
        "DevelopmentFixture.Decoys.Tests": "decoys",
    }
    projects = {}
    for path in manifest["test_projects"]:
        label = labels.get(Path(path).parent.name)
        if label is None or label in projects:
            raise ValueError(f"unknown or duplicate fixture test project: {path}")
        projects[label] = path
    if set(projects) != set(labels.values()):
        raise ValueError("fixture does not have all three independent test projects")
    return projects


def dotnet_environment() -> dict[str, str]:
    return {
        **os.environ,
        "DOTNET_CLI_TELEMETRY_OPTOUT": "1",
        "DOTNET_SKIP_FIRST_TIME_EXPERIENCE": "1",
        "DOTNET_PROCESSOR_COUNT": "2",
    }


def run_uninstrumented_suite(
    root: Path, scenario: str, project_map: dict[str, str]
) -> dict:
    build = run_process(
        ["dotnet", "build", "DevelopmentFixture.slnx", "--verbosity", "quiet"],
        root,
        dotnet_environment(),
        300,
    )
    if build.get("returncode") != 0:
        raise ValueError(
            f"fixture build failed for {scenario}: {build['stderr'][-1000:]}"
        )
    runs = []
    for label, project in project_map.items():
        trx_name = f"{label}.trx"
        results_dir = Path("TestResults") / scenario / label
        args = [
            "dotnet",
            "test",
            project,
            "--no-build",
            "--no-restore",
            "--logger",
            f"trx;LogFileName={trx_name}",
            "--results-directory",
            results_dir.as_posix(),
        ]
        result = run_process(args, root, dotnet_environment(), 180)
        result["label"] = label
        result["project"] = project
        result["trx"] = str(root / results_dir / trx_name)
        if result.get("returncode") is None or not Path(result["trx"]).is_file():
            raise ValueError(f"missing independent TRX for {scenario}/{label}")
        runs.append(result)
    return {"scenario": scenario, "build": build, "tests": runs}


def read_suite_results(
    suite: dict, inventory: dict[str, dict]
) -> tuple[dict[str, str], list[str]]:
    results = {}
    unknown = []
    for run in suite["tests"]:
        project = run["project"].replace("\\", "/")
        mapped, unmapped = read_trx(Path(run["trx"]), project, inventory)
        if not matches_run(mapped, mapped, run["returncode"]):
            raise ValueError(f"runner exit disagrees with TRX for {project}")
        overlap = results.keys() & mapped.keys()
        if overlap:
            raise ValueError("case appeared in multiple independent project TRX files")
        results.update(mapped)
        unknown.extend(unmapped)
    return results, unknown


def assert_truth(
    scenario: str,
    inventory: dict[str, dict],
    outcomes: dict[str, str],
    witness: str | None,
) -> dict:
    if set(outcomes) != set(inventory):
        raise ValueError(f"independent inventory does not match AgentCt for {scenario}")
    failed = sorted(
        case_id for case_id, outcome in outcomes.items() if outcome == "Failed"
    )
    if witness is None:
        if failed:
            raise ValueError(f"clean independent inventory failed in {scenario}")
    elif len(failed) != 1 or failed[0] != witness:
        raise ValueError(
            f"unexpected independent witness failure in {scenario}: {failed}"
        )
    return {
        "eligible": len(inventory),
        "failed_case_ids": failed,
        "passed": len(inventory) - len(failed),
    }


def create_agentct_workspace(
    out: Path, scenario: dict
) -> tuple[Path, Path, str, str, str, str]:
    worktree = out / "worktrees" / scenario["id"]
    base_variant = out / "generated" / f"{scenario['id']}-changed"
    run_fixture_generator(worktree)
    base_files = tree_files(worktree)
    head = commit_fixture(worktree)
    run_fixture_generator(base_variant, scenario["id"])
    variant_files = tree_files(base_variant)
    if set(base_files) != set(variant_files):
        raise ValueError(f"fixture inventory changed for {scenario['id']}")
    changed_files = [
        path for path in base_files if base_files[path] != variant_files[path]
    ]
    if changed_files != [scenario["source"]]:
        raise ValueError(
            f"unexpected edited files for {scenario['id']}: {changed_files}"
        )
    before_hash = base_files[scenario["source"]]
    after_hash = variant_files[scenario["source"]]
    if before_hash == after_hash:
        raise ValueError(f"empty mutation for {scenario['id']}")
    base_digest = tree_digest(worktree)
    return worktree, base_variant, head, before_hash, after_hash, base_digest


def apply_scenario_edit(worktree: Path, variant: Path, scenario: dict) -> dict:
    source = worktree / scenario["source"]
    source.write_bytes((variant / scenario["source"]).read_bytes())
    status = git(worktree, "status", "--short", "--untracked-files=all")
    if status.splitlines() != [f"M {scenario['source']}"]:
        raise ValueError(
            f"dirty worktree has unexpected files for {scenario['id']}: {status}"
        )
    return {
        "after_hash": digest_file(source),
        "changed_digest": tree_digest(worktree),
        "git_status": status,
    }


def code_kb_check(binary: Path, root: Path) -> dict:
    env = {
        **os.environ,
        "CODE_KB_NO_TELEMETRY": "1",
        "JULIE_EXTRACT_BIN": str(ROOT / ".tools/julie-extract"),
    }
    result = run_process(
        [str(binary), "--root", str(root), "check", "--base", "HEAD", "--json"],
        root,
        env,
        120,
    )
    if result.get("returncode") not in {0, 3}:
        raise ValueError(f"final code-kb check failed: {result['stderr'][-1000:]}")
    try:
        result["report"] = json.loads(result["stdout"])
    except json.JSONDecodeError as error:
        raise ValueError("final code-kb check did not return JSON") from error
    return result


def create_static_workspace(
    out: Path, scenario: str, version: str, source_root: Path
) -> Path:
    destination = out / "static-worktrees" / version / scenario
    destination.parent.mkdir(parents=True, exist_ok=True)
    shutil.copytree(
        source_root,
        destination,
        ignore=shutil.ignore_patterns(
            ".code-kb", ".agentct", "bin", "obj", "TestResults", "__pycache__"
        ),
    )
    if tree_digest(destination) != tree_digest(source_root):
        raise ValueError(
            f"static worktree copy changed fixture content for {version}/{scenario}"
        )
    status = git(destination, "status", "--short", "--untracked-files=all")
    expected = git(source_root, "status", "--short", "--untracked-files=all")
    if status != expected:
        raise ValueError(
            f"static worktree copy changed Git state for {version}/{scenario}"
        )
    return destination


def run_selected_command(command: str, resolved: dict, root: Path, label: str) -> dict:
    if resolved["state"] not in {"exact", "method"}:
        return {
            "state": resolved["state"],
            "reason": resolved.get("reason"),
            "expected_case_ids": resolved.get("case_ids", []),
        }
    args = [
        "dotnet",
        "test",
        resolved["project"],
        *resolved.get("runner_flags", []),
        "--filter",
        resolved["filter"],
    ]
    args.extend(
        [
            "--logger",
            f"trx;LogFileName={label}.trx",
            "--results-directory",
            (Path("TestResults") / "recommendations" / label).as_posix(),
        ]
    )
    result = run_process(args, root, dotnet_environment(), 180)
    trx = root / "TestResults" / "recommendations" / label / f"{label}.trx"
    return {
        "state": "executed",
        "source_command": command,
        "resolved": resolved,
        "run": result,
        "trx": str(trx),
    }


def make_binding(
    root: Path,
    head: str,
    base_digest: str,
    snapshot: str,
    target: dict,
    environment: dict,
    inventory: dict[str, dict],
) -> dict:
    payload = {
        "worktree": str(root.resolve()),
        "base_head": head,
        "base_content_sha256": base_digest,
        "snapshot": snapshot,
        "target": {
            "path": target["source"],
            "line": target["line"],
            "scenario": target["id"],
            "witness": target["test"],
        },
        "runner": {"name": "xunit-v2-vstest", "target_framework": "net10.0"},
        "settings": {
            "agentct": {
                "policy": "strict",
                "configuration": "Release",
                "include": None,
                "exclude": None,
            },
            "independent_truth": {
                "configuration": "Debug",
                "framework": "net10.0",
                "include": None,
                "exclude": None,
            },
        },
        "tool_versions": {
            "dotnet_sdk": environment["dotnet_sdk"],
            "python": environment["python"],
            "agentct_revision": environment["agentct_revision"],
            "agentct_binary_sha256": environment["agentct_dll_sha256"],
            "code_kb_sha256": environment["code_kb_sha256"],
            "frozen_code_kb_sha256": environment["frozen_code_kb_sha256"],
            "frozen_code_kb_revision": environment["frozen_code_kb_revision"],
            "julie_sha256": environment["julie_sha256"],
        },
        "inventory_sha256": digest_bytes(canonical_json(sorted(inventory))),
    }
    return {**payload, "binding_sha256": digest_bytes(canonical_json(payload))}


def run_scenario(
    out: Path,
    scenario: dict,
    allowed_projects: set[str],
    agentct_dll: Path,
    codekb: Path,
    frozen_codekb: Path,
    environment: dict,
    truth_base: dict,
    truth_variant: dict,
    max_commands: int,
    static_counter: dict[str, int],
    static_lock: threading.Lock,
) -> dict:
    root, variant_root, head, before_hash, after_hash, base_digest = (
        create_agentct_workspace(out, scenario)
    )
    home = out / "homes" / scenario["id"]
    home.mkdir(parents=True, exist_ok=False)
    calls = {}
    error = None
    try:
        calls["start"] = call_agentct(agentct_dll, "start", root, home)
        base_verify_started = time.perf_counter()
        calls["base_verify"] = call_agentct(
            agentct_dll,
            "verify",
            root,
            home,
            "--policy",
            "strict",
            "--cases",
            timeout=300,
        )
        calls["base_verify"]["elapsed_seconds_wall"] = round(
            time.perf_counter() - base_verify_started, 6
        )
        base_response = calls["base_verify"].get("response", {})
        if (
            base_response.get("stage") != "confirmed"
            or base_response.get("verdict") != "passed"
        ):
            raise ValueError(
                f"AgentCt clean baseline did not confirm for {scenario['id']}"
            )
        inventory = build_inventory(base_response.get("cases", []), allowed_projects)
        if base_response.get("counts", {}).get("eligible") != len(inventory):
            raise ValueError(
                f"AgentCt baseline count differs from discovered inventory for {scenario['id']}"
            )
        require_source(root, base_digest)
        require_source(Path(truth_base["tests"][0]["cwd"]), base_digest)
        base_results, base_unknown = read_suite_results(truth_base, inventory)
        if base_unknown:
            raise ValueError(
                f"baseline TRX has unmapped cases for {scenario['id']}: {base_unknown}"
            )
        assert_truth("base", inventory, base_results, None)
        covering_start = time.perf_counter()
        calls["covering"] = call_agentct(
            agentct_dll,
            "covering",
            root,
            home,
            scenario["source"],
            "--line",
            str(scenario["line"]),
            "--root",
            str(root),
            timeout=60,
        )
        calls["covering"]["elapsed_seconds_wall"] = round(
            time.perf_counter() - covering_start, 6
        )
        cover_response = calls["covering"].get("response", {})
        cover = cover_response.get("coverage") or {}
        evidence_kind = scenario.get("coverage_kind", "method")
        assessed = assess_coverage(
            cover,
            base_response.get("snapshot", ""),
            inventory,
            scenario["source"],
            scenario["line"],
            evidence_kind,
        )
        binding = make_binding(
            root,
            head,
            base_digest,
            base_response.get("snapshot", ""),
            scenario,
            environment,
            inventory,
        )
        base_snapshot = base_response["snapshot"]
        changed_source = root / scenario["source"]
        if digest_file(changed_source) != before_hash:
            raise ValueError(
                f"base source changed after baseline capture for {scenario['id']}"
            )
        changed = apply_scenario_edit(root, variant_root, scenario)
        if changed["after_hash"] != after_hash:
            raise ValueError(
                f"edited source differs from the prepared variant for {scenario['id']}"
            )
        edited_at = datetime.now(UTC).isoformat()
        wait_started = time.perf_counter()
        calls["wait"] = call_agentct(
            agentct_dll,
            "wait",
            root,
            home,
            "--after",
            base_snapshot,
            "--timeout",
            "120",
            "--cases",
            timeout=150,
        )
        calls["wait"]["elapsed_seconds_wall"] = round(
            time.perf_counter() - wait_started, 6
        )
        wait_response = calls["wait"].get("response", {})
        if wait_response.get("stage") not in {"confirmed", "superseded"}:
            raise ValueError(
                f"AgentCt did not confirm the edit in {scenario['id']}: {wait_response.get('stage')}"
            )
        changed_token = wait_response.get("snapshot")
        calls["changed_coverage"] = call_agentct(
            agentct_dll, "coverage", root, home, "--changed", timeout=60
        )
        verify_started = time.perf_counter()
        calls["changed_verify"] = call_agentct(
            agentct_dll,
            "verify",
            root,
            home,
            "--snapshot",
            changed_token or "",
            "--policy",
            "strict",
            "--cases",
            timeout=300,
        )
        calls["changed_verify"]["elapsed_seconds_wall"] = round(
            time.perf_counter() - verify_started, 6
        )
    except (
        OSError,
        ValueError,
        KeyError,
        TypeError,
        RuntimeError,
        ET.ParseError,
    ) as exception:
        error = f"{type(exception).__name__}: {exception}"
    finally:
        calls["stop"] = call_agentct(agentct_dll, "stop", root, home, timeout=30)
    if error:
        raise ValueError(f"P2 AgentCt replay failed for {scenario['id']}: {error}")
    if calls["stop"].get("response", {}).get("exitCode") != 0:
        raise ValueError(f"AgentCt did not stop cleanly for {scenario['id']}")
    current_response = calls["changed_verify"].get("response", {})
    if current_response.get("stage") != "confirmed" or not isinstance(
        current_response.get("cases"), list
    ):
        raise ValueError(
            f"AgentCt strict verification did not confirm the changed inventory for {scenario['id']}"
        )
    if calls["wait"].get("response", {}).get("stage") == "superseded":
        assessed = {
            "state": "superseded",
            "reason": "the edit snapshot was superseded before selection",
            "hits": [],
        }
    current_inventory = build_inventory(
        current_response.get("cases", []), allowed_projects
    )
    actual, unknown = read_suite_results(truth_variant, current_inventory)
    if unknown:
        raise ValueError(
            f"independent changed TRX has unmapped cases for {scenario['id']}: {unknown}"
        )
    witness_matches = [
        case_id
        for case_id, case in current_inventory.items()
        if case["method_fqn"] == scenario["test"]
    ]
    if len(witness_matches) != 1:
        raise ValueError(
            f"scenario witness does not identify one case: {scenario['id']}"
        )
    witness_id = witness_matches[0]
    truth = assert_truth(scenario["id"], current_inventory, actual, witness_id)
    old_identity = {
        (case["project"], case["display_name"]): case_id
        for case_id, case in inventory.items()
    }
    current_identity = {
        (case["project"], case["display_name"]): case_id
        for case_id, case in current_inventory.items()
    }
    added = sorted(
        display for display in current_identity if display not in old_identity
    )
    removed = sorted(
        display for display in old_identity if display not in current_identity
    )
    compatible_hits = set()
    mapped_candidates = []
    for hit in (
        assessed.get("hits", []) if assessed.get("state") == "compatible" else []
    ):
        old_case = inventory[hit["case_id"]]
        current_id = current_identity.get(
            (old_case["project"], old_case["display_name"])
        )
        if current_id is None:
            continue
        compatible_hits.add(current_id)
        mapped_candidates.append(
            {
                "case_id": current_id,
                "project": old_case["project"],
                "evidence": hit["evidence"],
            }
        )
    selector_results = {}
    variant_truth_root = Path(truth_variant["tests"][0]["cwd"])
    require_source(root, changed["changed_digest"])
    require_source(variant_truth_root, changed["changed_digest"])
    for version, binary in (("milestone1", codekb), ("frozen", frozen_codekb)):
        static_root = create_static_workspace(out, scenario["id"], version, root)
        check = code_kb_check(binary, static_root)
        require_source(static_root, changed["changed_digest"])
        report = check["report"]
        commands, uncommanded = report_commands(report)
        static_candidates, command_records = command_candidates(
            commands,
            current_inventory,
            allowed_projects,
            evidence_tiers(report),
        )
        executed = []
        for index, record in enumerate(command_records):
            with static_lock:
                if static_counter[version] >= max_commands:
                    record["execution_state"] = "cut-at-command-limit"
                    continue
                static_counter[version] += 1
            if record["state"] not in {"exact", "method"}:
                record["execution_state"] = "not-a-specific-command"
                continue
            safe_label = f"{version}-{index + 1:02d}"
            execution = run_selected_command(
                record["command"], record, variant_truth_root, safe_label
            )
            require_source(variant_truth_root, changed["changed_digest"])
            execution["expected_case_ids"] = record["case_ids"]
            if execution.get("trx") and Path(execution["trx"]).is_file():
                project = record["project"]
                run_results, run_unknown = read_trx(
                    Path(execution["trx"]), project, current_inventory
                )
                expected = set(record["case_ids"])
                expected_outcomes = {
                    case_id: actual[case_id]
                    for case_id in expected
                    if case_id in actual
                }
                execution["actual_case_ids"] = sorted(run_results)
                execution["unknown_test_names"] = run_unknown
                execution["exact_membership"] = (
                    not run_unknown and set(run_results) == expected
                )
                execution["exact_outcomes"] = execution[
                    "exact_membership"
                ] and matches_run(
                    run_results, expected_outcomes, execution["run"]["returncode"]
                )
                execution["outcomes"] = run_results
                record["execution_state"] = (
                    "exact" if execution["exact_outcomes"] else "mismatched"
                )
            else:
                record["execution_state"] = "failed-to-run"
            executed.append(execution)
        validated_static = [
            candidate
            for candidate in static_candidates
            if any(
                record.get("execution_state") == "exact"
                and candidate["case_id"] in record.get("case_ids", [])
                for record in command_records
            )
        ]
        selector_results[version] = {
            "exit_code": check["returncode"],
            "report": report,
            "broader_test_command": report.get("broader_test_command"),
            "commands": command_records,
            "uncommanded": uncommanded,
            "executed": executed,
            "validated_candidates": validated_static,
            "ranked": rank_static(validated_static, 3),
        }
    static_top = selector_results["milestone1"]["ranked"]
    frozen_static_top = selector_results["frozen"]["ranked"]
    coverage_top = (
        rank_coverage(mapped_candidates, 3)
        if assessed.get("state") == "compatible"
        else []
    )
    replay_top = rank_replay(
        selector_results["milestone1"]["validated_candidates"], compatible_hits, 3
    )
    frozen_replay_top = rank_replay(
        selector_results["frozen"]["validated_candidates"], compatible_hits, 3
    )
    arms = {
        "static": summarize_selection(
            static_top, current_inventory, actual, witness_id
        ),
        "frozen_static": summarize_selection(
            frozen_static_top, current_inventory, actual, witness_id
        ),
        "coverage": summarize_selection(
            coverage_top, current_inventory, actual, witness_id
        ),
        "replay": summarize_selection(
            replay_top, current_inventory, actual, witness_id
        ),
        "frozen_replay": summarize_selection(
            frozen_replay_top, current_inventory, actual, witness_id
        ),
    }
    wait_selection = wait_response.get("selection") or {}
    raw_affected = wait_selection.get("cases") or []
    if not isinstance(raw_affected, list):
        raw_affected = []
    unknown_affected = sorted(
        {
            str(case_id)
            for case_id in raw_affected
            if not isinstance(case_id, str) or case_id not in current_inventory
        }
    )
    affected = sorted(
        {
            case_id
            for case_id in raw_affected
            if isinstance(case_id, str) and case_id in current_inventory
        }
    )
    if not affected and wait_selection.get("projects"):
        projects = set(wait_selection["projects"])
        affected = sorted(
            case_id
            for case_id, case in current_inventory.items()
            if case["project"] in projects
        )
    if wait_selection.get("fallback") and not affected:
        affected = sorted(current_inventory)
    failed_ids = set(truth["failed_case_ids"])
    affected_set = set(affected)
    affected_summary = {
        "selected_case_ids": affected,
        "selected_case_count": len(affected_set),
        "eligible_case_count": len(current_inventory),
        "unknown_case_ids": unknown_affected,
        "failure_recall": len(failed_ids & affected_set) / len(failed_ids)
        if failed_ids
        else None,
        "uncovered_failure_ids": sorted(failed_ids - affected_set),
        "projects": wait_selection.get("projects", []),
        "reasons": wait_selection.get("reasons", []),
        "fallback": wait_selection.get("fallback"),
        "wait_stage": wait_response.get("stage"),
        "changed_paths": wait_response.get("changedPaths", []),
    }
    return {
        "id": scenario["id"],
        "target": {
            "source": scenario["source"],
            "line": scenario["line"],
            "edit": scenario["edit"],
            "witness": scenario["test"],
        },
        "workspace": str(root),
        "base_head": head,
        "base_content_sha256": binding["base_content_sha256"],
        "before_source_sha256": before_hash,
        "after_source_sha256": changed["after_hash"],
        "changed_content_sha256": changed["changed_digest"],
        "worktree_status_after_edit": changed["git_status"],
        "edited_at": edited_at,
        "base_snapshot": base_snapshot,
        "changed_snapshot": changed_token,
        "binding": binding,
        "baseline_inventory_sha256": binding["inventory_sha256"],
        "baseline_inventory_count": len(inventory),
        "changed_inventory_count": len(current_inventory),
        "changed_inventory_added": added,
        "changed_inventory_removed": removed,
        "base_coverage": cover_response,
        "coverage_assessment": assessed,
        "static": selector_results,
        "affected_set": affected_summary,
        "arms": arms,
        "calls": calls,
        "independent_truth": truth,
        "independent_outcomes": actual,
    }


def read_json(path: Path) -> dict:
    value = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(value, dict):
        raise TypeError(f"expected JSON object in {path}")
    return value


def verify_environment(
    codekb: Path, frozen_codekb: Path, agentct: Path, agentct_repo: Path
) -> dict:
    codekb = codekb.resolve()
    if codekb != CODE_KB.resolve() or not codekb.is_file():
        raise ValueError("P2 must use target/verification/final/code-kb")
    if (
        digest_file(codekb)
        != "f92f6fbbc78b84700fbd62db4e410912807c987d30ddfa4cf545a53895521183"
    ):
        raise ValueError("milestone selector binary differs from the frozen baseline")
    frozen_codekb = frozen_codekb.resolve()
    if frozen_codekb != FROZEN_CODE_KB.resolve() or not frozen_codekb.is_file():
        raise ValueError("P2 frozen selector must use target/precision/frozen/code-kb")
    frozen_hash = digest_file(frozen_codekb)
    if frozen_hash != FROZEN_CODE_KB_SHA256:
        raise ValueError("frozen selector binary does not match the recorded P5 freeze")
    if not agentct.is_file():
        raise ValueError(f"AgentCt DLL missing: {agentct}")
    revision = git(agentct_repo, "rev-parse", "HEAD")
    if revision[: len(AGENTCT_REVISION)] != AGENTCT_REVISION:
        raise ValueError(f"unexpected AgentCt checkout revision: {revision}")
    dirty = git(agentct_repo, "status", "--porcelain", "--untracked-files=no")
    if dirty:
        raise ValueError("AgentCt source checkout has tracked changes")
    sdk = subprocess.run(
        ["dotnet", "--version"], capture_output=True, text=True, check=True
    ).stdout.strip()
    julie = ROOT / ".tools/julie-extract"
    if (
        not julie.is_file()
        or digest_file(julie)
        != "1d1d8c8392b2846ef186a797fd84e01ee84149bd797ef672b30eb0c45ecdf077"
    ):
        raise ValueError("pinned julie-extract binary is missing")
    return {
        "utc": datetime.now(UTC).isoformat(),
        "platform": platform.platform(),
        "python": sys.version.split()[0],
        "dotnet_sdk": sdk,
        "code_kb_path": str(codekb),
        "code_kb_sha256": digest_file(codekb),
        "frozen_code_kb_path": str(frozen_codekb),
        "frozen_code_kb_sha256": frozen_hash,
        "frozen_code_kb_revision": FROZEN_CODE_KB_REVISION,
        "julie_sha256": digest_file(julie),
        "agentct_revision": revision,
        "agentct_tree": git(agentct_repo, "rev-parse", f"{revision}^{{tree}}"),
        "agentct_dll_path": str(agentct.resolve()),
        "agentct_dll_sha256": digest_file(agentct),
        "runner": "xunit-v2-vstest",
    }


def markdown_report(evidence: dict) -> str:
    arms = ("static", "coverage", "replay", "frozen_static", "frozen_replay")
    rows = [
        "# AgentCt development replay",
        "",
        "The cells show selected cases out of eligible cases. A star means the selection includes the failing witness.",
        "",
        "| Edit | Milestone | Prior coverage | Milestone with coverage | Candidate | Candidate with coverage | Affected | Mapping |",
        "|---|---|---|---|---|---|---|---|",
    ]
    for case in evidence["scenarios"]:
        cells = [case["id"]]
        for arm in arms:
            result = case["arms"][arm]
            hit = " ★" if result["witness_hit"] else ""
            cells.append(
                f"{result['selected_case_count']}/{result['eligible_case_count']}{hit}"
            )
        affected = case["affected_set"]
        cells.extend(
            [
                f"{affected['selected_case_count']}/{affected['eligible_case_count']}",
                case["coverage_assessment"]["state"],
            ]
        )
        rows.append("| " + " | ".join(cells) + " |")
    rows.append("")
    for arm in arms:
        cases = evidence["scenarios"]
        hits = sum(c["arms"][arm]["witness_hit"] for c in cases)
        rows.append(f"- {arm} reached {hits}/{len(cases)} witnesses.")
    return "\n".join(rows) + "\n"


def run(args: argparse.Namespace) -> int:
    out = args.out.resolve()
    if not out.is_relative_to(WORK.resolve()):
        raise ValueError("P2 output must stay under target/precision/agentct")
    if out.exists():
        raise FileExistsError(out)
    out.mkdir(parents=True)
    environment = verify_environment(
        args.code_kb, args.frozen_code_kb, args.agentct, args.agentct_repo
    )
    manifest = read_json(FIXTURE / "cases.json")
    if (
        manifest.get("fixture") != "dotnet-development-coverage"
        or len(manifest.get("scenarios", [])) != 6
    ):
        raise ValueError("unexpected P2 development fixture manifest")
    allowed_projects = set(manifest["test_projects"])
    project_map = fixture_projects(manifest)
    if set(project_map.values()) != allowed_projects:
        raise ValueError("project labels are not unique")
    fixture_hash = digest_bytes(canonical_json(tree_files(FIXTURE)))
    environment["fixture_tree_sha256"] = fixture_hash
    base_truth_root = out / "truth" / "base"
    run_fixture_generator(base_truth_root)
    truth_base = run_uninstrumented_suite(base_truth_root, "base", project_map)
    base_inventory_rows = []
    for test_run in truth_base["tests"]:
        root_path = Path(test_run["trx"])
        trx_root = ET.parse(root_path).getroot()
        for item in trx_root.iter(f"{{{TRX_NAMESPACE}}}UnitTestResult"):
            base_inventory_rows.append(
                {
                    "project": test_run["project"],
                    "display_name": item.attrib["testName"],
                    "outcome": item.attrib["outcome"],
                }
            )
    if len(base_inventory_rows) != 32 or any(
        row["outcome"].lower() != "passed" for row in base_inventory_rows
    ):
        raise ValueError("clean independent base inventory is not 32 passing cases")
    suites = {"base": truth_base}

    def build_truth_variant(scenario: dict) -> tuple[str, dict]:
        truth_root = out / "truth" / scenario["id"]
        run_fixture_generator(truth_root, scenario["id"])
        return scenario["id"], run_uninstrumented_suite(
            truth_root, scenario["id"], project_map
        )

    with ThreadPoolExecutor(max_workers=args.jobs) as executor:
        truth_futures = [
            executor.submit(build_truth_variant, scenario)
            for scenario in manifest["scenarios"]
        ]
        for future in as_completed(truth_futures):
            scenario_id, suite = future.result()
            suites[scenario_id] = suite
    filter_run = run_process(
        [
            "dotnet",
            "test",
            project_map["main"],
            "--no-build",
            "--no-restore",
            "--filter",
            "DisplayName~value%3A 2",
            "--logger",
            "trx;LogFileName=filter-collision.trx",
            "--results-directory",
            "TestResults/filter-collision",
        ],
        base_truth_root,
        dotnet_environment(),
        180,
    )
    filter_path = base_truth_root / "TestResults/filter-collision/filter-collision.trx"
    if filter_run.get("returncode") != 0 or not filter_path.is_file():
        raise ValueError("ambiguous filter control could not run")
    filter_names = []
    for item in (
        ET.parse(filter_path).getroot().iter(f"{{{TRX_NAMESPACE}}}UnitTestResult")
    ):
        filter_names.append(item.attrib.get("testName", ""))
    if (
        len(filter_names) != 2
        or not any("value: 2" in name for name in filter_names)
        or not any("value: 20" in name for name in filter_names)
    ):
        raise ValueError(f"ambiguous filter did not return both cases: {filter_names}")
    scenarios = []
    static_counter = {"milestone1": 0, "frozen": 0}
    static_lock = threading.Lock()

    def replay_scenario(scenario: dict) -> dict:
        result = run_scenario(
            out,
            scenario,
            allowed_projects,
            args.agentct,
            args.code_kb,
            args.frozen_code_kb,
            environment,
            truth_base,
            suites[scenario["id"]],
            args.max_commands,
            static_counter,
            static_lock,
        )
        result["independent_build_seconds"] = round(
            suites[scenario["id"]]["build"]["elapsed_seconds"], 6
        )
        result["independent_execution_seconds"] = round(
            sum(run["elapsed_seconds"] for run in suites[scenario["id"]]["tests"]), 6
        )
        return result

    with ThreadPoolExecutor(max_workers=args.jobs) as executor:
        futures = {
            executor.submit(replay_scenario, scenario): scenario
            for scenario in manifest["scenarios"]
        }
        for future in as_completed(futures):
            scenario = futures[future]
            result = future.result()
            scenarios.append(result)
            save_json(out / "scenario-results" / f"{scenario['id']}.json", result)
            print(
                f"Recorded {scenario['id']}: coverage={result['coverage_assessment']['state']} affected={result['affected_set']['selected_case_count']}/{result['affected_set']['eligible_case_count']}"
            )
    scenarios.sort(
        key=lambda item: next(
            index
            for index, scenario in enumerate(manifest["scenarios"])
            if scenario["id"] == item["id"]
        )
    )
    evidence = {
        "schema": 1,
        "run_dir": out.name,
        "environment": environment,
        "fixture_manifest_sha256": digest_file(FIXTURE / "cases.json"),
        "filter_collision": {
            "filter": "DisplayName~value%3A 2",
            "case_ids": filter_names,
            "returncode": filter_run["returncode"],
            "elapsed_seconds": filter_run["elapsed_seconds"],
        },
        "base_truth": {
            "build": truth_base["build"],
            "tests": truth_base["tests"],
            "eligible": 32,
        },
        "scenarios": scenarios,
        "executed_static_commands": static_counter,
    }
    save_json(out / "evidence.json", evidence)
    summary = markdown_report(evidence)
    save_text(out / "summary.md", summary)
    if args.summary:
        save_text(args.summary.resolve(), summary)
    print(f"P2 evidence: {out / 'evidence.json'}")
    print(f"P2 summary: {out / 'summary.md'}")
    return 0


def save_json(path: Path, value: object) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("x", encoding="utf-8", newline="\n") as output:
        json.dump(value, output, ensure_ascii=False, sort_keys=True, indent=2)
        output.write("\n")


def save_text(path: Path, value: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("x", encoding="utf-8", newline="\n") as output:
        output.write(value)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run", choices=["run"])
    parser.add_argument(
        "--out",
        type=Path,
        default=WORK / datetime.now(UTC).strftime("p2-%Y%m%dT%H%M%SZ"),
    )
    parser.add_argument("--summary", type=Path)
    parser.add_argument("--code-kb", type=Path, default=CODE_KB)
    parser.add_argument("--frozen-code-kb", type=Path, default=FROZEN_CODE_KB)
    parser.add_argument("--agentct", type=Path, default=AGENTCT_DLL)
    parser.add_argument("--agentct-repo", type=Path, default=AGENTCT_REPO)
    parser.add_argument("--max-commands", type=int, default=50)
    parser.add_argument("--jobs", type=int, default=2)
    args = parser.parse_args(argv)
    if args.max_commands < 0 or args.max_commands > 50:
        parser.error("--max-commands must be between 0 and 50")
    if args.jobs < 1 or args.jobs > 3:
        parser.error("--jobs must be between 1 and 3")
    try:
        return run(args)
    except (OSError, ValueError, json.JSONDecodeError) as error:
        print(f"P2 replay failed: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
