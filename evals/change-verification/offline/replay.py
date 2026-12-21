from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path
from typing import Any


REPO = Path(__file__).resolve().parents[3]
PRIVATE = REPO / "target" / "verification" / "offline"
CASES = PRIVATE / "cases"
RESULTS = PRIVATE / "results"
PINNED_EXTRACTOR = REPO / ".tools" / "julie-extract"
BASELINE_BINARY = REPO / "target" / "verification" / "old" / "code-kb"
INPUT_HASHES = REPO / "evals" / "change-verification" / "offline" / "input.sha256"


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def verify_inputs() -> list[dict[str, Any]]:
    expected_hashes: dict[str, str] = {}
    for line in INPUT_HASHES.read_text(encoding="utf-8").splitlines():
        digest, rel = line.split("  ", 1)
        expected_hashes[rel] = digest
    found_paths = {
        path.relative_to(PRIVATE).as_posix(): path
        for path in PRIVATE.rglob("*")
        if path.is_file() and "results" not in path.relative_to(PRIVATE).parts
    }
    if set(found_paths) != set(expected_hashes):
        missing = sorted(set(expected_hashes) - set(found_paths))
        added = sorted(set(found_paths) - set(expected_hashes))
        raise RuntimeError(f"private input set changed: missing={len(missing)} added={len(added)}")
    changed = [rel for rel, digest in expected_hashes.items() if sha256(found_paths[rel]) != digest]
    if changed:
        raise RuntimeError(f"private input hash mismatch ({len(changed)} files)")
    cases = json.loads((PRIVATE / "expected.json").read_text(encoding="utf-8"))
    if len(cases) != 24:
        raise RuntimeError("private fault set does not contain 24 cases")
    counts = {family: sum(row["family"] == family for row in cases) for family in ("marker_removed", "missing_convention", "registration_removed")}
    if counts != {"marker_removed": 8, "missing_convention": 8, "registration_removed": 8}:
        raise RuntimeError("private fault family balance changed")
    return cases


def subprocess_result(command: list[str], cwd: Path, env: dict[str, str], timeout: int = 120) -> dict[str, Any]:
    try:
        completed = subprocess.run(command, cwd=cwd, env=env, text=True, capture_output=True, timeout=timeout)
        return {
            "command": command,
            "exit_code": completed.returncode,
            "stdout": completed.stdout,
            "stderr": completed.stderr,
            "timed_out": False,
        }
    except subprocess.TimeoutExpired as error:
        stdout = error.stdout.decode(errors="replace") if isinstance(error.stdout, bytes) else error.stdout or ""
        stderr = error.stderr.decode(errors="replace") if isinstance(error.stderr, bytes) else error.stderr or ""
        return {"command": command, "exit_code": 124, "stdout": stdout, "stderr": stderr, "timed_out": True}


def runtime_environment(extra: dict[str, str] | None = None) -> dict[str, str]:
    env = os.environ.copy()
    env.update({
        "CODE_KB_NO_TELEMETRY": "1",
        "JULIE_EXTRACT_BIN": str(PINNED_EXTRACTOR),
        "DOTNET_CLI_TELEMETRY_OPTOUT": "1",
        "DOTNET_SKIP_FIRST_TIME_EXPERIENCE": "1",
        "DOTNET_NOLOGO": "1",
        "NUGET_XMLDOC_MODE": "skip",
        "ECJ_JAR": str(PRIVATE / "toolchain" / "ecj-3.38.0.jar"),
    })
    env["PATH"] = str(PRIVATE / "toolchain" / "bin") + os.pathsep + env.get("PATH", "")
    env.update(extra or {})
    if "test_class" in (extra or {}):
        env["TEST_CLASS"] = (extra or {})["test_class"]
    if "JUNIT4_JAR" not in env:
        env["JUNIT4_JAR"] = str(Path.home() / ".m2/repository/junit/junit/4.13.2/junit-4.13.2.jar")
    if "HAMCREST_CORE_JAR" not in env:
        env["HAMCREST_CORE_JAR"] = str(Path.home() / ".m2/repository/org/hamcrest/hamcrest-core/1.3/hamcrest-core-1.3.jar")
    return env


def init_repo(root: Path) -> dict[str, Any]:
    init = subprocess.run(["git", "init", "-q", str(root)], text=True, capture_output=True)
    if init.returncode:
        raise RuntimeError("could not create temporary Git repository")
    add = subprocess.run(["git", "add", "--all"], cwd=root, text=True, capture_output=True)
    if add.returncode:
        raise RuntimeError("could not stage temporary base")
    commit = subprocess.run(
        ["git", "-c", "user.name=Offline Replay", "-c", "user.email=offline@example.invalid", "commit", "-qm", "clean base"],
        cwd=root,
        text=True,
        capture_output=True,
    )
    if commit.returncode:
        raise RuntimeError("could not commit temporary base")
    return {"git_init": "ok", "base_commit": "clean base"}


def run_test(root: Path, row: dict[str, Any]) -> dict[str, Any]:
    env = runtime_environment(row.get("runner_env"))
    return subprocess_result(row["runner"], root, env)


def run_check(root: Path, binary: Path, fail_on_proven: bool = False) -> dict[str, Any]:
    command = [str(binary), "check", "--base", "HEAD", "--root", str(root), "--json"]
    if fail_on_proven:
        command.append("--fail-on-proven")
    return subprocess_result(command, root, runtime_environment())


def repair_route_control_test(root: Path, row: dict[str, Any], variant: str) -> dict[str, str] | None:
    if variant != "valid-02" or row["family"] != "registration_removed":
        return None
    test_path = root / row["test_path"]
    source = test_path.read_text(encoding="utf-8")
    if row["language"] == "csharp":
        old, new = "HttpStatusCode.NotFound", "HttpStatusCode.MethodNotAllowed"
    else:
        old, new = "http.StatusNotFound", "http.StatusMethodNotAllowed"
    if source.count(old) != 1:
        raise RuntimeError("route-control status repair did not match exactly once")
    test_path.write_text(source.replace(old, new), encoding="utf-8")
    return {"kind": "effective status for retained sibling method", "from": "404", "to": "405"}


def materialize(base: Path, destination: Path) -> None:
    shutil.copytree(base, destination)
    init_repo(destination)


def apply_patch(root: Path, patch_path: Path) -> dict[str, Any]:
    return subprocess_result(["git", "apply", str(patch_path)], root, runtime_environment())


def run_case(row: dict[str, Any], binary: Path, capture_base: bool) -> list[dict[str, Any]]:
    case_dir = CASES / row["case_id"]
    records: list[dict[str, Any]] = []
    if capture_base:
        with tempfile.TemporaryDirectory(prefix="ck-offline-base-") as temp:
            root = Path(temp) / "project"
            materialize(case_dir / "base", root)
            test = run_test(root, row)
            check = run_check(root, binary)
            records.append({"case_id": row["case_id"], "family": row["family"], "variant": "base", "test": test, "check": check})
    for variant in ("fault", "valid-01", "valid-02"):
        with tempfile.TemporaryDirectory(prefix="ck-offline-case-") as temp:
            root = Path(temp) / "project"
            materialize(case_dir / "base", root)
            applied = apply_patch(root, case_dir / f"{variant}.patch")
            check = run_check(root, binary)
            harness_adjustment = repair_route_control_test(root, row, variant)
            test = run_test(root, row)
            records.append({
                "case_id": row["case_id"],
                "family": row["family"],
                "variant": variant,
                "apply": applied,
                "test": test,
                "check": check,
                "test_harness_adjustment": harness_adjustment,
                "expected_subject": row["expected_subject"],
                "changed_source_path": row["changed_source_path"],
                "test_path": row["test_path"],
                "test_name": row["test_name"],
                "acceptable_evidence": row["acceptable_evidence"],
            })
    return records


def run_supplemental(binary: Path, cases: list[dict[str, Any]]) -> list[dict[str, Any]]:
    case_by_id = {row["case_id"]: row for row in cases}
    supplemental = json.loads((PRIVATE / "supplemental" / "expected.json").read_text(encoding="utf-8"))
    records: list[dict[str, Any]] = []
    for row in supplemental:
        base_row = case_by_id[row["base_case"]]
        with tempfile.TemporaryDirectory(prefix="ck-offline-supplemental-") as temp:
            root = Path(temp) / "project"
            materialize(CASES / row["base_case"] / "base", root)
            applied = apply_patch(root, PRIVATE / "supplemental" / row["patch"])
            check = run_check(root, binary)
            test = run_test(root, base_row)
            records.append({
                "case_id": row["supplement_id"],
                "family": row["family"],
                "variant": "supplemental",
                "apply": applied,
                "test": test,
                "check": check,
            })
    return records


def run_guard(binary: Path) -> list[dict[str, Any]]:
    expected = json.loads((PRIVATE / "guard.expected.json").read_text(encoding="utf-8"))
    records: list[dict[str, Any]] = []
    for variant in ("base", "fault"):
        with tempfile.TemporaryDirectory(prefix="ck-offline-guard-") as temp:
            root = Path(temp) / "project"
            materialize(PRIVATE / "guard" / "base", root)
            if variant == "fault":
                applied = apply_patch(root, PRIVATE / "guard.patch")
                test = run_test(root, expected)
            else:
                applied = None
                test = run_test(root, expected)
            check = run_check(root, binary)
            stop = run_check(root, binary, fail_on_proven=True) if variant == "fault" else None
            records.append({"case_id": "guard", "variant": variant, "apply": applied, "test": test, "check": check, "fail_on_proven": stop})
    return records


def write_jsonl(path: Path, records: list[dict[str, Any]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8") as output:
        for record in records:
            output.write(json.dumps(record, sort_keys=True) + "\n")


def summary(records: list[dict[str, Any]]) -> dict[str, Any]:
    variants = [row for row in records if row.get("case_id") != "guard" and row.get("variant") in {"fault", "valid-01", "valid-02"}]
    bases = [row for row in records if row.get("case_id") != "guard" and row.get("variant") == "base"]
    guards = [row for row in records if row.get("case_id") == "guard"]
    supplemental = [row for row in records if row.get("variant") == "supplemental"]
    return {
        "fault_patch_count": sum(row["variant"] == "fault" for row in variants),
        "valid_patch_count": sum(row["variant"].startswith("valid-") for row in variants),
        "base_test_pass_count": sum(row["test"]["exit_code"] == 0 for row in bases),
        "fault_test_failure_count": sum(row["variant"] == "fault" and row["test"]["exit_code"] != 0 for row in variants),
        "valid_test_pass_count": sum(row["variant"].startswith("valid-") and row["test"]["exit_code"] == 0 for row in variants),
        "all_patch_applications_succeeded": all(row.get("apply", {}).get("exit_code", 0) == 0 for row in variants),
        "guard_base_passed": any(row["variant"] == "base" and row["test"]["exit_code"] == 0 for row in guards),
        "guard_fault_failed": any(row["variant"] == "fault" and row["test"]["exit_code"] != 0 for row in guards),
        "supplemental_body_control_count": len(supplemental),
        "supplemental_body_test_pass_count": sum(row["test"]["exit_code"] == 0 for row in supplemental),
        "supplemental_patch_applications_succeeded": all(row.get("apply", {}).get("exit_code", 0) == 0 for row in supplemental),
    }


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("phase", choices=("baseline", "candidate"))
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--label", default="candidate")
    args = parser.parse_args()
    cases = verify_inputs()
    binary = (args.binary or BASELINE_BINARY).resolve()
    if not binary.is_file():
        raise SystemExit(f"CLI binary missing: {binary}")
    if args.phase == "baseline" and binary != BASELINE_BINARY.resolve():
        raise SystemExit("baseline phase is pinned to target/verification/old/code-kb")
    if not PINNED_EXTRACTOR.is_file():
        raise SystemExit("pinned julie-extract binary is missing")
    rows = [record for case in cases for record in run_case(case, binary, True)]
    rows.extend(run_supplemental(binary, cases))
    rows.extend(run_guard(binary))
    label = "baseline" if args.phase == "baseline" else args.label
    out = RESULTS / f"{label}.jsonl"
    write_jsonl(out, rows)
    summary_path = RESULTS / f"{label}.summary.json"
    summary_path.write_text(json.dumps(summary(rows), indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print(json.dumps({"label": label, "records": len(rows), "summary_path": str(summary_path.relative_to(REPO))}, sort_keys=True))


if __name__ == "__main__":
    main()
