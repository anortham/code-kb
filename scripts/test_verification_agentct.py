import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import verification_agentct as replay


def case_id(project, method, display=None):
    display = display or f"Example.Tests.Checks.{method}"
    return "|".join(
        [
            project.replace("/", "%2F"),
            "net10.0",
            "Example.Tests.Checks",
            method,
            display.replace(" ", "%20")
            .replace(":", "%3A")
            .replace("(", "%28")
            .replace(")", "%29"),
        ]
    )


class AgentCtReplayTests(unittest.TestCase):
    def test_a_changed_runner_file_invalidates_an_otherwise_identical_fixture(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            settings = root / "Runner.csproj"
            settings.write_text("<Project />", encoding="utf-8")
            before = replay.tree_digest(root)
            (root / "obj").mkdir()
            (root / "obj" / "build.txt").write_text("ignored", encoding="utf-8")
            replay.require_source(root, before)
            settings.write_text("<Project Sdk='Different' />", encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "source changed"):
                replay.require_source(root, before)

    def test_trx_membership_alone_cannot_override_a_failed_runner(self):
        passed = {"one": "Passed"}
        failed = {"one": "Failed"}
        self.assertTrue(replay.matches_run(passed, passed, 0))
        self.assertTrue(replay.matches_run(failed, failed, 1))
        self.assertFalse(replay.matches_run(passed, passed, 1))
        self.assertFalse(replay.matches_run(failed, failed, 0))
        self.assertFalse(replay.matches_run(passed, failed, 1))

    def test_fixture_projects_keep_all_three_independent_runners(self):
        manifest = {
            "test_projects": [
                "tests/DevelopmentFixture.Tests/DevelopmentFixture.Tests.csproj",
                "tests/TransitiveConsumer.Tests/TransitiveConsumer.Tests.csproj",
                "tests/DevelopmentFixture.Decoys.Tests/DevelopmentFixture.Decoys.Tests.csproj",
            ]
        }
        self.assertEqual(
            replay.fixture_projects(manifest),
            {
                "main": "tests/DevelopmentFixture.Tests/DevelopmentFixture.Tests.csproj",
                "transitive": "tests/TransitiveConsumer.Tests/TransitiveConsumer.Tests.csproj",
                "decoys": "tests/DevelopmentFixture.Decoys.Tests/DevelopmentFixture.Decoys.Tests.csproj",
            },
        )

    def test_edit_dirty_state_matches_trimmed_git_status(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder) / "root"
            variant = Path(folder) / "variant"
            root.mkdir()
            variant.mkdir()
            (root / "Contract.cs").write_text("before\n", encoding="utf-8")
            (variant / "Contract.cs").write_text("after\n", encoding="utf-8")
            replay.commit_fixture(root)
            changed = replay.apply_scenario_edit(
                root, variant, {"id": "case", "source": "Contract.cs"}
            )
        self.assertEqual(changed["git_status"], "M Contract.cs")

    def test_decodes_project_method_and_parameter_case_identity(self):
        parsed = replay.parse_case_id(
            case_id(
                "tests/Checks.Tests/Checks.Tests.csproj",
                "FilterCollision",
                "Example.Tests.Checks.FilterCollision(value: 20)",
            )
        )
        self.assertEqual(parsed["project"], "tests/Checks.Tests/Checks.Tests.csproj")
        self.assertEqual(parsed["method"], "FilterCollision")
        self.assertEqual(
            parsed["display_name"], "Example.Tests.Checks.FilterCollision(value: 20)"
        )

    def test_rejects_duplicate_or_unlisted_inventory_identities(self):
        raw = {
            "id": case_id("tests/Checks.Tests/Checks.Tests.csproj", "One"),
            "outcome": "Passed",
        }
        inventory = replay.build_inventory(
            [raw], {"tests/Checks.Tests/Checks.Tests.csproj"}
        )
        with self.assertRaisesRegex(ValueError, "duplicate"):
            replay.build_inventory(
                [raw, raw], {"tests/Checks.Tests/Checks.Tests.csproj"}
            )
        with self.assertRaisesRegex(ValueError, "unlisted"):
            replay.build_inventory([raw], {"tests/Other.Tests/Other.Tests.csproj"})
        self.assertEqual(len(inventory), 1)

    def test_rejects_display_name_collisions_across_frameworks(self):
        project = "tests/Checks.Tests/Checks.Tests.csproj"
        first = case_id(project, "One")
        second = first.replace("|net10.0|", "|net9.0|")
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            replay.build_inventory(
                [
                    {"id": first, "outcome": "Passed"},
                    {"id": second, "outcome": "Passed"},
                ],
                {project},
            )

    def test_filter_mapping_rejects_the_value_two_prefix_collision(self):
        project = "tests/Checks.Tests/Checks.Tests.csproj"
        rows = [
            {
                "id": case_id(
                    project,
                    "FilterCollision",
                    "Example.Tests.Checks.FilterCollision(value: 2)",
                ),
                "outcome": "Passed",
            },
            {
                "id": case_id(
                    project,
                    "FilterCollision",
                    "Example.Tests.Checks.FilterCollision(value: 20)",
                ),
                "outcome": "Passed",
            },
        ]
        inventory = replay.build_inventory(rows, {project})
        command = "dotnet test tests/Checks.Tests/Checks.Tests.csproj --filter 'DisplayName~value%3A 2'"
        resolved = replay.resolve_command(command, inventory, {project})
        self.assertEqual(resolved["state"], "ambiguous")
        self.assertEqual(len(resolved["case_ids"]), 2)

    def test_project_run_is_broad_and_method_filter_may_cover_its_parameter_cases(self):
        project = "tests/Checks.Tests/Checks.Tests.csproj"
        rows = [
            {
                "id": case_id(
                    project,
                    "FilterCollision",
                    "Example.Tests.Checks.FilterCollision(value: 2)",
                ),
                "outcome": "Passed",
            },
            {
                "id": case_id(
                    project,
                    "FilterCollision",
                    "Example.Tests.Checks.FilterCollision(value: 20)",
                ),
                "outcome": "Passed",
            },
        ]
        inventory = replay.build_inventory(rows, {project})
        broad = replay.resolve_command(
            "dotnet test tests/Checks.Tests/Checks.Tests.csproj", inventory, {project}
        )
        method = replay.resolve_command(
            "dotnet test tests/Checks.Tests/Checks.Tests.csproj --filter 'FullyQualifiedName=Example.Tests.Checks.FilterCollision'",
            inventory,
            {project},
        )
        self.assertEqual(broad["state"], "broad")
        self.assertEqual(method["state"], "method")
        self.assertEqual(len(method["case_ids"]), 2)

    def test_unrecognized_runner_options_cannot_be_ignored_during_replay(self):
        project = "tests/Checks.Tests/Checks.Tests.csproj"
        raw = {"id": case_id(project, "One"), "outcome": "Passed"}
        inventory = replay.build_inventory([raw], {project})
        command = "dotnet test tests/Checks.Tests/Checks.Tests.csproj --filter 'FullyQualifiedName=Example.Tests.Checks.One' --settings external.runsettings"
        self.assertEqual(
            replay.resolve_command(command, inventory, {project})["state"], "rejected"
        )

    def test_stale_partial_and_ambiguous_coverage_cannot_rank(self):
        project = "tests/Checks.Tests/Checks.Tests.csproj"
        raw = {"id": case_id(project, "One"), "outcome": "Passed"}
        inventory = replay.build_inventory([raw], {project})
        evidence = {
            "snapshot": "base",
            "historical": False,
            "path": "src/Checks.cs",
            "line": 8,
            "status": "covered",
            "complete": True,
            "problems": [],
            "method": "Example.Tests.Checks.One()",
            "methods": ["Example.Tests.Checks.One()"],
            "mappings": [
                {
                    "path": "src/Checks.cs",
                    "method": "Example.Tests.Checks.One()",
                    "target": f"{project}|net10.0",
                }
            ],
            "cases": [
                {
                    "id": raw["id"],
                    "partial": False,
                    "path": "src/Checks.cs",
                    "method": "Example.Tests.Checks.One()",
                    "target": f"{project}|net10.0",
                }
            ],
        }
        self.assertEqual(
            replay.assess_coverage(evidence, "other", inventory, "src/Checks.cs", 8)[
                "state"
            ],
            "stale",
        )
        incomplete = dict(evidence, complete=False)
        self.assertEqual(
            replay.assess_coverage(incomplete, "base", inventory, "src/Checks.cs", 8)[
                "state"
            ],
            "partial",
        )
        ambiguous = dict(evidence, cases=[evidence["cases"][0], evidence["cases"][0]])
        self.assertEqual(
            replay.assess_coverage(ambiguous, "base", inventory, "src/Checks.cs", 8)[
                "state"
            ],
            "ambiguous",
        )
        mismatch = dict(
            evidence,
            cases=[
                dict(
                    evidence["cases"][0],
                    target="tests/Other.Tests/Other.Tests.csproj|net10.0",
                )
            ],
        )
        self.assertEqual(
            replay.assess_coverage(mismatch, "base", inventory, "src/Checks.cs", 8)[
                "state"
            ],
            "mismatched",
        )

    def test_agentct_covering_command_uses_only_the_root_option(self):
        root = Path("/tmp/fixture")
        home = Path("/tmp/private-agentct")
        with patch.object(
            replay, "run_process", return_value={"stdout": '{"exitCode":0}'}
        ) as run:
            replay.call_agentct(
                Path("agentct.dll"),
                "covering",
                root,
                home,
                "src/A.cs",
                "--line",
                "3",
                "--root",
                str(root),
            )
        self.assertEqual(
            run.call_args.args[0],
            [
                "dotnet",
                "agentct.dll",
                "covering",
                "src/A.cs",
                "--line",
                "3",
                "--root",
                "/tmp/fixture",
            ],
        )

    def test_binding_distinguishes_instrumented_and_independent_runner_settings(self):
        project = "tests/Checks.Tests/Checks.Tests.csproj"
        raw = {"id": case_id(project, "One"), "outcome": "Passed"}
        inventory = replay.build_inventory([raw], {project})
        environment = {
            "dotnet_sdk": "10.0.115",
            "python": "3.13.1",
            "agentct_revision": "9f70c39",
            "agentct_dll_sha256": "agentct-hash",
            "code_kb_sha256": "milestone1-hash",
            "frozen_code_kb_sha256": "frozen-hash",
            "frozen_code_kb_revision": "frozen-revision",
            "julie_sha256": "julie-hash",
        }
        binding = replay.make_binding(
            Path("/tmp/fixture"),
            "base-head",
            "base-content",
            "base-snapshot",
            {
                "source": "src/Checks.cs",
                "line": 8,
                "id": "case",
                "test": "Example.Tests.Checks.One",
            },
            environment,
            inventory,
        )
        self.assertEqual(binding["settings"]["agentct"]["configuration"], "Release")
        self.assertEqual(
            binding["settings"]["independent_truth"]["configuration"], "Debug"
        )
        self.assertEqual(binding["tool_versions"]["code_kb_sha256"], "milestone1-hash")
        self.assertEqual(
            binding["tool_versions"]["frozen_code_kb_sha256"], "frozen-hash"
        )

    def test_component_coverage_remains_broader_than_method_coverage(self):
        project = "tests/Checks.Tests/Checks.Tests.csproj"
        rows = [
            {"id": case_id(project, "ComponentTest"), "outcome": "Passed"},
            {"id": case_id(project, "DirectTest"), "outcome": "Passed"},
        ]
        component = {
            "case_id": rows[0]["id"],
            "project": project,
            "evidence": "component",
        }
        method = {"case_id": rows[1]["id"], "project": project, "evidence": "method"}
        self.assertEqual(
            [row["case_id"] for row in replay.rank_coverage([component, method], 2)],
            [rows[1]["id"], rows[0]["id"]],
        )

    def test_replay_ranking_only_reorders_cases_inside_the_static_evidence_tier(self):
        rows = [
            {
                "case_id": "a",
                "project": "tests/A.Tests/A.csproj",
                "tier": 0,
                "evidence_tier_known": True,
            },
            {
                "case_id": "b",
                "project": "tests/B.Tests/B.csproj",
                "tier": 0,
                "evidence_tier_known": True,
            },
            {
                "case_id": "c",
                "project": "tests/C.Tests/C.csproj",
                "tier": 1,
                "evidence_tier_known": True,
            },
        ]
        ranked = replay.rank_replay(rows, {"b", "c", "outside-static-set"}, 3)
        self.assertEqual([row["case_id"] for row in ranked], ["b", "a", "c"])

    def test_static_order_survives_mixed_known_and_unknown_tiers(self):
        project = "tests/Checks.Tests/Checks.Tests.csproj"
        names = ["First", "Second", "Third", "Fourth", "Fifth"]
        commands = [
            f"cd tests/Checks.Tests && dotnet test --filter 'FullyQualifiedName=Example.Tests.Checks.{name}'"
            for name in names
        ]
        inventory = replay.build_inventory(
            [{"id": case_id(project, name), "outcome": "Passed"} for name in names],
            {project},
        )
        report = {
            "tests": commands,
            "findings": [
                {
                    "tests": [
                        {
                            "command": commands[0],
                            "reason": "direct call or use of first",
                        }
                    ]
                },
                {
                    "tests": [
                        {
                            "command": commands[1],
                            "reason": "reaches second through a caller",
                        }
                    ]
                },
                {
                    "tests": [
                        {
                            "command": commands[2],
                            "reason": "direct call or use of third",
                        }
                    ]
                },
            ],
        }
        ordered, uncommanded = replay.report_commands(report)
        candidates, records = replay.command_candidates(
            ordered, inventory, {project}, replay.evidence_tiers(report)
        )
        static = replay.rank_static(candidates, 5)
        replayed_no_hits = replay.rank_replay(candidates, set(), 5)
        replayed_with_mixed_hits = replay.rank_replay(
            candidates,
            {case_id(project, "Third"), case_id(project, "Fifth")},
            5,
        )
        case_ids = [case_id(project, name) for name in names]
        self.assertFalse(uncommanded)
        self.assertEqual(ordered, commands)
        self.assertEqual([row["case_id"] for row in static], case_ids)
        self.assertEqual(
            [row["case_id"] for row in replayed_no_hits],
            case_ids,
        )
        self.assertEqual(
            [row["case_id"] for row in replayed_with_mixed_hits],
            [case_ids[2], case_ids[1], case_ids[0], case_ids[3], case_ids[4]],
        )
        self.assertEqual(
            [record["evidence_tier_known"] for record in records],
            [True, True, True, False, False],
        )
        self.assertEqual(
            [candidate["evidence_tier_known"] for candidate in candidates],
            [True, True, True, False, False],
        )

    def test_report_order_is_the_static_arm_and_replay_breaks_known_ties(self):
        project = "tests/Checks.Tests/Checks.Tests.csproj"
        commands = [
            "cd tests/Checks.Tests && dotnet test --filter 'FullyQualifiedName=Example.Tests.Checks.First'",
            "cd tests/Checks.Tests && dotnet test --filter 'FullyQualifiedName=Example.Tests.Checks.Second'",
            "cd tests/Checks.Tests && dotnet test --filter 'FullyQualifiedName=Example.Tests.Checks.Third'",
        ]
        inventory = replay.build_inventory(
            [
                {"id": case_id(project, "First"), "outcome": "Passed"},
                {"id": case_id(project, "Second"), "outcome": "Passed"},
                {"id": case_id(project, "Third"), "outcome": "Passed"},
            ],
            {project},
        )
        report = {
            "tests": commands,
            "findings": [
                {
                    "tests": [
                        {
                            "command": commands[0],
                            "reason": "direct call or use of first",
                        }
                    ]
                },
                {
                    "tests": [
                        {
                            "command": commands[1],
                            "reason": "direct call or use of second",
                        }
                    ]
                },
                {
                    "tests": [
                        {
                            "command": commands[2],
                            "reason": "reaches third through a caller",
                        }
                    ]
                },
                {
                    "tests": [
                        {
                            "command": "cd tests/Checks.Tests && dotnet test --filter 'FullyQualifiedName=Example.Tests.Checks.NotListed'",
                            "reason": "direct call or use of unlisted",
                        }
                    ]
                },
            ],
        }
        ordered, uncommanded = replay.report_commands(report)
        candidates, records = replay.command_candidates(
            ordered, inventory, {project}, replay.evidence_tiers(report)
        )
        static = replay.rank_static(candidates, 3)
        replayed_no_hits = replay.rank_replay(candidates, set(), 3)
        replayed_with_hit = replay.rank_replay(
            candidates, {case_id(project, "Second")}, 3
        )
        self.assertFalse(uncommanded)
        self.assertEqual(ordered, commands)
        self.assertEqual(
            [row["case_id"] for row in static],
            [
                case_id(project, "First"),
                case_id(project, "Second"),
                case_id(project, "Third"),
            ],
        )
        self.assertEqual(
            [row["case_id"] for row in replayed_no_hits],
            [row["case_id"] for row in static],
        )
        self.assertEqual(
            [row["case_id"] for row in replayed_with_hit],
            [
                case_id(project, "Second"),
                case_id(project, "First"),
                case_id(project, "Third"),
            ],
        )
        self.assertEqual(
            [record["evidence_tier_known"] for record in records], [True, True, True]
        )

    def test_cd_wrapper_fails_closed_for_unknown_paths_and_extra_shell_syntax(self):
        project = "tests/Checks.Tests/Checks.Tests.csproj"
        raw = {"id": case_id(project, "One"), "outcome": "Passed"}
        inventory = replay.build_inventory([raw], {project})
        unknown = replay.resolve_command(
            "cd tests/Other.Tests && dotnet test", inventory, {project}
        )
        shell = replay.resolve_command(
            "cd tests/Checks.Tests && dotnet test && echo unsafe", inventory, {project}
        )
        self.assertEqual(unknown["state"], "unlisted")
        self.assertEqual(shell["state"], "rejected")

    def test_trx_reader_preserves_actual_ambiguous_filter_membership(self):
        project = "tests/Checks.Tests/Checks.Tests.csproj"
        ids = [
            case_id(
                project,
                "FilterCollision",
                "Example.Tests.Checks.FilterCollision(value: 2)",
            ),
            case_id(
                project,
                "FilterCollision",
                "Example.Tests.Checks.FilterCollision(value: 20)",
            ),
        ]
        inventory = replay.build_inventory(
            [{"id": item, "outcome": "Passed"} for item in ids], {project}
        )
        with tempfile.TemporaryDirectory() as folder:
            trx = Path(folder) / "run.trx"
            trx.write_text(
                '<TestRun xmlns="http://microsoft.com/schemas/VisualStudio/TeamTest/2010"><Results>'
                '<UnitTestResult testName="Example.Tests.Checks.FilterCollision(value: 2)" outcome="Passed" />'
                '<UnitTestResult testName="Example.Tests.Checks.FilterCollision(value: 20)" outcome="Passed" />'
                "</Results></TestRun>",
                encoding="utf-8",
            )
            results, unknown = replay.read_trx(trx, project, inventory)
        self.assertEqual(set(results), set(ids))
        self.assertFalse(unknown)


if __name__ == "__main__":
    unittest.main()
