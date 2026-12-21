from __future__ import annotations

import argparse
import hashlib
import json
from collections import Counter, defaultdict
from pathlib import Path


ROOT = Path(__file__).resolve().parents[3]
DEFAULT_ANNOTATION_RESULTS = ROOT / "target/verification/coverage/annotation-cases/results.json"
DEFAULT_REGISTRATION_RESULTS = ROOT / "target/verification/coverage/route-cases/route-results.json"
DEFAULT_OUTPUT = ROOT / "evals/change-verification/coverage/consumer-results.json"
ARTIFACT = ROOT / "evals/change-verification/coverage.json"

EXCLUDED_CLASS_REASONS = {
    "application_route_definition": "Application navigation definitions are not HTTP server handlers.",
    "outbound_http_request_not_registration": "An outbound client request does not establish a server endpoint.",
    "route_reference_not_registration": "A route reference names or links a route but does not register a handler.",
    "server_route_mount_or_group": "Mount and group facts compose scope; child route facts carry effective paths.",
    "web_form_submission_not_handler_registration": "A browser form submission does not register a server handler.",
}


def read_json(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def file_sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def status_counts(rows: list[dict], status_key: str = "status") -> dict[str, int]:
    return dict(sorted(Counter(row.get(status_key, "unknown") for row in rows).items()))


def annotation_summary(payload: dict) -> dict:
    losses = payload["annotation_marker_loss"]
    additions = payload["annotation_additions"]
    loss_statuses = []
    for row in losses:
        if row.get("status") == "held_for_release_route_probe":
            status = "held_for_registration_probe"
        elif row.get("pass"):
            status = "expected_marker_removed" if row.get("loss_expected") == "marker_removed" else "expected_silence"
        else:
            status = row.get("status", "failed")
        loss_statuses.append(
            {
                "language": row["language"],
                "status": status,
                "path": row.get("path"),
                **{key: row[key] for key in ("loss_cuts", "reset_cuts") if row.get(key)},
                **({"source_kind": row["source_kind"]} if row.get("source_kind") else {}),
                **({"subject": row["marker_removed_subjects"][0]} if row.get("marker_removed_subjects") else {}),
            }
        )
    addition_statuses = []
    for row in additions:
        status = row.get("status") or ("passed" if row.get("pass") else "failed")
        addition_statuses.append(
            {
                "language": row["language"],
                "status": status,
                "source_kind": row.get("source_kind"),
                "subject": next(iter(row.get("missing_convention_subjects", [])), None),
                **{key: row[key] for key in ("addition_cuts", "marked_control_cuts") if row.get(key)},
                "marked_peers": row.get("marked_peers"),
                "comparable_peers": row.get("comparable_peers"),
                "reason": row.get("reason"),
            }
        )
        addition_statuses[-1] = {
            key: value for key, value in addition_statuses[-1].items() if value is not None
        }
    failures = [row for rows in (losses, additions) for row in rows if row.get("pass") is False]
    return {
        "candidate_sha256": payload["candidate_sha256"],
        "marker_loss_counts": status_counts(loss_statuses),
        "addition_counts": status_counts(addition_statuses),
        "passed_checks": sum(row.get("pass") is True for row in losses + additions),
        "failed_checks": len(failures),
        "marker_loss_by_language": loss_statuses,
        "addition_by_language": addition_statuses,
    }


def registration_summary(payload: dict, inventory: dict) -> dict:
    results = payload["results"]
    direct = [
        row
        for row in results
        if row.get("class") in {"http_route_declares_verb_and_template", "api_documentation_route"}
    ]
    direct_runtime = [row for row in direct if row.get("status") != "inventory_only_documentation"]
    other = [row for row in results if row not in direct]
    detailed = []
    for row in results:
        status = row["status"]
        detailed.append(
            {
                "pattern_id": row["pattern_id"],
                "language": row.get("language"),
                "class": row.get("class"),
                "status": status,
                **({"reason_category": row["reason_category"]} if row.get("reason_category") else {}),
                **({"reset_pass": row["reset_pass"]} if row.get("reset_pass") is not None else {}),
                **({"finding_count": len(row.get("before_findings", []))} if len(row.get("before_findings", [])) > 1 else {}),
                **({"path": row["path"]} if row.get("status") in {"unknown", "not_detected"} and row.get("path") else {}),
            }
        )
    direct_by_language: dict[str, Counter] = defaultdict(Counter)
    for row in direct:
        direct_by_language[row.get("language", "unknown")][row["status"]] += 1
    return {
        "candidate_sha256": payload["candidate_sha256"],
        "direct_pattern_count": payload["direct_patterns"],
        "direct_language_pattern_pairs": payload["direct_language_pattern_pairs"],
        "direct_runtime_pairs": len(direct_runtime),
        "direct_languages": payload["direct_languages"],
        "direct_status_counts": status_counts(direct),
        "direct_runtime_status_counts": status_counts(direct_runtime),
        "direct_by_language": {
            language: dict(sorted(counts.items())) for language, counts in sorted(direct_by_language.items())
        },
        "other_server_candidate_pairs": payload["other_runtime_pattern_count"],
        "other_registration_pattern_count": len(inventory["other_registration_pattern_ids"]),
        "other_status_counts": status_counts(other),
        "other_runtime_pattern_ids": payload["other_runtime_pattern_ids"],
        "other_unprobed_by_class": payload["other_unprobed_by_class"],
        "unprobed_class_reasons": {
            class_name: EXCLUDED_CLASS_REASONS.get(class_name, "No endpoint consumer probe was applicable to this class.")
            for class_name in payload["other_unprobed_by_class"]
        },
        "reset_failures": [row["pattern_id"] for row in results if row.get("reset_pass") is False],
        "pattern_language_results": detailed,
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--annotation-results", type=Path, default=DEFAULT_ANNOTATION_RESULTS)
    parser.add_argument("--registration-results", type=Path, default=DEFAULT_REGISTRATION_RESULTS)
    parser.add_argument("--output", type=Path, default=DEFAULT_OUTPUT)
    parser.add_argument("--candidate-commit")
    args = parser.parse_args()
    annotations = read_json(args.annotation_results.resolve())
    registrations = read_json(args.registration_results.resolve())
    if annotations["candidate_sha256"] != registrations["candidate_sha256"]:
        raise SystemExit("annotation and registration results use different code-kb candidate binaries")
    coverage = read_json(ARTIFACT)
    groups = coverage["consumer_probe_plan"]["annotation_missing_convention"]["peer_groups_from_real_fixtures"]
    for key in ("annotation_marker_loss", "annotation_additions"):
        if Counter(row["language"] for row in annotations[key]) != Counter(group["language"] for group in groups):
            raise SystemExit(f"{key} does not cover the inventory peer groups")
    inventory = coverage["registration_inventory"]
    expected = Counter(
        (pattern["pattern_id"], language)
        for pattern in coverage["registered_fact_patterns"]
        if pattern["pattern_id"] in inventory["direct_verb_template_pattern_ids"]
        or pattern["registration_class"] in {
            "server_resource_or_conventional_registration", "server_route_without_verb_template_pair"
        }
        for language in pattern["languages"]
    )
    actual = Counter((row["pattern_id"], row["language"]) for row in registrations["results"])
    if expected != actual:
        raise SystemExit("registration probes do not cover the inventory language and pattern pairs")
    summary = {
        "schema_version": 1,
        "candidate": {
            "code_kb_commit": args.candidate_commit,
            "sha256": annotations["candidate_sha256"],
        },
        "pinned_extractor_version": coverage["pinned_extractor"]["version"],
        "coverage_artifact_sha256": file_sha256(ARTIFACT),
        "annotation_consumer": annotation_summary(annotations),
        "registration_consumer": registration_summary(registrations, inventory),
    }
    output = args.output if args.output.is_absolute() else ROOT / args.output
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    try:
        shown_output = output.relative_to(ROOT).as_posix()
    except ValueError:
        shown_output = output.as_posix()
    print(
        json.dumps(
            {
                "output": shown_output,
                "candidate_sha256": summary["candidate"]["sha256"],
                "annotation_checks": summary["annotation_consumer"]["passed_checks"],
                "registration_pairs": summary["registration_consumer"]["direct_language_pattern_pairs"],
            }
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
