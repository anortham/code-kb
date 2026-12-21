#!/usr/bin/env python3
"""Freeze and measure the explicit-check performance fixtures."""

import argparse
import datetime
import hashlib
import json
import math
import os
import platform
import random
import re
import selectors
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
FIXTURE_DIR = REPO_ROOT / "evals/change-verification/performance"
FIXTURE_SPEC_PATH = FIXTURE_DIR / "fixtures.json"
BASELINE_PATH = FIXTURE_DIR / "baseline.json"
PRIVATE_DIR = REPO_ROOT / "target/verification/performance"
FROZEN_DIR = PRIVATE_DIR / "frozen"
EXPECTED_CODE_KB_VERSION = "code-kb 3.1.0"
EXPECTED_CODE_KB_SHA256 = "724c9f5b728fba7a2272ea6169132a6aa68d7ca8d85f524b721123e0f7d4041e"
EXPECTED_JULIE_VERSION = "julie-extract 3.14.0"
EXPECTED_JULIE_SHA256 = "1d1d8c8392b2846ef186a797fd84e01ee84149bd797ef672b30eb0c45ecdf077"
CODE_KB_SOURCE_COMMIT = "e92c126"
WARM_REPETITIONS = 30
FRESH_INDEX_RUNS = 3
CHECK_TIMEOUT_SECONDS = 60
SERVE_TIMEOUT_SECONDS = 60
SYMBOL_LIMIT_CUT = re.compile(r"Checked (\d+) of (\d+) changed symbols")
TIME_LIMIT_CUT = re.compile(r"after (\d+) of (\d+) changed symbols")


class PerformanceError(RuntimeError):
    pass


def fixture_inputs(name):
    if name == "clean":
        setup = {}
        changed = {
            "src/clean.py": {
                "before": "def normalize(value: str) -> str:\n    return value.strip()\n",
                "after": "def normalize(value: str) -> str:\n    return value.strip().lower()\n",
            }
        }
    elif name == "small":
        setup = {
            "tests/RatingTests.cs": "using Xunit;\nnamespace Fixture.Tests;\npublic sealed class RatingTests {\n    [Fact]\n    public void Custom_stars_are_used() {\n        var rating = new Rating { Stars = 12 };\n        Assert.Equal(12, rating.Stars);\n    }\n}\n"
        }
        changed = {
            "src/Rating.cs": {
                "before": "using Microsoft.AspNetCore.Components;\nnamespace Fixture;\npublic sealed class Rating {\n    [Parameter]\n    public int Stars { get; set; } = 5;\n}\n",
                "after": "using Microsoft.AspNetCore.Components;\nnamespace Fixture;\npublic sealed class Rating {\n    public int Stars { get; set; } = 5;\n}\n",
            }
        }
    elif name == "mixed":
        setup = {
            "tests/test_blog.py": "def test_create(client):\n    response = client.post(\"/create\")\n    assert response.status_code == 200\n",
            "tests/test_payload.py": "from src.payload import parse_payload\n\ndef test_parse_payload():\n    assert parse_payload({\"id\": 1}) == {\"id\": 1}\n",
        }
        changed = {
            "src/flaskr/blog.py": {
                "before": "from flask import Flask\n\napp = Flask(__name__)\n\n@app.route(\"/create\", methods=[\"GET\", \"POST\"])\ndef create():\n    return \"created\"\n",
                "after": "from flask import Flask\n\napp = Flask(__name__)\n\n@app.route(\"/create\", methods=[\"GET\"])\ndef create():\n    return \"created\"\n",
            },
            "src/MathOps.cs": {
                "before": "using System.Diagnostics.Contracts;\nnamespace Fixture;\npublic static class MathOps {\n    [Pure] public static int Add(int left, int right) => left + right;\n    [Pure] public static int Subtract(int left, int right) => left - right;\n    [Pure] public static int Multiply(int left, int right) => left * right;\n}\n",
                "after": "using System.Diagnostics.Contracts;\nnamespace Fixture;\npublic static class MathOps {\n    [Pure] public static int Add(int left, int right) => left + right;\n    [Pure] public static int Subtract(int left, int right) => left - right;\n    [Pure] public static int Multiply(int left, int right) => left * right;\n    public static int Divide(int left, int right) => left / right;\n}\n",
            },
            "src/payload.py": {
                "before": "def parse_payload(payload: dict) -> dict:\n    return payload\n",
                "after": "def parse_payload(payload: dict, strict: bool) -> dict:\n    return payload\n",
            },
        }
    elif name == "cut":
        setup = {}
        before = []
        after = []
        for index in range(40):
            before.extend((f"def changed_{index:02d}(value: int) -> int:", "    return value + 1", ""))
            after.extend((f"def changed_{index:02d}(value: int, offset: int = 1) -> int:", "    return value + offset", ""))
        changed = {"src/many.py": {"before": "\n".join(before), "after": "\n".join(after)}}
    else:
        raise PerformanceError(f"unknown performance fixture: {name}")
    return setup, changed


def load_fixture_specs():
    data = json.loads(FIXTURE_SPEC_PATH.read_text(encoding="utf-8"))
    if data.get("schema_version") != 1 or not isinstance(data.get("fixtures"), list):
        raise PerformanceError(f"invalid fixture specification: {FIXTURE_SPEC_PATH}")
    specs = {}
    for spec in data["fixtures"]:
        name = spec.get("name")
        if not isinstance(name, str) or name in specs:
            raise PerformanceError("fixture names must be unique strings")
        setup, changed = fixture_inputs(name)
        actual_languages = sorted({language_for_path(path) for path in changed})
        expected_counts = {"clean": (0, 0), "small": (0, 1), "mixed": (1, 2), "cut": (40, 0)}
        shape_changes, advisories = expected_counts[name]
        if sorted(spec.get("languages", [])) != actual_languages:
            raise PerformanceError(f"fixture language metadata does not match {name} inputs")
        if spec.get("changed_files") != len(changed):
            raise PerformanceError(f"fixture file metadata does not match {name} inputs")
        if (spec.get("expected_shape_changes"), spec.get("expected_advisories")) != (shape_changes, advisories):
            raise PerformanceError(f"fixture behavior metadata does not match {name} inputs")
        if spec.get("cut_expected") != (name == "cut"):
            raise PerformanceError(f"fixture cut metadata does not match {name} inputs")
        specs[name] = spec
    if set(specs) != {"clean", "small", "mixed", "cut"}:
        raise PerformanceError("the performance fixtures must be clean, small, mixed, and cut")
    return specs


def language_for_path(path):
    extension = Path(path).suffix.lower()
    return {".cs": "csharp", ".go": "go", ".py": "python", ".rs": "rust", ".ts": "typescript"}.get(extension, "unknown")


def write_text(path, content):
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8", newline="\n") as stream:
        stream.write(content)


def git(cwd, *args, env=None):
    fixed_env = {
        **os.environ,
        "GIT_AUTHOR_NAME": "code-kb verification fixture",
        "GIT_AUTHOR_EMAIL": "fixture@example.invalid",
        "GIT_COMMITTER_NAME": "code-kb verification fixture",
        "GIT_COMMITTER_EMAIL": "fixture@example.invalid",
        "GIT_AUTHOR_DATE": "2000-01-01T00:00:00Z",
        "GIT_COMMITTER_DATE": "2000-01-01T00:00:00Z",
    }
    if env:
        fixed_env.update(env)
    done = subprocess.run(
        ["git", "-C", str(cwd), *args], capture_output=True, check=False, env=fixed_env
    )
    if done.returncode:
        stderr = done.stderr.decode("utf-8", errors="replace")
        raise PerformanceError(f"git {' '.join(args)} failed in {cwd}: {stderr.strip()}")
    return done.stdout


def content_hash(files):
    digest = hashlib.sha256()
    for relpath, content in sorted(files.items()):
        digest.update(relpath.encode("utf-8"))
        digest.update(b"\0")
        digest.update(content.encode("utf-8"))
        digest.update(b"\0")
    return digest.hexdigest()


def expected_fixture_files(name):
    spec = load_fixture_specs()[name]
    setup, changed = fixture_inputs(name)
    base_files = {**setup, **{path: pair["before"] for path, pair in changed.items()}}
    working_files = {**setup, **{path: pair["after"] for path, pair in changed.items()}}
    return spec, base_files, working_files


def inspect_fixture(name, root):
    root = Path(root)
    if not root.is_dir():
        raise PerformanceError(f"frozen fixture is missing: {root}")
    if (root / ".code-kb").exists():
        raise PerformanceError(f"frozen fixture contains an index: {root}")
    spec, base_files, working_files = expected_fixture_files(name)
    tracked_paths = sorted(git(root, "ls-tree", "--name-only", "-r", "HEAD").decode().splitlines())
    if tracked_paths != sorted(base_files):
        raise PerformanceError(f"frozen base file set differs for {name}: {root}")
    for relpath, expected in base_files.items():
        actual = git(root, "show", f"HEAD:{relpath}").decode("utf-8")
        if actual != expected:
            raise PerformanceError(f"frozen base content differs for {name}: {relpath}")
    for relpath, expected in working_files.items():
        path = root / relpath
        if not path.is_file() or path.read_text(encoding="utf-8") != expected:
            raise PerformanceError(f"frozen working content differs for {name}: {relpath}")
    actual_paths = sorted(
        path.relative_to(root).as_posix()
        for path in root.rglob("*")
        if path.is_file() and ".git" not in path.relative_to(root).parts
    )
    if actual_paths != sorted(working_files):
        raise PerformanceError(f"frozen working file set differs for {name}: {root}")
    changed_paths = sorted(git(root, "diff", "--name-only", "HEAD").decode().splitlines())
    expected_paths = sorted(set(base_files) & set(working_files) - {
        path for path in base_files if base_files[path] == working_files[path]
    })
    if changed_paths != expected_paths or len(changed_paths) != spec["changed_files"]:
        raise PerformanceError(f"fixture {name} changed files differ from the frozen specification")
    patch = git(root, "diff", "--binary", "HEAD")
    return {
        "name": name,
        "languages": sorted(spec["languages"]),
        "changed_files": len(changed_paths),
        "expected_shape_changes": spec["expected_shape_changes"],
        "expected_advisories": spec["expected_advisories"],
        "cut_expected": spec["cut_expected"],
        "base_commit": git(root, "rev-parse", "HEAD").decode().strip(),
        "base_tree": git(root, "rev-parse", "HEAD^{tree}").decode().strip(),
        "source_sha256": content_hash(base_files),
        "working_sha256": content_hash(working_files),
        "patch_sha256": hashlib.sha256(patch).hexdigest(),
        "patch_bytes": len(patch),
    }


def build_fixture(name, root):
    root = Path(root)
    if root.exists():
        raise PerformanceError(f"fixture destination already exists: {root}")
    _, base_files, working_files = expected_fixture_files(name)
    root.mkdir(parents=True)
    for relpath, content in base_files.items():
        write_text(root / relpath, content)
    git(root, "init", "--quiet", "--initial-branch=main")
    git(root, "add", "--all")
    git(root, "-c", "commit.gpgsign=false", "commit", "--quiet", "-m", "fixed base")
    for relpath, content in working_files.items():
        write_text(root / relpath, content)
    return inspect_fixture(name, root)


def file_sha256(path):
    digest = hashlib.sha256()
    with Path(path).open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def executable_version(binary):
    binary = Path(binary).resolve()
    if not binary.is_file() or not os.access(binary, os.X_OK):
        raise PerformanceError(f"executable not found: {binary}")
    done = subprocess.run([str(binary), "--version"], capture_output=True, text=True, timeout=30, check=False)
    if done.returncode:
        raise PerformanceError(f"cannot read version from {binary}: {done.stderr.strip()}")
    return done.stdout.strip()


def cpu_model():
    path = Path("/proc/cpuinfo")
    if not path.exists():
        return platform.processor() or "unknown"
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        if line.lower().startswith(("model name", "hardware", "processor name")) and ":" in line:
            return line.split(":", 1)[1].strip()
    return platform.processor() or "unknown"


def host_fingerprint():
    return {
        "system": platform.system(),
        "release": platform.release(),
        "machine": platform.machine(),
        "cpu_model": cpu_model(),
        "logical_cpus": os.cpu_count(),
        "python": sys.version.split()[0],
        "git": subprocess.run(["git", "--version"], capture_output=True, text=True, check=True).stdout.strip(),
    }


def write_json(path, value):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n", encoding="utf-8")


def freeze(code_kb, julie):
    code_kb = Path(code_kb).resolve()
    julie = Path(julie).resolve()
    code_kb_version = executable_version(code_kb)
    julie_version = executable_version(julie)
    code_kb_sha = file_sha256(code_kb)
    julie_sha = file_sha256(julie)
    if (code_kb_version, code_kb_sha) != (EXPECTED_CODE_KB_VERSION, EXPECTED_CODE_KB_SHA256):
        raise PerformanceError("the V0 freeze requires the pinned code-kb 3.1.0 binary")
    if (julie_version, julie_sha) != (EXPECTED_JULIE_VERSION, EXPECTED_JULIE_SHA256):
        raise PerformanceError("the V0 freeze requires the pinned Julie 3.14.0 binary")
    PRIVATE_DIR.mkdir(parents=True, exist_ok=True)
    FROZEN_DIR.mkdir(parents=True, exist_ok=True)
    fixture_records = []
    with tempfile.TemporaryDirectory(prefix="freeze-", dir=PRIVATE_DIR) as temporary:
        for name in load_fixture_specs():
            root = Path(temporary) / name
            fixture_records.append(build_fixture(name, root))
            private_root = FROZEN_DIR / name
            if private_root.exists():
                private_record = inspect_fixture(name, private_root)
                if fixture_records[-1] != private_record:
                    raise PerformanceError(f"existing private fixture differs: {private_root}")
            else:
                shutil.copytree(root, private_root)
                private_record = inspect_fixture(name, private_root)
                if fixture_records[-1] != private_record:
                    raise PerformanceError(f"materialized private fixture differs: {private_root}")
    record = {
        "schema_version": 1,
        "baseline": {
            "version": code_kb_version,
            "sha256": code_kb_sha,
            "source_commit": CODE_KB_SOURCE_COMMIT,
        },
        "julie": {"version": julie_version, "sha256": julie_sha, "extraction_level": "references"},
        "host": host_fingerprint(),
        "cold_runs_per_binary_fixture": FRESH_INDEX_RUNS,
        "warm_runs_per_binary_fixture": WARM_REPETITIONS,
        "outer_check_timeout_seconds": CHECK_TIMEOUT_SECONDS,
        "fixtures": fixture_records,
    }
    if BASELINE_PATH.exists():
        current = json.loads(BASELINE_PATH.read_text(encoding="utf-8"))
        if current != record:
            raise PerformanceError(f"refusing to replace frozen baseline: {BASELINE_PATH}")
    else:
        write_json(BASELINE_PATH, record)
    return record


def require_frozen_inputs(old_binary, julie):
    if not BASELINE_PATH.is_file():
        raise PerformanceError(f"missing frozen baseline; run freeze first: {BASELINE_PATH}")
    lock = json.loads(BASELINE_PATH.read_text(encoding="utf-8"))
    if lock.get("schema_version") != 1:
        raise PerformanceError("unsupported performance baseline schema")
    if host_fingerprint() != lock.get("host"):
        raise PerformanceError("host fingerprint differs from the frozen performance baseline")
    old_binary = Path(old_binary).resolve()
    julie = Path(julie).resolve()
    if executable_version(old_binary) != lock["baseline"]["version"] or file_sha256(old_binary) != lock["baseline"]["sha256"]:
        raise PerformanceError("old binary differs from the frozen code-kb 3.1.0 baseline")
    if executable_version(julie) != lock["julie"]["version"] or file_sha256(julie) != lock["julie"]["sha256"]:
        raise PerformanceError("Julie binary differs from the frozen 3.14.0 pin")
    expected = {record["name"]: record for record in lock["fixtures"]}
    if set(expected) != set(load_fixture_specs()):
        raise PerformanceError("frozen fixture set differs from the checked-in specification")
    with tempfile.TemporaryDirectory(prefix="verify-", dir=PRIVATE_DIR) as temporary:
        for name, record in expected.items():
            regenerated = build_fixture(name, Path(temporary) / name)
            materialized = inspect_fixture(name, FROZEN_DIR / name)
            if regenerated != record or materialized != record:
                raise PerformanceError(f"generated fixture differs from V0 freeze: {name}")
    return lock


def check_command(binary, root):
    return [str(Path(binary).resolve()), "check", "--root", str(Path(root).resolve()), "--base", "HEAD", "--json"]


def run_check(binary, root, julie):
    started = time.perf_counter()
    try:
        done = subprocess.run(
            check_command(binary, root),
            cwd=root,
            env={**os.environ, "CODE_KB_NO_TELEMETRY": "1", "JULIE_EXTRACT_BIN": str(Path(julie).resolve())},
            capture_output=True,
            timeout=CHECK_TIMEOUT_SECONDS,
            check=False,
        )
    except subprocess.TimeoutExpired as error:
        raise PerformanceError(f"check timed out after {CHECK_TIMEOUT_SECONDS}s: {Path(binary).name}") from error
    elapsed_ms = (time.perf_counter() - started) * 1000
    if done.returncode:
        stderr = done.stderr.decode("utf-8", errors="replace")
        raise PerformanceError(f"check failed with exit {done.returncode}: {stderr[-1200:]}")
    try:
        report = json.loads(done.stdout)
    except json.JSONDecodeError as error:
        raise PerformanceError(f"check did not return JSON: {error}") from error
    return {"elapsed_ms": elapsed_ms, **summarize_check(report, len(done.stdout))}


def numeric_unchecked_fields(value, path="$", result=None):
    if result is None:
        result = {}
    if isinstance(value, dict):
        for key, item in value.items():
            next_path = f"{path}.{key}"
            if "unchecked" in key.lower() and isinstance(item, (int, float)) and not isinstance(item, bool):
                result[next_path] = item
            numeric_unchecked_fields(item, next_path, result)
    elif isinstance(value, list):
        for index, item in enumerate(value):
            numeric_unchecked_fields(item, f"{path}[{index}]", result)
    return result


def summarize_check(report, output_bytes):
    if not isinstance(report, dict):
        raise PerformanceError("check JSON result must be an object")
    changes = report.get("changes", [])
    cuts = report.get("cuts", [])
    if not isinstance(changes, list) or not isinstance(cuts, list):
        raise PerformanceError("check JSON result has an unexpected changes or cuts shape")
    cut_counts = {"changed_symbols": 0}
    for cut in cuts:
        if not isinstance(cut, str):
            continue
        match = SYMBOL_LIMIT_CUT.search(cut) or TIME_LIMIT_CUT.search(cut)
        if match:
            checked, total = (int(value) for value in match.groups())
            cut_counts["changed_symbols"] += max(0, total - checked)
    return {
        "output_bytes": output_bytes,
        "files_changed": report.get("files_changed"),
        "changes_reported": len(changes),
        "cut_messages": cuts,
        "unchecked_counts": {**cut_counts, "numeric_fields": numeric_unchecked_fields(report)},
        "tests_found": report.get("tests_found", len(report.get("tests", []))),
        "tests_returned": len(report.get("tests", [])),
        "tests_without_command_found": report.get("tests_without_command_found", len(report.get("tests_without_command", []))),
        "tests_without_command_returned": len(report.get("tests_without_command", [])),
        "unresolved_sites": sum(change.get("unresolved", 0) for change in changes if isinstance(change, dict)),
    }


def paired_order(repetitions, seed):
    rng = random.Random(seed)
    result = []
    for _ in range(repetitions):
        result.append(["old", "candidate"] if rng.getrandbits(1) == 0 else ["candidate", "old"])
    return result


def nearest_rank(values, quantile):
    if not values:
        raise PerformanceError("cannot summarize an empty sample")
    ordered = sorted(values)
    rank = max(1, math.ceil(quantile * len(ordered)))
    return ordered[rank - 1]


def timing_summary(samples):
    values = [sample["elapsed_ms"] for sample in samples if sample.get("status") == "ok"]
    return {
        "count": len(values),
        "expected_count": len(samples),
        "median_ms": statistics.median(values) if values else None,
        "p95_ms": nearest_rank(values, 0.95) if values else None,
    }


def copy_fixture(name, parent, index):
    destination = Path(parent) / f"{name}-{index}"
    shutil.copytree(FROZEN_DIR / name, destination)
    inspect_fixture(name, destination)
    return destination


def memory_status(pid):
    status = Path(f"/proc/{pid}/status")
    if not status.is_file():
        raise PerformanceError("live serve RSS sampling requires Linux /proc/<pid>/status")
    values = {}
    for line in status.read_text(encoding="ascii", errors="replace").splitlines():
        if line.startswith(("VmRSS:", "VmHWM:")):
            parts = line.split()
            if len(parts) >= 2:
                values[parts[0][:-1]] = int(parts[1]) * 1024
    if "VmRSS" not in values or "VmHWM" not in values:
        raise PerformanceError(f"could not read live RSS for PID {pid}")
    return values["VmRSS"], values["VmHWM"]


def rpc_write(process, request):
    process.stdin.write(json.dumps(request, separators=(",", ":")).encode("utf-8") + b"\n")
    process.stdin.flush()


def rpc_read(process, request_id, timeout):
    selector = selectors.DefaultSelector()
    selector.register(process.stdout, selectors.EVENT_READ)
    buffer = b""
    deadline = time.monotonic() + timeout
    try:
        while time.monotonic() < deadline:
            events = selector.select(max(0, deadline - time.monotonic()))
            if not events:
                break
            chunk = os.read(process.stdout.fileno(), 65536)
            if not chunk:
                break
            buffer += chunk
            while b"\n" in buffer:
                line, buffer = buffer.split(b"\n", 1)
                try:
                    response = json.loads(line)
                except json.JSONDecodeError as error:
                    raise PerformanceError(f"MCP server wrote invalid JSON: {error}") from error
                if response.get("id") == request_id:
                    return response, len(line)
    finally:
        selector.close()
    raise PerformanceError(f"MCP request {request_id} timed out or the server exited")


def mcp_request(process, request_id, method, params):
    rpc_write(process, {"jsonrpc": "2.0", "id": request_id, "method": method, "params": params})
    return rpc_read(process, request_id, SERVE_TIMEOUT_SECONDS)


def run_live_serve(binary, root, julie):
    started = time.perf_counter()
    process = subprocess.Popen(
        [str(Path(binary).resolve()), "serve", "--root", str(Path(root).resolve())],
        cwd=root,
        env={**os.environ, "CODE_KB_NO_TELEMETRY": "1", "JULIE_EXTRACT_BIN": str(Path(julie).resolve())},
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
    )
    try:
        initialized, _ = mcp_request(
            process,
            1,
            "initialize",
            {"protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": {"name": "verification-performance", "version": "1"}},
        )
        if "error" in initialized:
            raise PerformanceError(f"MCP initialize failed: {initialized['error']}")
        rpc_write(process, {"jsonrpc": "2.0", "method": "notifications/initialized", "params": {}})
        first_retained = None
        request_times = []
        output_sizes = []
        for request_index in range(WARM_REPETITIONS):
            request_started = time.perf_counter()
            response, output_bytes = mcp_request(
                process,
                2 + request_index,
                "tools/call",
                {"name": "check_edit", "arguments": {"project_root": str(Path(root).resolve()), "base": "HEAD"}},
            )
            if "error" in response or response.get("result", {}).get("isError"):
                raise PerformanceError(f"MCP check_edit failed: {response.get('error') or response.get('result')}")
            request_times.append((time.perf_counter() - request_started) * 1000)
            output_sizes.append(output_bytes)
            if request_index == 0:
                time.sleep(0.05)
                first_retained, _ = memory_status(process.pid)
        time.sleep(0.05)
        retained, high_water = memory_status(process.pid)
        elapsed_ms = (time.perf_counter() - started) * 1000
        return {
            "elapsed_ms": elapsed_ms,
            "peak_rss_bytes": high_water,
            "retained_after_first_bytes": first_retained,
            "retained_after_repeats_bytes": retained,
            "retained_growth_bytes": retained - first_retained,
            "request_count": WARM_REPETITIONS,
            "request_elapsed_ms": request_times,
            "output_bytes": output_sizes,
        }
    finally:
        if process.stdin:
            process.stdin.close()
        if process.stdout:
            process.stdout.close()
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=5)


def run_gate(old_binary, candidate_binary, julie, output_dir):
    old_binary = Path(old_binary).resolve()
    candidate_binary = Path(candidate_binary).resolve()
    julie = Path(julie).resolve()
    lock = require_frozen_inputs(old_binary, julie)
    if not candidate_binary.is_file() or not os.access(candidate_binary, os.X_OK):
        raise PerformanceError(f"candidate executable not found: {candidate_binary}")
    candidate_sha = file_sha256(candidate_binary)
    if candidate_sha == lock["baseline"]["sha256"]:
        raise PerformanceError("candidate binary is identical to the frozen baseline")
    candidate_version = executable_version(candidate_binary)
    output_dir = Path(output_dir).resolve()
    output_dir.mkdir(parents=True, exist_ok=False)
    scratch_parent = PRIVATE_DIR / "scratch"
    scratch_parent.mkdir(parents=True, exist_ok=True)
    summary = {
        "schema_version": 1,
        "status": "running",
        "started_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="seconds"),
        "baseline_lock_sha256": file_sha256(BASELINE_PATH),
        "host": lock["host"],
        "julie": lock["julie"],
        "binaries": {
            "old": {"version": lock["baseline"]["version"], "sha256": lock["baseline"]["sha256"]},
            "candidate": {"version": candidate_version, "sha256": candidate_sha},
        },
        "timeouts_seconds": {"check": CHECK_TIMEOUT_SECONDS, "serve_request": SERVE_TIMEOUT_SECONDS},
        "fixtures": {},
        "failures": [],
    }
    binaries = {"old": old_binary, "candidate": candidate_binary}

    def checkpoint():
        summary["updated_utc"] = datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="seconds")
        write_json(output_dir / "results.json", summary)

    def attempt(fixture, phase, arm, function):
        try:
            result = {"status": "ok", **function()}
        except Exception as error:
            result = {"status": "error", "error": str(error)}
            summary["failures"].append({"fixture": fixture, "phase": phase, "arm": arm, "error": str(error)})
        return result

    checkpoint()
    with tempfile.TemporaryDirectory(prefix="run-", dir=scratch_parent) as temporary:
        for fixture_index, fixture_record in enumerate(lock["fixtures"]):
            name = fixture_record["name"]
            case_dir = Path(temporary) / name
            case_dir.mkdir()
            fixture_summary = {"cold": [], "warm": {"old": [], "candidate": []}, "warm_pair_order": [],
                               "warmup": {}, "serve": {"old": [], "candidate": []}, "serve_pair_order": []}
            summary["fixtures"][name] = fixture_summary
            for run_index, order in enumerate(paired_order(FRESH_INDEX_RUNS, 900 + fixture_index)):
                roots = {arm: copy_fixture(name, case_dir, run_index * 2 + index) for index, arm in enumerate(("old", "candidate"))}
                pair = {"run": run_index + 1, "order": order, "results": {}}
                fixture_summary["cold"].append(pair)
                for arm in order:
                    pair["results"][arm] = attempt(
                        name, f"cold-{run_index + 1}", arm,
                        lambda arm=arm: run_check(binaries[arm], roots[arm], julie),
                    )
                    checkpoint()
            warm_roots = {arm: copy_fixture(name, case_dir, 100 + index) for index, arm in enumerate(("old", "candidate"))}
            for arm in ("old", "candidate"):
                fixture_summary["warmup"][arm] = attempt(
                    name, "warmup", arm,
                    lambda arm=arm: run_check(binaries[arm], warm_roots[arm], julie),
                )
                checkpoint()
            for pair_index, order in enumerate(paired_order(WARM_REPETITIONS, 1900 + fixture_index)):
                fixture_summary["warm_pair_order"].append(order)
                for arm in order:
                    fixture_summary["warm"][arm].append(attempt(
                        name, f"warm-{pair_index + 1}", arm,
                        lambda arm=arm: run_check(binaries[arm], warm_roots[arm], julie),
                    ))
                    checkpoint()
            for run_index, order in enumerate(paired_order(FRESH_INDEX_RUNS, 2900 + fixture_index)):
                roots = {arm: copy_fixture(name, case_dir, 200 + run_index * 2 + index) for index, arm in enumerate(("old", "candidate"))}
                fixture_summary["serve_pair_order"].append(order)
                for arm in order:
                    fixture_summary["serve"][arm].append(attempt(
                        name, f"serve-{run_index + 1}", arm,
                        lambda arm=arm: run_live_serve(binaries[arm], roots[arm], julie),
                    ))
                    checkpoint()
            summary["fixtures"][name] = fixture_summary
            checkpoint()
    timing = {}
    memory = {}
    for name, fixture in summary["fixtures"].items():
        timing[name] = {}
        memory[name] = {}
        for arm in ("old", "candidate"):
            cold = [pair["results"][arm] for pair in fixture["cold"] if arm in pair["results"]]
            warm = fixture["warm"][arm]
            timing[name][arm] = {
                "cold_elapsed_ms": [sample["elapsed_ms"] for sample in cold if sample.get("status") == "ok"],
                "warm": timing_summary(warm),
                "warm_output_bytes": [sample["output_bytes"] for sample in warm if sample.get("status") == "ok"],
                "warm_unchecked_counts": [sample["unchecked_counts"] for sample in warm if sample.get("status") == "ok"],
            }
            memory[name][arm] = {
                "peak_rss_bytes": [sample["peak_rss_bytes"] for sample in fixture["serve"][arm] if sample.get("status") == "ok"],
                "retained_after_first_bytes": [sample["retained_after_first_bytes"] for sample in fixture["serve"][arm] if sample.get("status") == "ok"],
                "retained_after_repeats_bytes": [sample["retained_after_repeats_bytes"] for sample in fixture["serve"][arm] if sample.get("status") == "ok"],
                "retained_growth_bytes": [sample["retained_growth_bytes"] for sample in fixture["serve"][arm] if sample.get("status") == "ok"],
            }
            growth = memory[name][arm]["retained_growth_bytes"]
            peaks = memory[name][arm]["peak_rss_bytes"]
            retained = memory[name][arm]["retained_after_repeats_bytes"]
            memory[name][arm]["retained_growth_median_bytes"] = statistics.median(growth) if growth else None
            memory[name][arm]["peak_rss_median_bytes"] = statistics.median(peaks) if peaks else None
            memory[name][arm]["retained_after_repeats_median_bytes"] = statistics.median(retained) if retained else None
    comparisons = {}
    for name in timing:
        old_p95 = timing[name]["old"]["warm"]["p95_ms"]
        candidate_p95 = timing[name]["candidate"]["warm"]["p95_ms"]
        p95_delta = candidate_p95 - old_p95 if old_p95 is not None and candidate_p95 is not None else None
        retained_delta = None
        old_growth = memory[name]["old"]["retained_growth_median_bytes"]
        candidate_growth = memory[name]["candidate"]["retained_growth_median_bytes"]
        if old_growth is not None and candidate_growth is not None:
            retained_delta = candidate_growth - old_growth
        comparisons[name] = {
            "warm_p95_delta_ms": p95_delta,
            "warm_p95_investigate": p95_delta is not None and p95_delta > max(100, old_p95 * 0.2),
            "retained_growth_delta_bytes": retained_delta,
            "candidate_positive_retained_growth_runs": sum(value > 0 for value in memory[name]["candidate"]["retained_growth_bytes"]),
        }
    summary["summary"] = {"timing": timing, "live_serve_memory": memory, "comparison": comparisons}
    summary["status"] = "complete" if not summary["failures"] else "complete_with_errors"
    checkpoint()
    return summary


def main(argv=None):
    parser = argparse.ArgumentParser(description="Freeze or run the change-verification performance gate.")
    subparsers = parser.add_subparsers(dest="command", required=True)
    freeze_parser = subparsers.add_parser("freeze")
    freeze_parser.add_argument("--code-kb", default=str(REPO_ROOT / "target/verification/old/code-kb"))
    freeze_parser.add_argument("--julie", default=str(REPO_ROOT / ".tools/julie-extract"))
    run_parser = subparsers.add_parser("run")
    run_parser.add_argument("--old", default=str(REPO_ROOT / "target/verification/old/code-kb"))
    run_parser.add_argument("--candidate", required=True)
    run_parser.add_argument("--julie", default=str(REPO_ROOT / ".tools/julie-extract"))
    run_parser.add_argument("--out", required=True)
    args = parser.parse_args(argv)
    try:
        if args.command == "freeze":
            record = freeze(args.code_kb, args.julie)
            print(json.dumps({"baseline": record["baseline"], "julie": record["julie"],
                              "fixtures": record["fixtures"], "host": record["host"]}, indent=2))
        else:
            record = run_gate(args.old, args.candidate, args.julie, args.out)
            print(json.dumps(record["summary"], indent=2))
            if record["failures"]:
                return 1
    except (OSError, subprocess.SubprocessError, PerformanceError, json.JSONDecodeError) as error:
        print(f"verification_performance: {error}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
