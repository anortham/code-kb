from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import sqlite3
import subprocess
import sys
from pathlib import Path


ROOT = Path(__file__).resolve().parents[3]
ARTIFACT = ROOT / "evals/change-verification/coverage.json"
JULIE_ROOT: Path | None = None
JULIE = ROOT / ".tools" / ("julie-extract.exe" if os.name == "nt" else "julie-extract")
CODE_KB = Path(os.environ.get("CODE_KB_BIN", ROOT / "target/verification/final/code-kb")).resolve()
STAGE = ROOT / "target/verification/coverage/route-stage"
SOURCE = STAGE / "fixture-source"
FACTS = STAGE / "fixture-facts.db"
CASES = ROOT / "target/verification/coverage/route-cases"
OTHER_RUNTIME_CLASSES = {
    "server_resource_or_conventional_registration",
    "server_route_without_verb_template_pair",
}


def command(argv: list[str], cwd: Path, check: bool = True) -> subprocess.CompletedProcess[str]:
    result = subprocess.run(
        argv,
        cwd=cwd,
        env={**os.environ, "JULIE_EXTRACT_BIN": str(JULIE), "CODE_KB_NO_TELEMETRY": "1"},
        capture_output=True,
        text=True,
        check=False,
    )
    if check and result.returncode:
        raise RuntimeError(f"{argv}: {result.returncode}\n{result.stdout}\n{result.stderr}")
    return result


def ensure_stage() -> None:
    sys.path.insert(0, str(ROOT / "scripts"))
    import verification_coverage as coverage

    if STAGE.exists():
        shutil.rmtree(STAGE)
    STAGE.mkdir(parents=True, exist_ok=True)
    language_report = coverage.run_json([str(JULIE), "languages", "--json"])
    language_ids = {row["language"] for row in language_report["languages"]["languages"]}
    inputs = coverage.fixture_inputs(JULIE_ROOT, language_ids)
    _, db = coverage.stage_and_extract(JULIE, inputs, STAGE)
    if db != FACTS:
        raise RuntimeError(f"unexpected staged fact database: {db}")


def metadata(row: sqlite3.Row) -> dict:
    try:
        value = json.loads(row["metadata_json"] or "{}")
        return value if isinstance(value, dict) else {}
    except json.JSONDecodeError:
        return {}


def route_value(meta: dict) -> str:
    for key in ("effective_route_template", "route_template", "normalized_route_template"):
        value = meta.get(key)
        if isinstance(value, str) and value.strip():
            return value.strip()
    return ""


def route_annotations(connection: sqlite3.Connection, row: sqlite3.Row, verb: str) -> list[sqlite3.Row]:
    symbol_id = row["containing_symbol_id"]
    if not symbol_id:
        return []
    annotations = list(
        connection.execute(
            "SELECT annotation_key, annotation, raw_text FROM symbol_annotations WHERE symbol_id = ?",
            (symbol_id,),
        )
    )
    verb = verb.lower()
    selected = []
    for annotation in annotations:
        key = annotation["annotation_key"].lower()
        tail = key.rsplit(".", 1)[-1]
        if tail in {verb, f"http{verb}", f"{verb}mapping", "route", "requestmapping"}:
            selected.append(annotation)
    return selected


def annotation_line(source: str, annotations: list[sqlite3.Row], start_line: int) -> int | None:
    lines = source.splitlines()
    candidates = []
    for annotation in annotations:
        raw_text = annotation["raw_text"] or annotation["annotation"] or annotation["annotation_key"]
        for index, line in enumerate(lines):
            if raw_text not in line:
                continue
            stripped = line.strip()
            if stripped.startswith(("@", "#[", "[", "<", "#*")):
                candidates.append((abs(index + 1 - start_line), index + 1))
    return min(candidates)[1] if candidates else None


def replace_lines(source: str, first: int, last: int, replacement: str = "") -> str:
    lines = source.splitlines(keepends=True)
    last = min(last, len(lines))
    if first < 1 or last > len(lines) or first > last:
        raise ValueError(f"invalid line span {first}-{last} for {len(lines)} lines")
    lines[first - 1 : last] = [replacement] if replacement else []
    return "".join(lines)


def choose_mutation(connection: sqlite3.Connection, row: sqlite3.Row, meta: dict) -> tuple[str | None, str]:
    path = SOURCE / row["path"]
    source_bytes = path.read_bytes()
    source = source_bytes.decode("utf-8", errors="replace")
    if row["pattern_id"] in {"ktor.route.v1", "lapis.route.v1", "sinatra.route.v1"}:
        return replace_lines(source, row["start_line"], row["end_line"]), f"remove_fact_span:{row['start_line']}-{row['end_line']}"
    verb = str(meta.get("verb", ""))
    annotations = route_annotations(connection, row, verb)
    line = annotation_line(source, annotations, row["start_line"])
    if line is not None:
        return replace_lines(source, line, line), f"remove_annotation_line:{line}"

    lines = source.splitlines()
    if row["pattern_id"] == "actix.resource_route.v1":
        matching = [n for n in range(row["start_line"], row["end_line"] + 1) if ".route(" in lines[n - 1]]
        if len(matching) == 1:
            return replace_lines(source, matching[0], matching[0]), f"remove_inner_route_call_line:{matching[0]}"
    template = meta.get("route_template")
    if isinstance(template, str) and template:
        scoped = range(max(1, row["start_line"] - 3), min(len(lines), row["end_line"] + 3) + 1)
        matches = [n for n in scoped if template in lines[n - 1]]
        if len(matches) == 1:
            return replace_lines(source, matches[0], matches[0]), f"remove_route_literal_line:{matches[0]}"

    first = row["start_line"]
    last = row["end_line"]
    if first == last:
        return replace_lines(source, first, last), f"remove_fact_line:{first}"
    return replace_lines(source, first, last), f"remove_fact_span:{first}-{last}"


def json_result(argv: list[str], cwd: Path) -> dict:
    result = command(argv, cwd)
    try:
        return json.loads(result.stdout)
    except json.JSONDecodeError as error:
        raise RuntimeError(f"non-JSON output from {argv}: {result.stdout[:400]} {result.stderr[:400]}") from error


def prepare_language(language: str) -> Path:
    root = CASES / language
    if root.parent != CASES or root.name in {"", ".", ".."}:
        raise ValueError(f"invalid fixture name {language}")
    if root.exists():
        shutil.rmtree(root)
    shutil.copytree(SOURCE / language, root / language)
    command(["git", "init", "-q"], root)
    command(["git", "config", "user.email", "coverage@example.invalid"], root)
    command(["git", "config", "user.name", "Coverage Probe"], root)
    command(["git", "add", language], root)
    command(["git", "commit", "-qm", "baseline"], root)
    command([str(CODE_KB), "scan", "--root", str(root), "--force", "--json"], root)
    return root


def check(root: Path) -> dict:
    return json_result([str(CODE_KB), "check", "--root", str(root), "--base", "HEAD", "--json"], root)


def select_rows(
    connection: sqlite3.Connection,
    pairs: list[tuple[dict, str]],
) -> list[tuple[str, sqlite3.Row | None, dict]]:
    selected = []
    for pattern, language in pairs:
        pattern_id = pattern["pattern_id"]
        rows = list(
            connection.execute(
                """SELECT sf.path, sf.language, sf.pattern_id, sf.start_line, sf.end_line,
                          sf.start_byte, sf.end_byte, sf.containing_symbol_id, sf.metadata_json,
                          s.name AS symbol_name, s.kind AS symbol_kind
                   FROM structural_facts sf
                   LEFT JOIN symbols s ON s.symbol_id = sf.containing_symbol_id
                   WHERE sf.pattern_id = ? AND sf.language = ? ORDER BY sf.path, sf.start_line""",
                (pattern_id, language),
            )
        )
        candidates = []
        for row in rows:
            meta = metadata(row)
            if pattern.get("declares_verb_route_template_pair"):
                if not all(isinstance(meta.get(key), str) and meta[key].strip() for key in ("verb", "route_template")):
                    continue
            candidates.append((row, meta))
        if not candidates:
            selected.append(("no_fact", None, {}))
            continue
        selected.append(("observed", *candidates[0]))
    return selected


def run_probe(connection: sqlite3.Connection, root_by_language: dict[str, Path], row: sqlite3.Row, meta: dict) -> dict:
    language = row["language"]
    root = root_by_language[language]
    source_path = root / row["path"]
    original = source_path.read_text(encoding="utf-8", errors="replace")
    mutated, recipe = choose_mutation(connection, row, meta)
    if mutated is None or mutated == original:
        return {"status": "unknown", "reason": "no distinct source mutation", "recipe": recipe}
    try:
        source_path.write_text(mutated, encoding="utf-8")
        loss = check(root)
    finally:
        source_path.write_text(original, encoding="utf-8")
    findings = [item for item in loss["findings"] if item["kind"] == "registration_removed"]
    reset = check(root)
    cuts = loss.get("cuts", [])
    expected = f"{meta.get('verb')} {route_value(meta)}"
    if any(item.get("before") == expected for item in findings):
        status = "detected"
    elif cuts:
        status = "unknown"
    else:
        status = "not_detected"
    reason_category = None
    if status == "unknown":
        joined = " ".join(cuts).lower()
        if "application scope" in joined and "unresolved" in joined:
            reason_category = "scope_unresolved"
        elif "computed path" in joined or "unresolved prefix" in joined:
            reason_category = "computed_or_unresolved_path"
        elif "parse error" in joined or "diff is incomplete" in joined:
            reason_category = "parse_or_diff_incomplete"
        else:
            reason_category = "other_reported_cut"
    elif status == "not_detected":
        reason_category = "no_finding_or_coverage_cut"
    return {
        "status": status,
        "reason_category": reason_category,
        "mutation": recipe,
        "route": route_value(meta),
        "verb": meta.get("verb"),
        "before_findings": [item.get("before") for item in findings],
        "subjects": [item.get("subject") for item in findings],
        "loss_cuts": cuts,
        "reset_findings": [item.get("kind") for item in reset.get("findings", [])],
        "reset_cuts": reset.get("cuts", []),
        "reset_pass": not reset.get("findings") and not reset.get("cuts"),
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--julie-repo", type=Path)
    parser.add_argument("--code-kb", type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    global CODE_KB
    if args.code_kb:
        CODE_KB = args.code_kb.resolve()
    repo = args.julie_repo or (Path(os.environ["JULIE_REPO"]) if os.environ.get("JULIE_REPO") else None)
    if repo is None:
        sys.path.insert(0, str(ROOT / "scripts"))
        import verification_coverage

        repo = verification_coverage.default_julie_repository(ROOT)
    global JULIE_ROOT
    JULIE_ROOT = repo.resolve() / "fixtures/extraction"
    ensure_stage()
    CASES.mkdir(parents=True, exist_ok=True)
    artifact = json.loads(ARTIFACT.read_text(encoding="utf-8"))
    pattern_records = {row["pattern_id"]: row for row in artifact["registered_fact_patterns"]}
    direct_ids = artifact["registration_inventory"]["direct_verb_template_pattern_ids"]
    direct_patterns = [pattern_records[pattern_id] for pattern_id in direct_ids]
    direct_pairs = [
        (pattern, language)
        for pattern in direct_patterns
        for language in pattern["languages"]
    ]
    other_patterns = [
        pattern_records[pattern_id]
        for pattern_id in artifact["registration_inventory"]["other_registration_pattern_ids"]
        if pattern_records[pattern_id]["registration_class"] in OTHER_RUNTIME_CLASSES
    ]
    other_pairs = [
        (pattern, language)
        for pattern in other_patterns
        for language in pattern["languages"]
    ]
    selected_pairs = direct_pairs + other_pairs
    all_other_patterns = [
        pattern_records[pattern_id]
        for pattern_id in artifact["registration_inventory"]["other_registration_pattern_ids"]
    ]
    connection = sqlite3.connect(FACTS)
    connection.row_factory = sqlite3.Row
    selected = select_rows(connection, selected_pairs)
    root_by_language: dict[str, Path] = {}
    results = []
    for (pattern, language), (observed, row, meta) in zip(selected_pairs, selected, strict=True):
        pattern_id = pattern["pattern_id"]
        if pattern_id == "openapi.route.v1":
            results.append({"pattern_id": pattern_id, "language": language, "class": pattern["registration_class"], "status": "inventory_only_documentation"})
            continue
        if pattern_id == "sinatra.filter.v1":
            results.append({"pattern_id": pattern_id, "language": language, "class": pattern["registration_class"], "status": "inventory_only_filter_not_endpoint"})
            continue
        if observed == "no_fact":
            results.append({"pattern_id": pattern_id, "language": language, "class": pattern["registration_class"], "status": "gap_no_fixture_fact"})
            continue
        if row["language"] != language:
            raise RuntimeError(f"selected {row['language']} row for {pattern_id}/{language}")
        if language not in root_by_language:
            root_by_language[language] = prepare_language(language)
        result = run_probe(connection, root_by_language, row, meta)
        results.append({
            "pattern_id": pattern_id,
            "class": pattern["registration_class"],
            "language": language,
            "path": row["path"],
            "status": result["status"],
            **{key: value for key, value in result.items() if key != "status"},
        })
    connection.close()
    with CODE_KB.open("rb") as binary:
        digest = hashlib.file_digest(binary, "sha256").hexdigest()
    output = {
        "candidate_sha256": digest,
        "direct_patterns": len(direct_ids),
        "direct_language_pattern_pairs": len(direct_pairs),
        "direct_languages": artifact["registration_inventory"]["direct_language_ids"],
        "other_runtime_pattern_count": len(other_pairs),
        "other_runtime_pattern_ids": sorted({pattern["pattern_id"] for pattern in other_patterns}),
        "other_unprobed_by_class": {
            class_name: sorted(pattern["pattern_id"] for pattern in all_other_patterns if pattern["registration_class"] == class_name)
            for class_name in sorted({pattern["registration_class"] for pattern in all_other_patterns} - {pattern["registration_class"] for pattern in other_patterns})
        },
        "results": results,
    }
    output_path = args.output or (CASES / "route-results.json")
    output_path = output_path.resolve()
    output_path.parent.mkdir(parents=True, exist_ok=True)
    output_path.write_text(json.dumps(output, indent=2) + "\n", encoding="utf-8")
    counts = {}
    for result in results:
        counts[result["status"]] = counts.get(result["status"], 0) + 1
    print(json.dumps({
        "candidate_sha256": output["candidate_sha256"],
        "direct_patterns": len(direct_ids),
        "direct_language_pattern_pairs": len(direct_pairs),
        "other_runtime_pattern_count": len(other_pairs),
        "status_counts": counts,
        "results_path": output_path.as_posix(),
    }, indent=2))
    return 1 if any(row.get("reset_pass") is False for row in results) else 0


if __name__ == "__main__":
    raise SystemExit(main())
