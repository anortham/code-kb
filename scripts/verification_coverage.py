#!/usr/bin/env python3
"""Inventory pinned Julie facts and real fixture extraction evidence."""

from __future__ import annotations

import argparse
import hashlib
import json
import shutil
import sqlite3
import subprocess
import tempfile
from collections import Counter, defaultdict
from pathlib import Path
from typing import Any


SKIPPED_FIXTURE_NAMES = {
    "README.md",
    "capabilities.json",
    "evidence.json",
    "golden.json",
    "reference-resolution-coverage.json",
    "tree-sitter-real-world-corpus.toml",
    "validation-matrix.json",
}

ROUTE_QUERY_FAMILIES = (
    ".route.",
    ".attribute_route.",
    ".scope_route.",
    ".file_route.",
    ".route_handler.",
    ".route_reference.",
    ".route_group.",
    ".route_prefix.",
    ".resource_route.",
    ".router_mount.",
    ".include_router.",
    ".server_route.",
    ".route_definition.",
)
CONSUMER_BASELINE_COMMIT = "e92c126efbe9a13de348c616e058e23de26b694f"


class CoverageError(RuntimeError):
    pass


def sha256_bytes(contents: bytes) -> str:
    return hashlib.sha256(contents).hexdigest()


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def run_json(command: list[str], cwd: Path | None = None) -> dict[str, Any]:
    result = subprocess.run(command, cwd=cwd, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise CoverageError(
            f"command failed ({result.returncode}): {' '.join(command)}\n{result.stderr.strip()}"
        )
    try:
        payload = json.loads(result.stdout)
    except json.JSONDecodeError as error:
        raise CoverageError(f"command did not return JSON: {' '.join(command)}") from error
    if not isinstance(payload, dict):
        raise CoverageError(f"command returned a non-object JSON result: {' '.join(command)}")
    return payload


def git_revision(root: Path) -> str:
    result = subprocess.run(
        ["git", "-C", str(root), "rev-parse", "HEAD"],
        capture_output=True,
        text=True,
        check=False,
    )
    return result.stdout.strip() if result.returncode == 0 else "unavailable"


def default_julie_repository(code_kb_root: Path) -> Path:
    result = subprocess.run(
        ["git", "-C", str(code_kb_root), "rev-parse", "--git-common-dir"],
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode != 0:
        raise CoverageError("could not locate the code-kb common git directory")
    common = Path(result.stdout.strip())
    if not common.is_absolute():
        common = code_kb_root / common
    code_kb_repository = common.resolve().parent
    return code_kb_repository.parent / "julie-extractors"


def pattern_metadata(pattern: dict[str, Any]) -> dict[str, dict[str, str]]:
    return {
        item["key"]: {
            "presence": item["presence"],
            "value_type": item["value_type"],
        }
        for item in pattern.get("metadata_keys", [])
        if isinstance(item, dict) and isinstance(item.get("key"), str)
    }


def classify_registration_pattern(pattern: dict[str, Any]) -> str | None:
    pattern_id = str(pattern.get("pattern_id", ""))
    metadata = pattern_metadata(pattern)
    keys = set(metadata)

    if pattern_id == "openapi.route.v1":
        return "api_documentation_route"
    if {"verb", "route_template"} <= keys:
        return "http_route_declares_verb_and_template"
    if pattern_id == "http.client_request.v1":
        return "outbound_http_request_not_registration"
    if "route_reference" in pattern_id:
        return "route_reference_not_registration"
    if pattern_id == "html.form.v1":
        return "web_form_submission_not_handler_registration"
    if any(token in pattern_id for token in ("file_route", "route_definition")):
        return "application_route_definition"
    if any(
        token in pattern_id
        for token in (
            "mount",
            "include_router",
            "url_include",
            "route_group",
            "route_prefix",
            "blueprint_registration",
            "phoenix.forward",
        )
    ) or "mount_path" in keys:
        return "server_route_mount_or_group"
    if any(
        token in pattern_id
        for token in (
            "resource_route",
            "router_registration",
            "viewset_action",
            "conventional_route",
        )
    ):
        return "server_resource_or_conventional_registration"
    if "route" in pattern_id or "route_template" in keys or "route_path" in keys:
        return "server_route_without_verb_template_pair"
    return None


def is_route_query_family(pattern_id: str) -> bool:
    return any(
        (
            rule in pattern_id
            if rule.startswith(".")
            else (pattern_id.startswith(rule[:-1]) if rule.endswith(".") else pattern_id == rule)
        )
        for rule in ROUTE_QUERY_FAMILIES
    )


def fixture_inputs(
    fixture_root: Path,
    language_ids: set[str],
    virtual_prefix: str = "",
) -> list[tuple[Path, str]]:
    inputs = []
    for path in fixture_root.rglob("*"):
        if not path.is_file():
            continue
        relative = path.relative_to(fixture_root)
        if not relative.parts or relative.parts[0] not in language_ids:
            continue
        if path.name in SKIPPED_FIXTURE_NAMES or path.name.startswith("expected."):
            continue
        if any(part in {".git", "target", "node_modules"} for part in relative.parts):
            continue
        relative = Path(virtual_prefix) / relative
        inputs.append((path, relative.as_posix()))
    return sorted(inputs, key=lambda item: item[1])


def fixture_tree_digest(paths: list[tuple[Path, str]]) -> str:
    digest = hashlib.sha256()
    for path, virtual_path in sorted(paths, key=lambda item: item[1]):
        relative = virtual_path.encode("utf-8")
        contents = path.read_bytes()
        digest.update(len(relative).to_bytes(8, "big"))
        digest.update(relative)
        digest.update(len(contents).to_bytes(8, "big"))
        digest.update(contents)
    return digest.hexdigest()


def stage_and_extract(
    binary: Path,
    inputs: list[tuple[Path, str]],
    temp_root: Path,
) -> tuple[dict[str, Any], Path]:
    source_root = temp_root / "fixture-source"
    source_root.mkdir()
    for path, virtual_path in inputs:
        destination = source_root / virtual_path
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(path, destination)
    db_path = temp_root / "fixture-facts.db"
    result = run_json(
        [
            str(binary),
            "scan",
            "--root",
            str(source_root),
            "--db",
            str(db_path),
            "--force",
            "--level",
            "references",
            "--json",
        ]
    )
    if result.get("status") != "ok" or result.get("errors"):
        raise CoverageError("pinned Julie fixture extraction did not complete successfully")
    return result, db_path


def read_extraction_evidence(db_path: Path) -> dict[str, Any]:
    connection = sqlite3.connect(db_path)
    connection.row_factory = sqlite3.Row
    try:
        annotation_rows: dict[str, list[dict[str, Any]]] = defaultdict(list)
        query = """
            SELECT s.symbol_id, s.language, s.kind, s.path, s.name, s.parent_symbol_id,
                   s.start_line, a.annotation_key, a.carrier, a.raw_text
            FROM symbol_annotations a
            JOIN symbols s ON s.symbol_id = a.symbol_id
            ORDER BY s.language, s.path, s.start_line, a.annotation_key, a.carrier
        """
        for row in connection.execute(query):
            annotation_rows[row["language"]].append(dict(row))

        symbols_by_language: dict[str, list[dict[str, Any]]] = defaultdict(list)
        for row in connection.execute(
            """
            SELECT symbol_id, language, kind, path, name, parent_symbol_id, start_line
            FROM symbols
            ORDER BY language, path, start_line, symbol_id
            """
        ):
            symbols_by_language[row["language"]].append(dict(row))

        pattern_observations: dict[str, dict[str, dict[str, Any]]] = defaultdict(dict)
        rows_query = """
            SELECT pattern_id, language, COUNT(*) AS rows, COUNT(DISTINCT path) AS files
            FROM structural_facts
            GROUP BY pattern_id, language
            ORDER BY pattern_id, language
        """
        for row in connection.execute(rows_query):
            pattern_observations[row["pattern_id"]][row["language"]] = {
                "rows": row["rows"],
                "files": row["files"],
            }

        samples: dict[str, list[dict[str, Any]]] = defaultdict(list)
        route_value_counts: dict[str, Counter[str]] = defaultdict(Counter)
        for row in connection.execute(
            """
            SELECT pattern_id, language, path, start_line, metadata_json
            FROM structural_facts
            ORDER BY pattern_id, language, path, start_line
            """
        ):
            metadata = json.loads(row["metadata_json"] or "{}")
            pattern_id = row["pattern_id"]
            if len(samples[pattern_id]) < 3:
                samples[pattern_id].append(
                    {
                        "language": row["language"],
                        "path": row["path"],
                        "line": row["start_line"],
                    }
                )
            if "verb" in metadata and metadata["verb"] not in (None, ""):
                route_value_counts[pattern_id]["verb"] += 1
            if "route_template" in metadata and metadata["route_template"] not in (None, ""):
                route_value_counts[pattern_id]["route_template"] += 1
            if (
                metadata.get("verb") not in (None, "")
                and metadata.get("route_template") not in (None, "")
            ):
                route_value_counts[pattern_id]["verb_and_route_template"] += 1

        file_status = [
            {"path": row[0], "language": row[1], "status": row[2]}
            for row in connection.execute(
                "SELECT path, language, status FROM files WHERE status != 'indexed' ORDER BY path"
            )
        ]
        return {
            "annotations_by_language": annotation_rows,
            "symbols_by_language": symbols_by_language,
            "patterns_by_id": pattern_observations,
            "pattern_samples": samples,
            "route_value_counts": route_value_counts,
            "non_indexed_files": file_status,
        }
    finally:
        connection.close()


def annotation_scope_candidates(
    annotation_rows: dict[str, list[dict[str, Any]]],
    symbols_by_language: dict[str, list[dict[str, Any]]],
) -> dict[str, dict[str, Any]]:
    candidates: dict[str, dict[str, Any]] = {}
    for language, rows in symbols_by_language.items():
        symbol_names = {row["symbol_id"]: row["name"] for row in rows}
        all_symbols: dict[tuple[str, str, str], dict[str, Any]] = {}
        examples: dict[tuple[str, str, str], dict[tuple[str, str], dict[str, Any]]] = defaultdict(dict)
        for row in rows:
            owner = row["parent_symbol_id"] or row["path"]
            scope = (owner, row["kind"], row["path"] if not row["parent_symbol_id"] else "")
            all_symbols.setdefault(
                scope,
                {"symbols": set(), "path": row["path"], "kind": row["kind"]},
            )["symbols"].add(row["symbol_id"])

        per_symbol_markers: dict[tuple[tuple[str, str, str], str], set[tuple[str, str]]] = defaultdict(set)
        for row in annotation_rows.get(language, []):
            owner = row["parent_symbol_id"] or row["path"]
            scope = (owner, row["kind"], row["path"] if not row["parent_symbol_id"] else "")
            marker = (row["annotation_key"], row["carrier"] or "")
            per_symbol_markers[(scope, row["symbol_id"])].add(
                marker
            )
            existing = examples[scope].get(marker)
            if existing is None or row["start_line"] < existing["line"]:
                examples[scope][marker] = {
                    "path": row["path"],
                    "line": row["start_line"],
                    "kind": row["kind"],
                    "symbol_name": row["name"],
                    "annotation_key": row["annotation_key"],
                    "carrier": row["carrier"],
                }

        eligible = []
        for scope, value in all_symbols.items():
            symbol_ids = value["symbols"]
            marker_symbols: dict[tuple[str, str], set[str]] = defaultdict(set)
            marker_names: dict[tuple[str, str], list[str]] = defaultdict(list)
            for symbol_id in symbol_ids:
                for marker in per_symbol_markers.get((scope, symbol_id), set()):
                    marker_symbols[marker].add(symbol_id)
                    marker_names[marker].append(symbol_names[symbol_id])
            for marker, marked_symbols in marker_symbols.items():
                if len(marked_symbols) < 3:
                    continue
                example = examples[scope][marker]
                eligible.append(
                    {
                        **example,
                        "marked_peer_count": len(marked_symbols),
                        "comparable_sibling_count": len(symbol_ids),
                        "unanimous": len(marked_symbols) == len(symbol_ids),
                        "marked_peer_names": sorted(set(marker_names[marker]))[:4],
                        "source_kind": (
                            "local_probe"
                            if example["path"].startswith("annotation-probes/")
                            else "julie_fixture"
                        ),
                    }
                )
        if eligible:
            eligible.sort(
                key=lambda row: (
                    not row["unanimous"],
                    -(row["marked_peer_count"] / row["comparable_sibling_count"]),
                    -row["marked_peer_count"],
                    row["path"],
                    row["line"],
                    row["annotation_key"],
                    row["carrier"] or "",
                )
            )
            candidates[language] = eligible[0]
    return candidates


def compact_language(language: dict[str, Any], evidence: dict[str, Any]) -> dict[str, Any]:
    language_id = language["language"]
    capability = language.get("kind_coverage", {})
    annotation_capability = capability.get("annotations", {})
    annotation_rows = evidence["annotations_by_language"].get(language_id, [])
    observed_symbols = {row["symbol_id"] for row in annotation_rows}
    observed_kinds = sorted({row["kind"] for row in annotation_rows})
    supported_kinds = sorted(annotation_capability.get("supported", []))
    unobserved_kinds = sorted(set(supported_kinds) - set(observed_kinds))
    by_kind = Counter(row["kind"] for row in annotation_rows)
    annotation_paths = sorted({row["path"] for row in annotation_rows})
    family_counts = [
        [
            len(capability.get(family, {}).get("supported", [])),
            len(capability.get(family, {}).get("not_applicable", [])),
            len(capability.get(family, {}).get("open_gaps", [])),
        ]
        for family in sorted(capability)
    ]

    return {
        "language": language_id,
        "extensions": sorted(language.get("extensions", [])),
        "actual_capabilities": language.get("actual_capabilities", {}),
        "fact_families": family_counts,
        "registered_structural_pattern_count": len(
            capability.get("structural_facts", {}).get("supported", [])
        ),
        "annotations": {
            "supported_symbol_kinds": supported_kinds,
            "not_applicable_symbol_kinds": sorted(annotation_capability.get("not_applicable", [])),
            "open_gap_kinds": sorted(
                row if isinstance(row, str) else row.get("kind", "unknown")
                for row in annotation_capability.get("open_gaps", [])
            ),
            "real_extraction": {
                "status": "observed" if observed_symbols else ("gap" if supported_kinds else "not_applicable"),
                "symbols_with_annotations": len(observed_symbols),
                "symbols_by_kind": dict(sorted(by_kind.items())),
                "observed_symbol_kinds": observed_kinds,
                "supported_kinds_without_fixture_evidence": unobserved_kinds,
                "fixture_path_count": len(annotation_paths),
                "fixture_example": (
                    {
                        "path": annotation_rows[0]["path"],
                        "line": annotation_rows[0]["start_line"],
                        "kind": annotation_rows[0]["kind"],
                        "symbol_name": annotation_rows[0]["name"],
                        "annotation_key": annotation_rows[0]["annotation_key"],
                        "carrier": annotation_rows[0]["carrier"],
                    }
                    if annotation_rows
                    else None
                ),
            },
        },
    }


def pattern_record(pattern: dict[str, Any], evidence: dict[str, Any]) -> dict[str, Any]:
    pattern_id = pattern["pattern_id"]
    metadata = pattern_metadata(pattern)
    observed = evidence["patterns_by_id"].get(pattern_id, {})
    observed_total = sum(row["rows"] for row in observed.values())
    observed_file_total = sum(row["files"] for row in observed.values())
    record: dict[str, Any] = {
        "pattern_id": pattern_id,
        "languages": sorted(pattern.get("languages", [])),
        "observed_rows": observed_total,
        "observed_files": observed_file_total,
        "observed_by_language": {
            language: observed[language]["rows"] for language in sorted(observed)
        },
        "declares_verb_route_template_pair": {"verb", "route_template"} <= set(metadata),
    }
    registration_class = classify_registration_pattern(pattern)
    if registration_class:
        record["registration_class"] = registration_class
        record["route_query_category"] = is_route_query_family(pattern_id)
        if {"verb", "route_template"} <= set(metadata):
            counts = evidence["route_value_counts"].get(pattern_id, {})
            record["route_value_rows"] = {
                "verb": counts.get("verb", 0),
                "route_template": counts.get("route_template", 0),
                "both": counts.get("verb_and_route_template", 0),
            }
    samples = evidence["pattern_samples"].get(pattern_id, [])
    if registration_class and samples:
        record["fixture_example"] = samples[0]
    return record


def build_gaps(
    languages: list[dict[str, Any]],
    patterns: list[dict[str, Any]],
    annotation_candidates: dict[str, dict[str, Any]],
    declared_extractor_gaps: list[dict[str, Any]],
) -> list[dict[str, Any]]:
    gaps = []
    for language in languages:
        annotation = language["annotations"]
        unobserved = annotation["real_extraction"]["supported_kinds_without_fixture_evidence"]
        if unobserved:
            gaps.append(
                {
                    "kind": "annotation_kind_not_observed",
                    "language": language["language"],
                    "items": unobserved,
                }
            )
    gaps.extend(declared_extractor_gaps)
    for pattern in patterns:
        classification = pattern.get("registration_class")
        if not classification or pattern["observed_rows"]:
            continue
        if classification in {
            "application_route_definition",
            "route_reference_not_registration",
            "api_documentation_route",
            "outbound_http_request_not_registration",
            "web_form_submission_not_handler_registration",
        }:
            continue
        gaps.append(
            {
                "kind": "registration_candidate_not_observed_in_fixtures",
                "pattern_id": pattern["pattern_id"],
                "languages": pattern["languages"],
                "classification": classification,
                "resolution": "add a real fixture/probe or confirm language-level non-applicability",
            }
        )
    no_peer_languages = [
        language["language"]
        for language in languages
        if language["annotations"]["supported_symbol_kinds"]
        and language["language"] not in annotation_candidates
    ]
    if no_peer_languages:
        gaps.append(
            {
                "kind": "missing_convention_probe_fixture_gap",
                "languages": no_peer_languages,
                "resolution": "add a real minimal probe with three unanimous comparable pre-existing peers",
            }
        )
    return gaps


def build_consumer_probe_plan(
    languages: list[dict[str, Any]],
    patterns: list[dict[str, Any]],
    annotation_candidates: dict[str, dict[str, Any]],
) -> dict[str, Any]:
    annotations = []
    for language in languages:
        language_id = language["language"]
        support = language["annotations"]["supported_symbol_kinds"]
        if not support:
            continue
        candidate = annotation_candidates.get(language_id)
        if candidate:
            annotations.append({"language": language_id, **candidate})

    by_class: dict[str, list[str]] = defaultdict(list)
    for pattern in patterns:
        by_class[pattern["registration_class"]].append(pattern["pattern_id"])
    server_registration_classes = {
        "http_route_declares_verb_and_template",
        "server_route_mount_or_group",
        "server_resource_or_conventional_registration",
        "server_route_without_verb_template_pair",
    }
    server_ids = sorted(
        pattern_id
        for pattern in patterns
        if (
            pattern["registration_class"] in server_registration_classes
            or pattern.get("declares_verb_route_template_pair")
        )
        and pattern["registration_class"] != "api_documentation_route"
        for pattern_id in [pattern["pattern_id"]]
        if pattern["observed_rows"]
    )
    no_fixture_server_ids = sorted(
        pattern["pattern_id"]
        for pattern in patterns
        if (
            pattern["registration_class"] in server_registration_classes
            or pattern.get("declares_verb_route_template_pair")
        )
        and pattern["registration_class"] != "api_documentation_route"
        and not pattern["observed_rows"]
    )
    excluded = {
        classification: sorted(pattern_ids)
        for classification, pattern_ids in sorted(by_class.items())
        if classification not in server_registration_classes
    }
    no_peer_languages = sorted(
        language["language"]
        for language in languages
        if language["annotations"]["supported_symbol_kinds"]
        and language["language"] not in annotation_candidates
    )

    return {
        "status": "pending_release_candidate_consumer_run",
        "annotation_marker_loss": {
            "language_ids": [
                language["language"]
                for language in languages
                if language["annotations"]["supported_symbol_kinds"]
            ],
            "probe": "remove one observed marker from a uniquely paired symbol; require a finding only for a documented contract role or corroborated sibling convention",
            "valid_reset": "restore the exact marker key and carrier; the finding must clear",
            "argument_change": "not generalized; test only after marker-specific semantics are recorded",
        },
        "annotation_missing_convention": {
            "peer_groups_from_real_fixtures": annotations,
            "languages_needing_minimal_grammar_probe": no_peer_languages,
            "probe": "add one unmarked member against three distinct unanimous pre-existing peers; add a marked control and require silence",
            "derived_subset_status": "pending; retain or clone three distinct marked members from the named real fixture before candidate consumer evaluation",
        },
        "http_registration_loss": {
            "pattern_ids": server_ids,
            "no_fixture_pattern_ids": no_fixture_server_ids,
            "probe": "remove one registration while keeping handler parameters/body; exact restore clears; change verb or static path as a valid changed-contract control",
            "scope": "compare by owner scope, method and effective static path across the complete changed set",
            "uncertainty_controls": "duplicates, moved handlers, unrelated apps, dynamic templates, malformed files and possible unchanged-file mounts",
        },
        "inventory_only_non_server_patterns": excluded,
        "service_linkage": "outbound client and test-client evidence require same-service proof; Flask test-client linkage remains a V3 gap",
    }


def build_coverage(
    code_kb_root: Path,
    julie_repo: Path,
    binary: Path,
    fixture_root: Path,
) -> dict[str, Any]:
    binary = binary.resolve()
    code_kb_root = code_kb_root.resolve()
    julie_repo = julie_repo.resolve()
    fixture_root = fixture_root.resolve()
    pin_path = code_kb_root / "scripts" / "julie-pins.json"
    pinned_version = json.loads(pin_path.read_text(encoding="utf-8"))["version"]
    snapshot = run_json([str(binary), "languages", "--json"])
    extractor_version = snapshot.get("tool", {}).get("binary_version")
    if extractor_version != pinned_version:
        raise CoverageError(
            f"binary version {extractor_version!r} does not match repository pin {pinned_version!r}"
        )
    language_rows = snapshot.get("languages", {}).get("languages", [])
    if not isinstance(language_rows, list):
        raise CoverageError("pinned language report does not include a languages array")
    language_rows = sorted(language_rows, key=lambda row: row["language"])
    language_ids = {row["language"] for row in language_rows}
    if len(language_ids) != len(language_rows):
        raise CoverageError("pinned language report contains duplicate language ids")

    julie_inputs = fixture_inputs(fixture_root, language_ids)
    probe_root = code_kb_root / "evals" / "change-verification" / "coverage" / "annotation-probes"
    probe_inputs = fixture_inputs(probe_root, language_ids, "annotation-probes")
    inputs = julie_inputs + probe_inputs
    if not julie_inputs:
        raise CoverageError(f"no Julie extraction fixture inputs found under {fixture_root}")
    unrecognized_probe_paths = [
        path.relative_to(probe_root).as_posix()
        for path, virtual_path in probe_inputs
        if virtual_path.startswith("annotation-probes/")
        and virtual_path.split("/", 2)[1] not in language_ids
    ]
    if unrecognized_probe_paths:
        raise CoverageError(f"local probe files use unsupported language directories: {unrecognized_probe_paths}")
    with tempfile.TemporaryDirectory(prefix="code-kb-verification-coverage-") as temp_dir:
        scan, db_path = stage_and_extract(binary, inputs, Path(temp_dir))
        evidence = read_extraction_evidence(db_path)
        candidate_groups = annotation_scope_candidates(
            evidence["annotations_by_language"], evidence["symbols_by_language"]
        )
        language_inventory = [compact_language(row, evidence) for row in language_rows]
        all_pattern_records = [
            pattern_record(pattern, evidence)
            for pattern in sorted(snapshot.get("structural_fact_patterns", []), key=lambda row: row["pattern_id"])
        ]
        registration_patterns = [
            pattern for pattern in all_pattern_records if pattern.get("registration_class")
        ]
        direct_patterns = [
            pattern
            for pattern in registration_patterns
            if pattern.get("declares_verb_route_template_pair")
        ]
        probe_plan = build_consumer_probe_plan(language_inventory, registration_patterns, candidate_groups)
        declared_extractor_gaps = []
        for language in language_rows:
            for family, coverage in language.get("kind_coverage", {}).items():
                open_gaps = coverage.get("open_gaps", [])
                if open_gaps:
                    declared_extractor_gaps.append(
                        {
                            "kind": "extractor_declared_open_gap",
                            "language": language["language"],
                            "family": family,
                            "items": sorted(
                                row if isinstance(row, str) else row.get("kind", "unknown")
                                for row in open_gaps
                            ),
                        }
                    )
        gaps = build_gaps(
            language_inventory,
            registration_patterns,
            candidate_groups,
            declared_extractor_gaps,
        )

    snapshot_bytes = json.dumps(snapshot, sort_keys=True, separators=(",", ":")).encode("utf-8")
    registry_bytes = json.dumps(
        snapshot.get("structural_fact_patterns", []), sort_keys=True, separators=(",", ":")
    ).encode("utf-8")
    source_counts = scan.get("counts", {})
    scanned_files = source_counts.get("files_scanned", 0)
    indexed_patterns = [pattern for pattern in all_pattern_records if pattern["observed_rows"]]
    direct_languages = sorted(
        {
            language_id
            for pattern in direct_patterns
            for language_id in pattern["languages"]
        }
    )
    annotation_supported_languages = [
        language["language"]
        for language in language_inventory
        if language["annotations"]["supported_symbol_kinds"]
    ]
    annotation_observed_languages = [
        language["language"]
        for language in language_inventory
        if language["annotations"]["real_extraction"]["status"] == "observed"
    ]
    annotation_peer_languages = sorted(candidate_groups)
    annotation_addition_gap_languages = sorted(
        set(annotation_supported_languages) - set(annotation_peer_languages)
    )
    other_registration_patterns = [
        pattern
        for pattern in registration_patterns
        if not pattern.get("declares_verb_route_template_pair")
    ]
    source_digest = fixture_tree_digest(inputs)
    non_indexed = evidence["non_indexed_files"]
    return {
        "schema_version": 1,
        "inventory_kind": "pinned_extractor_facts_and_real_fixture_emissions",
        "regeneration": {
            "command": "python3 -B scripts/verification_coverage.py --binary .tools/julie-extract --output evals/change-verification/coverage.json",
            "full_registry_source": "julie-extract languages --json structural_fact_patterns",
            "omission_reason": "full pattern descriptions are omitted; the registry digest and command reproduce them",
        },
        "pinned_extractor": {
            "version": extractor_version,
            "repository_pin_version": pinned_version,
            "binary_sha256": sha256_file(binary),
            "canonical_languages_report_sha256": sha256_bytes(snapshot_bytes),
            "structural_fact_registry_sha256": sha256_bytes(registry_bytes),
            "julie_repository_commit": git_revision(julie_repo),
            "fixture_source_tree_sha256": source_digest,
            "extraction_level": "references",
        },
        "counts": {
            "languages": len(language_inventory),
            "registered_structural_patterns": len(all_pattern_records),
            "registered_patterns_with_fixture_emissions": len(indexed_patterns),
            "annotation_supported_languages": len(annotation_supported_languages),
            "annotation_languages_with_fixture_emissions": len(annotation_observed_languages),
            "annotation_languages_with_three_marked_peers": len(annotation_peer_languages),
            "annotation_languages_missing_three_marked_peer_fixture": len(annotation_addition_gap_languages),
            "local_annotation_probe_files": len(probe_inputs),
            "verb_and_route_template_patterns": len(direct_patterns),
            "languages_with_verb_and_route_template_patterns": len(direct_languages),
            "other_registration_candidates": len(other_registration_patterns),
            "fixture_inputs": len(inputs),
            "fixture_files_scanned": scanned_files,
            "fixture_files_failed": source_counts.get("files_failed", 0),
            "fixture_files_unsupported": source_counts.get("files_unsupported", 0),
            "coverage_gaps": len(gaps),
        },
        "fact_family_names": sorted(
            language_rows[0].get("kind_coverage", {}).keys() if language_rows else []
        ),
        "fact_family_tuple_order": [
            "supported_kind_count",
            "not_applicable_kind_count",
            "open_gap_count",
        ],
        "languages": language_inventory,
        "registered_fact_patterns": registration_patterns,
        "registration_inventory": {
            "direct_verb_template_pattern_ids": [pattern["pattern_id"] for pattern in direct_patterns],
            "direct_language_ids": direct_languages,
            "other_registration_pattern_ids": [
                pattern["pattern_id"] for pattern in other_registration_patterns
            ],
            "other_registration_class_counts": dict(
                sorted(Counter(pattern["registration_class"] for pattern in other_registration_patterns).items())
            ),
        },
        "consumer_baseline": {
            "code_kb_commit": CONSUMER_BASELINE_COMMIT,
            "annotations": {
                "extractor_storage": "symbol_annotations",
                "context_consumer": "crates/code-kb-core/src/queries.rs::find_sibling_conventions",
                "change_detector_at_baseline": "not_present",
            },
            "registrations": {
                "raw_fact_consumer": "crates/code-kb-core/src/queries.rs::find_structural_facts_scoped and lookup_facts",
                "change_detector_at_baseline": "not_present",
                "http_client_identity": "not_proven_by_shared_names_or_paths",
                "flask_test_client_evidence": "no dedicated pinned fact; V3 consumer linkage remains a known gap",
            },
            "evidence_boundary": "These are code-kb consumer facts at the recorded baseline commit, not extractor capability claims.",
        },
        "consumer_probe_plan": probe_plan,
        "known_limits": [
            "A registered pattern is not proof that every syntax variant or dynamic value is extracted.",
            "Optional registry metadata can be absent on valid facts; observed per-row key counts are kept for route candidates.",
            "Effective route prefixes and mounts may require cross-file joins that the extractor lists as open gaps.",
            "Outbound HTTP client facts do not identify the same service without independent receiver or import evidence.",
            "A new-member convention probe requires at least three unanimous comparable pre-existing peers; missing fixture groups remain gaps.",
            "Route references and API documentation are inventoried separately from runtime server registrations.",
        ],
        "coverage_gaps": gaps,
        "fixture_extraction": {
            "julie_fixture_root": "julie-extractors/fixtures/extraction",
            "julie_fixture_input_file_count": len(julie_inputs),
            "local_annotation_probe_root": "evals/change-verification/coverage/annotation-probes",
            "local_annotation_probe_file_count": len(probe_inputs),
            "input_file_count": len(inputs),
            "files_scanned": scanned_files,
            "files_failed": source_counts.get("files_failed", 0),
            "files_unsupported": source_counts.get("files_unsupported", 0),
            "non_indexed_files": non_indexed,
        },
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path(".tools/julie-extract"))
    parser.add_argument("--julie-repo", type=Path)
    parser.add_argument(
        "--fixture-root",
        type=Path,
        help="Julie fixture root; defaults to <julie-repo>/fixtures/extraction",
    )
    parser.add_argument("--output", type=Path, default=Path("evals/change-verification/coverage.json"))
    parser.add_argument(
        "--details-output",
        type=Path,
        default=Path("target/verification/coverage/julie-languages.json"),
    )
    parser.add_argument("--check", action="store_true", help="fail if the saved artifact is stale")
    parser.add_argument("--no-details", action="store_true", help="skip the ignored full registry report")
    args = parser.parse_args()

    code_kb_root = Path(__file__).resolve().parents[1]
    binary = args.binary if args.binary.is_absolute() else code_kb_root / args.binary
    julie_repo = args.julie_repo or default_julie_repository(code_kb_root)
    if not julie_repo.is_absolute():
        julie_repo = code_kb_root / julie_repo
    fixture_root = args.fixture_root or (julie_repo / "fixtures" / "extraction")
    if not args.fixture_root and not fixture_root.is_absolute():
        fixture_root = code_kb_root / fixture_root
    output = args.output if args.output.is_absolute() else code_kb_root / args.output

    try:
        coverage = build_coverage(code_kb_root, julie_repo, binary, fixture_root)
        rendered = json.dumps(coverage, indent=2, sort_keys=True) + "\n"
        details = None
        if not args.no_details:
            details_path = (
                args.details_output
                if args.details_output.is_absolute()
                else code_kb_root / args.details_output
            )
            details = run_json([str(binary), "languages", "--json"])
            details_path.parent.mkdir(parents=True, exist_ok=True)
            details_path.write_text(json.dumps(details, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        if args.check:
            if not output.is_file() or output.read_text(encoding="utf-8") != rendered:
                raise CoverageError(f"coverage artifact is missing or stale: {output}")
        else:
            output.parent.mkdir(parents=True, exist_ok=True)
            output.write_text(rendered, encoding="utf-8")
        print(
            json.dumps(
                {
                    "output": output.relative_to(code_kb_root).as_posix(),
                    "counts": coverage["counts"],
                    "direct_patterns": coverage["registration_inventory"]["direct_verb_template_pattern_ids"],
                    "details_output": (
                        details_path.relative_to(code_kb_root).as_posix()
                        if details is not None and details_path.is_relative_to(code_kb_root)
                        else None
                    ),
                },
                sort_keys=True,
            )
        )
        return 0
    except (CoverageError, OSError, KeyError, ValueError) as error:
        parser.exit(2, f"verification_coverage: {error}\n")


if __name__ == "__main__":
    raise SystemExit(main())
