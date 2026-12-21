from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import sqlite3
import subprocess
import sys
from pathlib import Path
from typing import Any

REPO = Path(__file__).resolve().parents[3]
CASE = REPO / "evals/edit-2026-10-27/corrected-cases/nodatime"
PIN = "649ce5a1c8ddf439eaed7b3bf9157882363cb937"
PUBLIC_FILTER = "FullyQualifiedName~LocalDateTest|FullyQualifiedName~LocalDateTimeTest"
CONTRACT_FILTER = "FullyQualifiedName~CalendarNeutralComparisonContractTest"
PURITY_FILTER = "FullyQualifiedName~NodaTime.Test.Annotations.PurityTest.AllPublicStructMethodsArePure"
TASK_HASHES = {
    "case_tree_sha256": "80ac1e39e6333f5e2723371b800d1c852510e14966b870c4fbdd62ed244e00df",
    "case_json_sha256": "c36c5556e7510f4a64b571952bcf89c295b13e73907b6cf3391705ff4254c7ed",
    "request_sha256": "3e517864268aa4954b1b519ecd26b50143b9f3033491a71084c311afce4b50af",
    "reference_patch_sha256": "14b7a9bdd6a1fd0ee6a025f8ed860e7d0202c6fba098d8cadc85897514918be3",
    "contract_test_sha256": "1c281a6a669808ecb5fbeebc8c612fd4657a23358031e294b5cb7cead61516cf",
}
EXEMPT_PURITY_NAMES = {"CompareTo", "Equals", "GetHashCode", "ToString"}


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def run(argv: list[str], cwd: Path | None = None, env: dict[str, str] | None = None, timeout: int = 600) -> subprocess.CompletedProcess[str]:
    return subprocess.run(argv, cwd=cwd, env=env, capture_output=True, text=True, timeout=timeout, check=False)


def save_result(prefix: Path, argv: list[str], cwd: Path | None, result: subprocess.CompletedProcess[str], extra: dict[str, Any] | None = None) -> None:
    prefix.parent.mkdir(parents=True, exist_ok=True)
    prefix.with_suffix(".stdout.txt").write_text(result.stdout)
    prefix.with_suffix(".stderr.txt").write_text(result.stderr)
    metadata = {
        "argv": argv,
        "cwd": str(cwd) if cwd else None,
        "exit_status": result.returncode,
        **(extra or {}),
    }
    prefix.with_suffix(".json").write_text(json.dumps(metadata, indent=2, sort_keys=True) + "\n")


def git(source: Path, *args: str) -> str:
    result = run(["git", "-C", str(source), *args], timeout=120)
    if result.returncode:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout.strip()


def clone_pin(source: Path, dest: Path) -> None:
    result = run(["git", "clone", "--quiet", "--no-hardlinks", "--no-checkout", str(source), str(dest)], timeout=120)
    if result.returncode:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    result = run(["git", "-C", str(dest), "checkout", "--quiet", "--detach", PIN], timeout=120)
    if result.returncode:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())


def apply_reference(dest: Path, patch: Path) -> None:
    result = run(["git", "-C", str(dest), "apply", str(patch)], timeout=120)
    if result.returncode:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())


def remove_pure_marker(path: Path, signature: bytes) -> None:
    source = path.read_bytes()
    newline = b"\r\n" if b"\r\n" in source else b"\n"
    target = b"    [Pure]" + newline + b"    " + signature
    updated, count = re.subn(re.escape(target), b"    " + signature, source)
    if count != 1:
        raise RuntimeError(f"expected one marker above {signature.decode()} in {path}; found {count}")
    path.write_bytes(updated)


def make_engine_tree(source: Path, out: Path, variant: str, patch: Path) -> Path:
    dest = out / "engine" / variant
    clone_pin(source, dest)
    if variant in {"missing-pure", "conforming"}:
        apply_reference(dest, patch)
    if variant == "missing-pure":
        remove_pure_marker(dest / "src/NodaTime/LocalDate.cs", b"public int CompareToIgnoringCalendar(LocalDate other)")
        remove_pure_marker(dest / "src/NodaTime/LocalDateTime.cs", b"public int CompareToIgnoringCalendar(LocalDateTime other)")
    if variant == "formatting":
        path = dest / "src/NodaTime/LocalDate.cs"
        source_bytes = path.read_bytes()
        newline = b"\r\n" if b"\r\n" in source_bytes else b"\n"
        old = b"public override int GetHashCode() => yearMonthDayCalendar.GetHashCode()"
        new = b"public override int GetHashCode() =>" + newline + b"        yearMonthDayCalendar.GetHashCode()"
        if source_bytes.count(old) != 1:
            raise RuntimeError(f"formatting control target did not match once in {path}")
        path.write_bytes(source_bytes.replace(old, new))
    return dest


def run_engine(binary: Path, extractor: Path, out: Path, variants: dict[str, Path]) -> dict[str, Any]:
    env = {**os.environ, "CODE_KB_NO_TELEMETRY": "1", "JULIE_EXTRACT_BIN": str(extractor)}
    results: dict[str, Any] = {}
    for name, root in variants.items():
        results[name] = {}
        for label, extra in (("check-text", []), ("check-json", ["--json"])):
            argv = [str(binary), "check", "--base", "HEAD", "--root", str(root), *extra]
            result = run(argv, env=env)
            save_result(out / "logs" / name / label, argv, None, result)
            results[name][label] = result.returncode
        if name != "baseline":
            argv = [str(binary), "blast-radius", "--root", str(root)]
            result = run(argv, env=env)
            save_result(out / "logs" / name / "blast-radius", argv, None, result)
            results[name]["blast-radius"] = result.returncode
        results[name]["mcp"] = run_mcp(binary, extractor, out, name, root, env)
    return results


def run_mcp(binary: Path, extractor: Path, out: Path, name: str, root: Path, env: dict[str, str]) -> int:
    requests = [
        {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": {"name": "nodatime-replay", "version": "1"}}},
        {"jsonrpc": "2.0", "method": "notifications/initialized"},
        {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
        {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "check_edit", "arguments": {"project_root": str(root), "base": "HEAD"}}},
        {"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "blast_radius", "arguments": {"project_root": str(root)}}},
    ]
    argv = [str(binary), "serve", "--root", str(root)]
    result = subprocess.run(argv, input="\n".join(json.dumps(request) for request in requests) + "\n", capture_output=True, text=True, env=env, timeout=180, check=False)
    prefix = out / "logs" / name / "mcp"
    save_result(prefix, argv, None, result)
    if result.returncode:
        return result.returncode
    responses = [json.loads(line) for line in result.stdout.splitlines() if line.strip()]
    if len(responses) != 4:
        raise RuntimeError(f"{name} MCP returned {len(responses)} responses; expected initialize, list, and two tool calls")
    tools = responses[1].get("result", {}).get("tools", [])
    check_tool = next((tool for tool in tools if tool.get("name") == "check_edit"), None)
    if check_tool is None or "project_root" not in check_tool.get("inputSchema", {}).get("required", []):
        raise RuntimeError("MCP tools/list did not expose required project_root on check_edit")
    return result.returncode


def marker_counts(db_path: Path) -> dict[str, Any]:
    conn = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    conn.row_factory = sqlite3.Row
    counts: dict[str, Any] = {}
    for type_name in ("LocalDate", "LocalDateTime"):
        rows = conn.execute(
            "SELECT s.symbol_id, s.name, s.signature, s.visibility, s.start_line "
            "FROM symbols s WHERE s.path = ? AND s.name = ? AND s.kind = 'struct'",
            (f"src/NodaTime/{type_name}.cs", type_name),
        ).fetchall()
        if len(rows) != 1:
            raise RuntimeError(f"expected one indexed {type_name} struct; found {len(rows)}")
        parent_id = rows[0]["symbol_id"]
        methods = conn.execute(
            "SELECT s.symbol_id, s.name, s.signature, s.visibility, s.start_line, "
            "EXISTS(SELECT 1 FROM symbol_annotations a WHERE a.symbol_id = s.symbol_id AND a.annotation_key = 'pure') AS pure "
            "FROM symbols s WHERE s.parent_symbol_id = ? AND s.kind = 'method' ORDER BY s.start_line",
            (parent_id,),
        ).fetchall()
        grouped: dict[str, dict[str, int]] = {}
        public_int: list[dict[str, Any]] = []
        public_annotations: dict[str, int] = {}
        for row in methods:
            prefix = (row["signature"] or "").split("(", 1)[0]
            is_static = bool(re.search(r"\bstatic\b", prefix))
            modifier = "static" if is_static else "instance"
            group = f"{row['visibility']}_{modifier}"
            entry = grouped.setdefault(group, {"methods": 0, "pure": 0})
            entry["methods"] += 1
            entry["pure"] += int(row["pure"])
            if row["visibility"] == "public":
                if row["pure"]:
                    public_annotations["pure"] = public_annotations.get("pure", 0) + 1
                if re.search(r"\bint\s+\w+\s*$", prefix):
                    public_int.append({"name": row["name"], "signature": row["signature"], "pure": bool(row["pure"]), "static": is_static, "start_line": row["start_line"]})
        public_instance = grouped.get("public_instance", {"methods": 0, "pure": 0})
        public_instance_non_exempt = [
            row for row in methods
            if row["visibility"] == "public"
            and not re.search(r"\bstatic\b", (row["signature"] or "").split("(", 1)[0])
            and row["name"] not in EXEMPT_PURITY_NAMES
        ]
        counts[type_name] = {
            "direct_methods": len(methods),
            "direct_pure": sum(int(row["pure"]) for row in methods),
            "visibility_and_receiver": grouped,
            "public_methods_including_static": grouped.get("public_instance", {"methods": 0, "pure": 0})["methods"] + grouped.get("public_static", {"methods": 0, "pure": 0})["methods"],
            "public_pure": grouped.get("public_instance", {"methods": 0, "pure": 0})["pure"] + grouped.get("public_static", {"methods": 0, "pure": 0})["pure"],
            "public_int_return_methods": public_int,
            "public_instance_after_exact_purity_test_exempt_names": {
                "methods": len(public_instance_non_exempt),
                "pure": sum(int(row["pure"]) for row in public_instance_non_exempt),
                "removed_names": sorted(EXEMPT_PURITY_NAMES),
            },
            "public_annotation_keys": public_annotations,
        }
    conn.close()
    return counts


def run_tests(source: Path, patch: Path, out: Path, dotnet: str, nuget_packages: Path) -> dict[str, Any]:
    test_root = out / "tests"
    test_root.mkdir(parents=True)
    env = {
        **os.environ,
        "DOTNET_CLI_HOME": str(out / "dotnet-home"),
        "DOTNET_CLI_TELEMETRY_OPTOUT": "1",
        "DOTNET_NOLOGO": "1",
        "NUGET_PACKAGES": str(nuget_packages),
    }
    outcomes: dict[str, Any] = {}
    hidden = CASE / "checks/CalendarNeutralComparisonContractTest.cs"
    for variant in ("baseline", "missing-pure", "conforming"):
        root = test_root / variant
        clone_pin(source, root)
        if variant in {"missing-pure", "conforming"}:
            apply_reference(root, patch)
        if variant == "missing-pure":
            remove_pure_marker(root / "src/NodaTime/LocalDate.cs", b"public int CompareToIgnoringCalendar(LocalDate other)")
            remove_pure_marker(root / "src/NodaTime/LocalDateTime.cs", b"public int CompareToIgnoringCalendar(LocalDateTime other)")
        hidden_path = root / "src/NodaTime.Test/CalendarNeutralComparisonContractTest.cs"
        shutil.copyfile(hidden, hidden_path)
        outcomes[variant] = {}
        selectors = [("contract", CONTRACT_FILTER, 1 if variant == "baseline" else 0)]
        if variant == "baseline":
            label, selector, expected = selectors[0]
            outcomes[variant][label] = run_test(dotnet, root, out, env, variant, label, selector, expected)
            hidden_path.unlink()
            selectors = [("public", PUBLIC_FILTER, 0), ("purity", PURITY_FILTER, 0)]
        else:
            selectors.extend([("public", PUBLIC_FILTER, 0), ("purity", PURITY_FILTER, 1 if variant == "missing-pure" else 0)])
        for label, selector, expected in selectors:
            result = run_test(dotnet, root, out, env, variant, label, selector, expected)
            outcomes[variant][label] = result
    return outcomes


def run_test(dotnet: str, root: Path, out: Path, env: dict[str, str], variant: str, label: str, selector: str, expected_status: int) -> dict[str, Any]:
    result_dir = out / "results" / variant / label
    argv = [dotnet, "test", "src/NodaTime.Test/NodaTime.Test.csproj", "--framework", "net10.0", "--filter", selector, "--results-directory", str(result_dir), "--logger", "console;verbosity=normal", "-p:PublicSign=true"]
    result = run(argv, cwd=root, env=env, timeout=600)
    save_result(out / "logs" / "tests" / variant / label, argv, root, result, {"expected_exit_status": expected_status})
    observed = {"exit_status": result.returncode, "expected_exit_status": expected_status, "passed": result.returncode == expected_status}
    if not observed["passed"]:
        print(f"unexpected exit for {variant}/{label}: {result.returncode}; expected {expected_status}", file=sys.stderr)
    return observed


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--code-kb", type=Path, required=True)
    parser.add_argument("--extractor", type=Path, default=Path(os.environ.get("JULIE_EXTRACT_BIN", "")))
    parser.add_argument("--dotnet", default="dotnet")
    parser.add_argument("--nuget-packages", type=Path, default=Path.home() / ".nuget/packages")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    source = args.source.resolve()
    binary = args.code_kb.resolve()
    extractor = args.extractor.resolve()
    out = args.out.resolve()
    patch = CASE / "reference.patch"
    if not source.is_dir() or not binary.is_file() or not extractor.is_file():
        parser.error("source, code-kb, and extractor must name existing paths")
    if git(source, "rev-parse", "HEAD") != PIN:
        parser.error(f"source must be pinned at {PIN}")
    if git(source, "status", "--porcelain"):
        parser.error("source checkout must be clean")
    if out.exists():
        parser.error("output directory already exists; choose a fresh path to preserve earlier runs")
    actual_hashes = {
        "case_json_sha256": sha256(CASE / "case.json"),
        "request_sha256": sha256(CASE / "request.md"),
        "reference_patch_sha256": sha256(patch),
        "contract_test_sha256": sha256(CASE / "checks/CalendarNeutralComparisonContractTest.cs"),
    }
    for key, value in actual_hashes.items():
        if value != TASK_HASHES[key]:
            parser.error(f"frozen task input {key} changed: {value}")
    out.mkdir(parents=True)
    variants = {name: make_engine_tree(source, out, name, patch) for name in ("baseline", "missing-pure", "conforming", "formatting")}
    engine = run_engine(binary, extractor, out, variants)
    peers = marker_counts(variants["baseline"] / ".code-kb/artifact.db")
    (out / "peer-counts.json").write_text(json.dumps(peers, indent=2, sort_keys=True) + "\n")
    tests = run_tests(source, patch, out, args.dotnet, args.nuget_packages.resolve())
    metadata = {
        "source": str(source),
        "source_commit": PIN,
        "source_status": git(source, "status", "--short", "--branch"),
        "code_kb": str(binary),
        "code_kb_sha256": sha256(binary),
        "code_kb_version": run([str(binary), "--version"]).stdout.strip(),
        "extractor": str(extractor),
        "extractor_sha256": sha256(extractor),
        "extractor_version": run([str(extractor), "--version"]).stdout.strip(),
        "frozen_task_inputs": actual_hashes,
        "engine_exit_status": engine,
        "tests": tests,
        "all_expected_statuses_observed": all(v == 0 for scenario in engine.values() for v in scenario.values()) and all(item["passed"] for scenario in tests.values() for item in scenario.values()),
    }
    (out / "run.json").write_text(json.dumps(metadata, indent=2, sort_keys=True) + "\n")
    print(json.dumps({"run": str(out), "metadata": metadata}, indent=2, sort_keys=True))
    return 0 if metadata["all_expected_statuses_observed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
