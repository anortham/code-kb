import json
import unittest
from pathlib import Path

from verification_coverage import classify_registration_pattern, is_route_query_family


ROOT = Path(__file__).resolve().parents[1]


class VerificationCoverageTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.coverage = json.loads(
            (ROOT / "evals/change-verification/coverage.json").read_text(encoding="utf-8")
        )

    def test_inventory_has_the_pinned_42_languages(self):
        languages = self.coverage["languages"]
        ids = [row["language"] for row in languages]
        self.assertEqual(len(ids), 42)
        self.assertEqual(len(set(ids)), 42)
        self.assertEqual(self.coverage["pinned_extractor"]["version"], "3.14.0")
        self.assertEqual(self.coverage["pinned_extractor"]["repository_pin_version"], "3.14.0")
        self.assertTrue(self.coverage["pinned_extractor"]["structural_fact_registry_sha256"])

    def test_direct_route_patterns_are_extracted_in_24_languages(self):
        inventory = self.coverage["registration_inventory"]
        direct_ids = inventory["direct_verb_template_pattern_ids"]
        direct_languages = inventory["direct_language_ids"]
        self.assertEqual(len(direct_ids), 38)
        self.assertEqual(len(direct_languages), 24)
        patterns = {
            row["pattern_id"]: row for row in self.coverage["registered_fact_patterns"]
        }
        for pattern_id in direct_ids:
            pattern = patterns[pattern_id]
            self.assertTrue(pattern["declares_verb_route_template_pair"])
            self.assertGreater(pattern["observed_rows"], 0)
            self.assertGreater(pattern["route_value_rows"]["both"], 0)
        self.assertEqual(patterns["openapi.route.v1"]["registration_class"], "api_documentation_route")

    def test_other_route_and_registration_patterns_keep_separate_classes(self):
        patterns = {
            row["pattern_id"]: row for row in self.coverage["registered_fact_patterns"]
        }
        other_ids = self.coverage["registration_inventory"]["other_registration_pattern_ids"]
        self.assertEqual(len(other_ids), 39)
        self.assertTrue(
            {
                "server_route_mount_or_group",
                "server_resource_or_conventional_registration",
                "server_route_without_verb_template_pair",
                "application_route_definition",
                "route_reference_not_registration",
                "outbound_http_request_not_registration",
            }
            <= {patterns[pattern_id]["registration_class"] for pattern_id in other_ids}
        )
        self.assertTrue(all(patterns[pattern_id]["observed_rows"] > 0 for pattern_id in other_ids))

    def test_annotation_fact_availability_is_separate_from_consumer_probes(self):
        annotation_languages = [
            row for row in self.coverage["languages"] if row["annotations"]["supported_symbol_kinds"]
        ]
        self.assertEqual(len(annotation_languages), 29)
        self.assertTrue(
            all(row["annotations"]["real_extraction"]["status"] == "observed" for row in annotation_languages)
        )
        self.assertTrue(
            all(
                not row["annotations"]["real_extraction"]["supported_kinds_without_fixture_evidence"]
                for row in annotation_languages
            )
        )
        self.assertEqual(
            self.coverage["consumer_probe_plan"]["status"],
            "pending_release_candidate_consumer_run",
        )
        self.assertTrue(
            self.coverage["consumer_baseline"]["code_kb_commit"].startswith("e92c126")
        )
        self.assertEqual(
            self.coverage["consumer_baseline"]["annotations"]["change_detector_at_baseline"],
            "not_present",
        )

    def test_local_and_existing_peer_fixtures_cover_annotation_additions(self):
        self.assertEqual(self.coverage["counts"]["local_annotation_probe_files"], 17)
        peer_groups = self.coverage["consumer_probe_plan"]["annotation_missing_convention"][
            "peer_groups_from_real_fixtures"
        ]
        self.assertEqual(len(peer_groups), 29)
        self.assertEqual(
            self.coverage["consumer_probe_plan"]["annotation_missing_convention"][
                "languages_needing_minimal_grammar_probe"
            ],
            [],
        )
        self.assertTrue(all(group["marked_peer_count"] >= 3 for group in peer_groups))
        local_groups = [group for group in peer_groups if group["source_kind"] == "local_probe"]
        fixture_groups = [group for group in peer_groups if group["source_kind"] == "julie_fixture"]
        self.assertEqual(len(local_groups), 17)
        self.assertEqual(len(fixture_groups), 12)
        self.assertTrue(all(group["unanimous"] for group in local_groups))
        self.assertTrue(
            all(len(group["marked_peer_names"]) >= 3 for group in fixture_groups if not group["unanimous"])
        )

    def test_gaps_and_unsupported_fixture_file_are_explicit(self):
        self.assertEqual(self.coverage["counts"]["fixture_files_failed"], 0)
        self.assertEqual(self.coverage["counts"]["fixture_files_unsupported"], 1)
        self.assertTrue(
            any(
                gap["kind"] == "extractor_declared_open_gap"
                and gap["language"] == "rust"
                and "actix.scope_route_cross_file_registration" in gap["items"]
                for gap in self.coverage["coverage_gaps"]
            )
        )
        self.assertFalse(
            any(gap["kind"] == "missing_convention_probe_fixture_gap" for gap in self.coverage["coverage_gaps"])
        )

    def test_registration_classifier_separates_server_routes_and_references(self):
        pair = {
            "pattern_id": "demo.route.v1",
            "metadata_keys": [
                {"key": "verb", "presence": "always", "value_type": "string"},
                {"key": "route_template", "presence": "optional", "value_type": "string"},
            ],
        }
        reference = {"pattern_id": "react.route_reference.v1", "metadata_keys": []}
        mount = {
            "pattern_id": "framework.mount.v1",
            "metadata_keys": [{"key": "mount_path", "presence": "always", "value_type": "string"}],
        }
        self.assertEqual(
            classify_registration_pattern(pair), "http_route_declares_verb_and_template"
        )
        self.assertEqual(
            classify_registration_pattern(reference), "route_reference_not_registration"
        )
        self.assertEqual(classify_registration_pattern(mount), "server_route_mount_or_group")
        self.assertTrue(is_route_query_family("framework.route.v1"))
        self.assertFalse(is_route_query_family("http.client_request.v1"))


if __name__ == "__main__":
    unittest.main()
