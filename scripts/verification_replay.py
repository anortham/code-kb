#!/usr/bin/env python3
"""Replay frozen change-verification development cases on clean Git snapshots."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path
from typing import Any


ROOT = Path(__file__).resolve().parents[1]
SCHEMA = 1
TIMEOUT_SECONDS = 600


class ReplayError(RuntimeError):
    pass


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for block in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def confirmation_input_digest(case: dict[str, Any]) -> str:
    identity = "\0".join(
        (case["repo"], case["revision"], case.get("project_root", "."), case["path"], case["patch_sha256"])
    )
    return sha256_bytes(identity.encode())


def read_json(path: Path, label: str) -> dict[str, Any]:
    try:
        value = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, UnicodeError, json.JSONDecodeError) as error:
        raise ReplayError(f"cannot read {label} {path}: {error}") from error
    if not isinstance(value, dict):
        raise ReplayError(f"{label} must be a JSON object: {path}")
    return value


def validate_manifest(manifest: dict[str, Any]) -> list[dict[str, Any]]:
    if manifest.get("schema") != SCHEMA:
        raise ReplayError(f"manifest schema must be {SCHEMA}")
    cases = manifest.get("cases")
    if not isinstance(cases, list) or not cases:
        raise ReplayError("manifest must contain development cases")
    seen_ids: set[str] = set()
    seen_inputs: set[str] = set()
    for case in cases:
        if not isinstance(case, dict):
            raise ReplayError("each development case must be an object")
        required = ("id", "repo", "revision", "path", "patch", "patch_sha256")
        if any(not isinstance(case.get(key), str) or not case[key] for key in required):
            raise ReplayError("each development case needs id, repo, revision, path, patch, and patch_sha256")
        if not re.fullmatch(r"[a-z0-9][a-z0-9-]{0,63}", case["id"]):
            raise ReplayError(f"case id is not a safe short identifier: {case['id']}")
        if case["id"] in seen_ids:
            raise ReplayError(f"duplicate development case id {case['id']}")
        seen_ids.add(case["id"])
        if not re.fullmatch(r"[0-9a-f]{40}", case["revision"]):
            raise ReplayError(f"{case['id']} has an invalid full Git revision")
        actual_patch = sha256_bytes(case["patch"].encode())
        if actual_patch != case["patch_sha256"]:
            raise ReplayError(f"{case['id']} patch digest differs from its frozen patch")
        input_digest = confirmation_input_digest(case)
        if input_digest in seen_inputs:
            raise ReplayError(f"confirmation input is reused by {case['id']}")
        seen_inputs.add(input_digest)
    return cases


def validate_results(manifest: dict[str, Any], results: dict[str, Any]) -> None:
    cases = validate_manifest(manifest)
    if results.get("schema") != SCHEMA:
        raise ReplayError(f"results schema must be {SCHEMA}")
    records = results.get("cases")
    if not isinstance(records, list):
        raise ReplayError("results must contain case records")
    expected = {case["id"]: case for case in cases}
    actual: dict[str, dict[str, Any]] = {}
    confirmation_inputs: set[str] = set()
    for record in records:
        if not isinstance(record, dict) or not isinstance(record.get("id"), str):
            raise ReplayError("each result must name a case id")
        case_id = record["id"]
        if case_id not in expected:
            raise ReplayError(f"result names unknown case {case_id}")
        if case_id in actual:
            raise ReplayError(f"duplicate result for {case_id}")
        actual[case_id] = record
        input_digest = record.get("confirmation_input_sha256")
        if not isinstance(input_digest, str):
            raise ReplayError(f"{case_id} has no confirmation input digest")
        if input_digest in confirmation_inputs:
            raise ReplayError(f"confirmation input is reused by {case_id}")
        confirmation_inputs.add(input_digest)
    for case_id, case in expected.items():
        record = actual.get(case_id)
        if record is None:
            raise ReplayError(f"missing result for {case_id}")
        if record.get("patch_sha256") != case["patch_sha256"]:
            raise ReplayError(f"{case_id} patch digest differs from the frozen case")
        if record.get("confirmation_input_sha256") != confirmation_input_digest(case):
            raise ReplayError(f"{case_id} confirmation input differs from the frozen case")
        baseline = record.get("baseline")
        if not isinstance(baseline, dict) or not isinstance(baseline.get("clean_check"), dict):
            raise ReplayError(f"{case_id} has no baseline record")
        if baseline["clean_check"].get("status") != "ok":
            raise ReplayError(f"{case_id} baseline check did not complete cleanly")
        baseline_test = baseline.get("test")
        if not isinstance(baseline_test, dict) or baseline_test.get("returncode") != 0:
            raise ReplayError(f"{case_id} baseline tests did not pass")
        checks = record.get("checks")
        if not isinstance(checks, dict):
            raise ReplayError(f"{case_id} is missing replay checks")
        for key in ("text", "json", "blast_radius", "blast_radius_json", "context", "context_json"):
            if not isinstance(checks.get(key), dict) or checks[key].get("returncode") != 0:
                raise ReplayError(f"{case_id} is missing a successful {key} result")
        if not isinstance(checks.get("mcp"), dict) or checks["mcp"].get("status") != "ok":
            raise ReplayError(f"{case_id} is missing a successful MCP result")
        if not isinstance(checks.get("fail_on_proven"), dict) or checks["fail_on_proven"].get("passed_expectation") is not True:
            raise ReplayError(f"{case_id} did not meet its fail-on-proven expectation")
        if not isinstance(checks.get("stop"), dict) or checks["stop"].get("ran") is not True or checks["stop"].get("passed_expectation") is not True:
            raise ReplayError(f"{case_id} did not meet its Stop expectation")
        if not isinstance(record.get("test"), dict) or record["test"].get("passed_expectation") is not True:
            raise ReplayError(f"{case_id} did not meet its changed-test expectation")
        if not isinstance(record.get("result"), dict) or record["result"].get("status") != "complete":
            raise ReplayError(f"{case_id} is missing its completed result")


def git(root: Path, *args: str, check: bool = True) -> subprocess.CompletedProcess[str]:
    done = subprocess.run(
        ["git", "-C", str(root), *args],
        capture_output=True,
        text=True,
        errors="replace",
        check=False,
    )
    if check and done.returncode != 0:
        raise ReplayError(f"git {' '.join(args)} failed in {root}: {done.stderr.strip()}")
    return done


def command_record(
    command: list[str],
    cwd: Path,
    env: dict[str, str],
    stdout_path: Path,
    stderr_path: Path,
    label: str,
    timeout: int = TIMEOUT_SECONDS,
) -> dict[str, Any]:
    started = time.perf_counter()
    try:
        done = subprocess.run(command, cwd=cwd, env=env, capture_output=True, timeout=timeout, check=False)
        stdout = done.stdout
        stderr = done.stderr
        returncode = done.returncode
        error = None
    except subprocess.TimeoutExpired as exc:
        stdout = exc.stdout or b""
        stderr = exc.stderr or b""
        returncode = None
        error = f"timeout after {timeout} s"
    stdout_path.parent.mkdir(parents=True, exist_ok=True)
    stdout_path.write_bytes(stdout if isinstance(stdout, bytes) else stdout.encode())
    stderr_path.write_bytes(stderr if isinstance(stderr, bytes) else stderr.encode())
    return {
        "label": label,
        "command": command,
        "cwd": str(cwd),
        "returncode": returncode,
        "seconds": round(time.perf_counter() - started, 2),
        "stdout_file": str(stdout_path),
        "stderr_file": str(stderr_path),
        "stdout_sha256": sha256_bytes(stdout if isinstance(stdout, bytes) else stdout.encode()),
        "stderr_sha256": sha256_bytes(stderr if isinstance(stderr, bytes) else stderr.encode()),
        "summary": summary_line(stdout if isinstance(stdout, bytes) else stdout.encode()),
        "error": error,
    }


def summary_line(output: bytes) -> str:
    text = output.decode(errors="replace")
    matches = [line.strip() for line in text.splitlines() if re.search(r"(?:Passed|Failed|passed|failed|no symbol changed shape)", line)]
    return matches[-1] if matches else ""


def code_kb_record(
    binary: Path,
    root: Path,
    env: dict[str, str],
    evidence_dir: Path,
    case_id: str,
    label: str,
    args: list[str],
) -> dict[str, Any]:
    return command_record(
        [str(binary), "--root", str(root), *args],
        root,
        env,
        evidence_dir / f"{label}.stdout",
        evidence_dir / f"{label}.stderr",
        label,
    )


def run_mcp(
    binary: Path,
    root: Path,
    env: dict[str, str],
    evidence_dir: Path,
) -> dict[str, Any]:
    started = subprocess.Popen(
        [str(binary), "--root", str(root), "serve"],
        cwd=root,
        env={**env, "CODE_KB_INDEX_WAIT_MS": "60000"},
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        text=True,
        bufsize=1,
    )
    next_id = 0

    def request(method: str, params: dict[str, Any] | None = None) -> dict[str, Any]:
        nonlocal next_id
        next_id += 1
        message: dict[str, Any] = {"jsonrpc": "2.0", "id": next_id, "method": method}
        if params is not None:
            message["params"] = params
        if started.stdin is None or started.stdout is None:
            raise ReplayError("MCP server streams were not opened")
        started.stdin.write(json.dumps(message) + "\n")
        started.stdin.flush()
        line = started.stdout.readline()
        if not line:
            raise ReplayError("MCP server closed stdout before replying")
        response = json.loads(line)
        if response.get("id") != next_id:
            raise ReplayError(f"MCP {method} answered id {response.get('id')}, expected {next_id}")
        if "error" in response:
            raise ReplayError(f"MCP {method} failed: {response['error']}")
        return response.get("result") or {}

    try:
        initialization = request(
            "initialize",
            {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": {"name": "verification-replay", "version": "1"},
            },
        )
        if started.stdin is None:
            raise ReplayError("MCP server stdin was closed after initialize")
        started.stdin.write('{"jsonrpc":"2.0","method":"notifications/initialized"}\n')
        started.stdin.flush()
        tools = request("tools/list", {})
        tool_names = [tool.get("name") for tool in tools.get("tools", [])]
        if "check_edit" not in tool_names:
            raise ReplayError("MCP tools/list did not expose check_edit")
        check = request("tools/call", {"name": "check_edit", "arguments": {"project_root": str(root), "base": "HEAD"}})
        if check.get("isError") is True:
            raise ReplayError(f"MCP check_edit returned an error: {check}")
        result = {"initialize": initialization, "tools": tools, "check_edit": check}
        evidence_dir.mkdir(parents=True, exist_ok=True)
        (evidence_dir / "mcp.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
        return {"status": "ok", "evidence_file": str(evidence_dir / "mcp.json"), "tools": tool_names}
    except (OSError, json.JSONDecodeError, ReplayError) as error:
        return {"status": "error", "error": str(error)}
    finally:
        if started.stdin:
            started.stdin.close()
        try:
            started.wait(timeout=TIMEOUT_SECONDS)
        except subprocess.TimeoutExpired:
            started.kill()
            started.wait(timeout=10)


def run_stop(binary: Path, root: Path, env: dict[str, str], evidence_dir: Path, case_id: str) -> dict[str, Any]:
    session_id = f"verification-{case_id}"
    session_dir = root / ".code-kb/sessions"
    session_dir.mkdir(parents=True, exist_ok=True)
    session_file = session_dir / f"{session_id}.json"
    session_file.write_text(json.dumps({"base": "HEAD"}), encoding="utf-8")
    payload = json.dumps({"session_id": session_id, "cwd": str(root), "hook_event_name": "Stop"})
    try:
        done = subprocess.run(
            [str(binary), "hook", "Stop"],
            input=payload,
            cwd=root,
            env=env,
            capture_output=True,
            text=True,
            timeout=TIMEOUT_SECONDS,
            check=False,
        )
        (evidence_dir / "stop.stdout").write_text(done.stdout, encoding="utf-8")
        (evidence_dir / "stop.stderr").write_text(done.stderr, encoding="utf-8")
        state = json.loads(session_file.read_text(encoding="utf-8")) if session_file.exists() else {}
        response = json.loads(done.stdout) if done.stdout.strip() else {}
        return {
            "label": "stop",
            "command": [str(binary), "hook", "Stop"],
            "stdout_file": str(evidence_dir / "stop.stdout"),
            "stderr_file": str(evidence_dir / "stop.stderr"),
            "stdout_sha256": sha256_bytes(done.stdout.encode()),
            "stderr_sha256": sha256_bytes(done.stderr.encode()),
            "summary": "",
            "returncode": done.returncode,
            "ran": "checked_diff" in state,
            "block": response.get("decision") == "block",
            "reason": response.get("reason", ""),
        }
    except (OSError, json.JSONDecodeError, subprocess.TimeoutExpired) as error:
        return {"label": "stop", "error": str(error), "ran": False, "block": False}
    finally:
        session_file.unlink(missing_ok=True)
        (session_dir / f"{session_id}.lock").unlink(missing_ok=True)


def load_repositories(values: list[str]) -> dict[str, Path]:
    repositories: dict[str, Path] = {}
    for value in values:
        name, separator, raw_path = value.partition("=")
        if not separator or not name or not raw_path:
            raise ReplayError(f"repository must be NAME=PATH: {value}")
        path = Path(raw_path).expanduser().resolve()
        if not (path / ".git").exists():
            raise ReplayError(f"repository path has no .git entry: {path}")
        repositories[name] = path
    return repositories


def resolve_test_command(case: dict[str, Any], python: Path) -> tuple[list[str], Path, dict[str, str]]:
    test = case.get("test")
    if not isinstance(test, dict) or not isinstance(test.get("command"), list):
        raise ReplayError(f"{case['id']} has no test command")
    command = [str(part).replace("{python}", str(python)) for part in test["command"]]
    return command, Path(test.get("cwd", ".")), {key: str(value) for key, value in test.get("env", {}).items()}


def write_json(path: Path, value: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n", encoding="utf-8")


def run_case(
    case: dict[str, Any],
    source: Path,
    scratch: Path,
    evidence: Path,
    binary: Path,
    extractor: Path,
    python: Path,
) -> dict[str, Any]:
    case_root = scratch / case["id"]
    if case_root.exists():
        raise ReplayError(f"snapshot path already exists; refusing to reuse confirmation input: {case_root}")
    clone = subprocess.run(
        ["git", "clone", "--shared", "--no-checkout", str(source), str(case_root)],
        capture_output=True,
        text=True,
        check=False,
    )
    if clone.returncode != 0:
        raise ReplayError(f"cannot create fresh snapshot for {case['id']}: {clone.stderr.strip()}")
    git(case_root, "checkout", "--quiet", "--detach", case["revision"])
    current_revision = git(case_root, "rev-parse", "HEAD").stdout.strip()
    if current_revision != case["revision"]:
        raise ReplayError(f"{case['id']} checked out {current_revision}, expected {case['revision']}")
    project_root = (case_root / case.get("project_root", ".")).resolve()
    if project_root != case_root and case_root not in project_root.parents:
        raise ReplayError(f"{case['id']} project root escapes its snapshot")
    if project_root != case_root:
        git(project_root, "init", "--quiet", "--initial-branch=baseline")
        git(project_root, "config", "user.name", "code-kb verification replay")
        git(project_root, "config", "user.email", "verification-replay@example.invalid")
        git(project_root, "add", "--force", "--all")
        git(project_root, "commit", "--quiet", "-m", "frozen source snapshot")
    patch_path = (project_root / case["path"]).resolve()
    if case_root not in patch_path.parents or not patch_path.is_file():
        raise ReplayError(f"{case['id']} patch path escapes or is missing: {case['path']}")
    before_sha = sha256_file(patch_path)
    if case.get("before_sha256") and before_sha != case["before_sha256"]:
        raise ReplayError(f"{case['id']} base file digest differs from the frozen source")
    command, relative_cwd, test_env = resolve_test_command(case, python)
    test_cwd = (project_root / relative_cwd).resolve()
    if project_root not in test_cwd.parents and test_cwd != project_root:
        raise ReplayError(f"{case['id']} test working directory escapes its snapshot")
    env = {
        **os.environ,
        "JULIE_EXTRACT_BIN": str(extractor),
        "CODE_KB_NO_TELEMETRY": "1",
        "CODE_KB_TELEMETRY_DIR": str(evidence / case["id"] / "telemetry"),
        **test_env,
    }
    case_evidence = evidence / case["id"]
    base_test = command_record(
        command,
        test_cwd,
        env,
        case_evidence / "baseline-test.stdout",
        case_evidence / "baseline-test.stderr",
        "baseline-test",
    )
    if base_test["returncode"] != 0:
        raise ReplayError(f"{case['id']} baseline tests failed; evidence is in {case_evidence}")
    scan = code_kb_record(binary, project_root, env, case_evidence, case["id"], "baseline-scan", ["scan"])
    clean_text = code_kb_record(
        binary, project_root, env, case_evidence, case["id"], "baseline-check-text", ["check", "--base", "HEAD"]
    )
    clean_json = code_kb_record(
        binary,
        project_root,
        env,
        case_evidence,
        case["id"],
        "baseline-check-json",
        ["check", "--base", "HEAD", "--json"],
    )
    clean_report = json.loads(Path(clean_json["stdout_file"]).read_text(encoding="utf-8")) if clean_json["returncode"] == 0 else {}
    if scan["returncode"] != 0 or clean_text["returncode"] != 0 or clean_json["returncode"] != 0 or clean_report.get("changes"):
        raise ReplayError(f"{case['id']} clean baseline indexing or check failed; evidence is in {case_evidence}")
    patch = case["patch"].encode()
    patch_check = subprocess.run(
        ["git", "-C", str(case_root), "apply", "--check", "-"],
        input=patch,
        capture_output=True,
        check=False,
    )
    if patch_check.returncode != 0:
        raise ReplayError(f"{case['id']} patch does not apply cleanly: {patch_check.stderr.decode(errors='replace')}")
    applied = subprocess.run(
        ["git", "-C", str(case_root), "apply", "-"], input=patch, capture_output=True, check=False
    )
    if applied.returncode != 0:
        raise ReplayError(f"{case['id']} patch application failed: {applied.stderr.decode(errors='replace')}")
    after_sha = sha256_file(patch_path)
    expected_after = case.get("after_sha256")
    if expected_after and after_sha != expected_after:
        raise ReplayError(f"{case['id']} changed patch output differs from its frozen source")
    checks = {
        "text": code_kb_record(binary, project_root, env, case_evidence, case["id"], "check-text", ["check", "--base", "HEAD"]),
        "json": code_kb_record(binary, project_root, env, case_evidence, case["id"], "check-json", ["check", "--base", "HEAD", "--json"]),
        "fail_on_proven": code_kb_record(binary, project_root, env, case_evidence, case["id"], "check-fail-on-proven", ["check", "--base", "HEAD", "--fail-on-proven"]),
        "blast_radius": code_kb_record(binary, project_root, env, case_evidence, case["id"], "blast-radius", ["blast-radius"]),
        "blast_radius_json": code_kb_record(binary, project_root, env, case_evidence, case["id"], "blast-radius-json", ["blast-radius", "--json"]),
    }
    context_symbol = case.get("context_symbol", case["symbol"])
    checks["context"] = code_kb_record(
        binary,
        project_root,
        env,
        case_evidence,
        case["id"],
        "context",
        ["context", context_symbol, "--file", case["path"]],
    )
    checks["context_json"] = code_kb_record(
        binary,
        project_root,
        env,
        case_evidence,
        case["id"],
        "context-json",
        ["context", context_symbol, "--file", case["path"], "--json"],
    )
    checks["mcp"] = run_mcp(binary, project_root, env, case_evidence)
    checks["stop"] = run_stop(binary, project_root, env, case_evidence, case["id"])
    changed_test = command_record(
        command,
        test_cwd,
        env,
        case_evidence / "changed-test.stdout",
        case_evidence / "changed-test.stderr",
        "changed-test",
    )
    expected_test_exit = int(case.get("expected_test_exit", 0))
    expected_proven_exit = int(case.get("expected_fail_on_proven", 0))
    checks["fail_on_proven"]["expected_returncode"] = expected_proven_exit
    checks["fail_on_proven"]["passed_expectation"] = checks["fail_on_proven"]["returncode"] == expected_proven_exit
    expected_stop_block = bool(case.get("expected_stop_block", False))
    checks["stop"]["expected_block"] = expected_stop_block
    checks["stop"]["passed_expectation"] = checks["stop"].get("block") is expected_stop_block
    required_commands = ("text", "json", "blast_radius", "blast_radius_json", "context", "context_json")
    checks_complete = all(checks[key]["returncode"] == 0 for key in required_commands)
    checks_complete = checks_complete and checks["mcp"].get("status") == "ok"
    checks_complete = checks_complete and checks["fail_on_proven"]["passed_expectation"]
    checks_complete = checks_complete and checks["stop"].get("ran") is True and checks["stop"]["passed_expectation"]
    test_passed = changed_test["returncode"] == expected_test_exit
    result = {
        "id": case["id"],
        "project_root": str(project_root),
        "patch_sha256": case["patch_sha256"],
        "confirmation_input_sha256": confirmation_input_digest(case),
        "baseline": {
            "source_revision": current_revision,
            "base_file_sha256": before_sha,
            "clean_check": {"status": "ok", "text": clean_text, "json": clean_json},
            "test": base_test,
        },
        "patch": {"after_file_sha256": after_sha, "expected_file_sha256": expected_after},
        "checks": checks,
        "test": changed_test | {"expected_returncode": expected_test_exit, "passed_expectation": test_passed},
        "result": {"status": "complete" if checks_complete and test_passed else "incomplete"},
    }
    return result


def run_replay(args: argparse.Namespace) -> int:
    manifest_path = Path(args.manifest).resolve()
    manifest = read_json(manifest_path, "manifest")
    cases = validate_manifest(manifest)
    output_path = Path(args.out).resolve()
    scratch = Path(args.scratch).resolve()
    evidence = output_path.parent / f"{output_path.stem}.evidence"
    if output_path.exists():
        raise ReplayError(f"results path already exists; use a new output path: {output_path}")
    binary = Path(args.code_kb).resolve()
    extractor = Path(args.extractor).resolve()
    python = Path(args.python).expanduser().absolute()
    for label, path in (("code-kb binary", binary), ("Julie extractor", extractor), ("Python", python)):
        if not path.is_file() or not os.access(path, os.X_OK):
            raise ReplayError(f"{label} is not executable: {path}")
    repositories = load_repositories(args.repo)
    scratch.mkdir(parents=True, exist_ok=True)
    output = {
        "schema": SCHEMA,
        "manifest": str(manifest_path),
        "manifest_sha256": sha256_file(manifest_path),
        "binary": str(binary),
        "binary_sha256": sha256_file(binary),
        "extractor": str(extractor),
        "extractor_sha256": sha256_file(extractor),
        "started": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "cases": [],
    }
    write_json(output_path, output)
    errors = 0
    for case in cases:
        source = repositories.get(case["repo"])
        if source is None:
            raise ReplayError(f"no repository path was supplied for {case['repo']}")
        try:
            result = run_case(case, source, scratch, evidence, binary, extractor, python)
            output["cases"].append(result)
            if result["result"]["status"] != "complete":
                errors += 1
                print(f"{case['id']}: one or more replay checks did not meet their expectations", file=sys.stderr)
            print(f"{case['id']}: test rc {result['test']['returncode']} (expected {case.get('expected_test_exit', 0)})", file=sys.stderr)
        except ReplayError as error:
            errors += 1
            output["cases"].append(
                {
                    "id": case["id"],
                    "patch_sha256": case["patch_sha256"],
                    "confirmation_input_sha256": confirmation_input_digest(case),
                    "baseline": {"clean_check": {"status": "error"}},
                    "result": {"status": "error", "error": str(error)},
                }
            )
            print(f"{case['id']}: {error}", file=sys.stderr)
        write_json(output_path, output)
    output["finished"] = datetime.now(timezone.utc).isoformat(timespec="seconds")
    write_json(output_path, output)
    print(output_path)
    return 1 if errors else 0


def cmd_validate(args: argparse.Namespace) -> int:
    manifest = read_json(Path(args.manifest), "manifest")
    results = read_json(Path(args.results), "results")
    validate_results(manifest, results)
    print(f"validated {len(manifest['cases'])} development cases")
    return 0


def audit_inputs(args: argparse.Namespace) -> int:
    """Detect duplicate base/patch pairs before exposing a candidate to private cases."""
    try:
        lines = Path(args.hashes).read_text(encoding="utf-8").splitlines()
    except OSError as error:
        raise ReplayError(f"cannot read input inventory: {error}") from error
    tasks: dict[str, dict[str, str]] = {}
    for number, line in enumerate(lines, 1):
        digest, sep, path = line.partition("  ")
        if not sep or not re.fullmatch(r"[0-9a-f]{64}", digest):
            raise ReplayError(f"invalid input hash on line {number}")
        if not path.startswith("cases/"):
            continue
        case, slash, entry = path[6:].partition("/")
        if not case or not slash or not entry:
            raise ReplayError(f"invalid case path on line {number}")
        files = tasks.setdefault(case, {})
        if entry in files:
            raise ReplayError(f"duplicate input path {path}")
        files[entry] = digest
    if not tasks:
        raise ReplayError("no confirmation cases in the inventory")
    inputs = {}
    patches = {}
    duplicates = []
    for case, files in sorted(tasks.items()):
        base = tuple(sorted((name, value) for name, value in files.items() if name.startswith("base/")))
        fault = files.get("fault.patch")
        if not base or not fault:
            raise ReplayError(f"{case} missing base or fault")
        previous = inputs.setdefault((base, fault), case)
        shared = patches.setdefault(fault, case)
        if previous != case:
            duplicates.append(f"{previous} and {case}")
        elif shared != case:
            print(f"review shared patch on different bases in {shared} and {case}")
    if duplicates:
        raise ReplayError("identical bases and faults in " + ", ".join(duplicates))
    print(f"{len(inputs)} distinct base and fault pairs. Review task independence separately.")
    return 0


def parser() -> argparse.ArgumentParser:
    root = argparse.ArgumentParser(description=__doc__)
    subcommands = root.add_subparsers(dest="command", required=True)
    audit = subcommands.add_parser("audit-inputs", help="detect repeated offline cases from their hash inventory")
    audit.add_argument("--hashes", required=True)
    audit.set_defaults(function=audit_inputs)
    validate = subcommands.add_parser("validate", help="check frozen cases and replay result integrity")
    validate.add_argument("--manifest", required=True)
    validate.add_argument("--results", required=True)
    validate.set_defaults(function=cmd_validate)
    run = subcommands.add_parser("run", help="run every case in a fresh snapshot")
    run.add_argument("--manifest", required=True)
    run.add_argument("--code-kb", required=True)
    run.add_argument("--extractor", required=True)
    run.add_argument("--python", default=sys.executable)
    run.add_argument("--repo", action="append", default=[], metavar="NAME=PATH")
    run.add_argument("--scratch", required=True)
    run.add_argument("--out", required=True)
    run.set_defaults(function=run_replay)
    return root


def main(argv: list[str] | None = None) -> int:
    args = parser().parse_args(argv)
    try:
        return args.function(args)
    except ReplayError as error:
        print(str(error), file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
