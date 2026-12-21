# Milestone 1 · Explicit change verification

**Decision · Keep the combined candidate off the default branch.** The locked binary found 4 of 8 marker losses, below the required 6. It raised an advisory on 12 of 48 valid diffs, above the allowed 2. All 8 convention additions and all 8 HTTP removals in the registered set were detected. The first three suggestions in the full report named the failing test on 4 of 24 faults. The baseline already found 3 of those. One additional failing test was linked directly to a new finding.

The main problem is intent. The noisy controls deliberately changed the published contract and updated its test. The checker still emphasized the lost marker or registration. Those changes genuinely happened, but asking the agent to investigate them again created noise. The Radzen test that sets `Stars` was useful evidence for a property that lost its component contract.

**Limit on the evidence.** The 24 registered entries do not represent 24 independent tasks. Two convention entries are byte-for-byte identical and several others are template variants. Keep the registered denominator. Counting the duplicate once gives 19 useful alerts among 23 distinct fault inputs, 12 noisy valid edits among 46 and 3 top-three failing tests compared with the baseline’s 2. Neither version passes. Eight HTTP controls also needed a test-only status correction [after CLI capture](offline/amendment-02.md). Even excluding those controls as a sensitivity check, four noisy valid edits remain.

## What changed

`code-kb check` and MCP `check_edit` compare the selected Git base with the current worktree. They can now show lost contract markers, missing conventions on additions and lost HTTP registrations. Each advisory carries source locations and a reason. The check recommends tests where the index has a link. The agent decides whether to run them. See the [report contract](../../docs/edit-check.md#advisory-findings).

Existing shape evidence stays separate. Stop still runs only the shape check. This milestone changed no hook, navigation default, install, extractor pin or plugin dependency. It includes no model campaign.

## Evidence

| Question | Evidence |
|---|---|
| What did 3.1.0 miss? | [Frozen public cases](baseline.md) and [replay protocol](protocol.md) |
| Does the new report find the known issues? | [Radzen and Flask](development-results.md) and [NodaTime](nodatime/report.md) |
| What happens on independent edits? | [Frozen inputs and amendments](offline/protocol.md), [old binary](offline/baseline.md) and [scored comparison](offline/results.md) |
| How much work does a check add? | [Paired timings and live server memory](performance/results.md) |
| Which facts can the check use? | [Extractor inventory](coverage.json), [consumer probes](coverage/README.md) and [language limits](../../docs/language-support.md#advisory-checks) |

## Source and reproduction

- Use the [implementation plan](../../docs/plans/2026-12-21-change-verification.md) and its [decision rule](../../docs/plans/2026-12-21-verification-evaluation.md#explicit-check-replay-gate). The development examples measure specific changes. They do not predict agent acceptance or time saved.
- The release build under test is `75801cefb4a6eb1a9260691b70a929a340def598` on Linux x86-64. Its SHA-256 is `f92f6fbbc78b84700fbd62db4e410912807c987d30ddfa4cf545a53895521183`. The comparison binary and Julie hashes are in the [freeze](protocol.md). Both code-kb builds identify as 3.1.0. No version bump or publication took place.
- The initial workspace run found the MCP offset guidance used different capitalization from the existing paging contract. Restored the wording and ran the failing test before rerunning the entire workspace. The only change from `f3f351b` was this help sentence. Only the rebuilt executable was submitted for independent scoring.
- Logs and full traces stay local. Development sources can be recreated from the recorded revisions and patch recipes. The private offline corpus requires its original materialized inputs. The committed hashes identify them but do not reconstruct them.

## Engineering checks

The reviewed Rust source is `75801ce`. No later harness or report edits changed the product. Run logs have UTC start and finish times under `target/verification/`. The Linux workspace run lasted from 21:59:24 to 22:10:59 UTC on 21 December 2026.

| Scope | Result |
|---|---|
| `cargo build --release --locked` | Built the binary identified above. |
| `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` | Passed. |
| `cargo package -p code-kb-core --locked` | Verified the core package at `f3f351b`. The final help edit touched only the CLI. |
| `RUST_TEST_THREADS=2 cargo test --workspace --locked` | Linux x86-64 passed 2,545 tests with zero ignored. Includes CLI/MCP, Stop, malicious paths, worktrees, evidence limits, and the pinned language registry. |
| `python3 -B -m unittest discover -s scripts -p 'test_*.py'` | 330 passed after adding the duplicate-input audit. |
| `python3 -B -m unittest discover -s evals/change-verification/offline -p 'test_replay.py'` | 3 passed with materialized private inputs. |
| `node --test tests/plugin/*.test.cjs`, `cmp AGENTS.md CLAUDE.md` | 22 plugin tests passed and the instructions match. |
| `python3 -B scripts/verification_coverage.py --check --no-details` | Reproduced the 42-language inventory with pinned Julie fixtures. |

### Broader language probes

The [annotation runner](coverage/README.md) exited 1 on two incomplete Vue examples. It passed 41 of 43 checks. The Vue reports named the correct member while disclosing ambiguous ownership or overloads. The corrected probes check the exact member and reject partial evidence, including cuts on conforming controls. The generated Python and F# controls preserve member indentation. The route runner found the expected method and path on 24 of 52 runtime examples with both keys. The other 28 disclosed incomplete evidence. All 67 runtime route resets passed across both registration sets. These are separate development diagnostics. The independent comparison used its original frozen inputs and scoring.

### Windows 11 x86-64

**264 distinct tests passed across the focused runs.** The first MCP run had six failures. All six passed together at the original concurrency after the other suites finished. The Windows run covered the affected targets and selected NTFS cases. Only Linux ran the entire workspace.

The VM reset to its golden snapshot after both sync connections failed. Three read-only installer discs prevented startup after the reset. I ejected them and synced `75801ce` into the NTFS checkout. The guest ran Rust 1.98.0 with the MSVC toolchain. The restore script verified the Julie 3.14.0 archive against the pin. The installed `julie-extract.exe` SHA-256 was `9de1e3089ba62c4395e3c8fe43e1dcd22f247d7b7ab298c6663f2234bc675751`.

The debug CLI had SHA-256 `95ff9f6c8a05be21e916f7c989ba73b3b65245fad878e95fc35debdfca5ab42a`. The core and CLI commands started together at 22:15:18 UTC with `RUST_TEST_THREADS=2`. All 59 core tests passed by 22:27:43. The CLI and Stop hook targets passed 69 and 43 tests respectively. The MCP target passed 49 of 55 on the first run. Three failures printed the server's temporary indexing response. The other assertions concerned signatures, copied worktree data and telemetry. The first CLI command exited 101 before report recovery.

The six failing tests ran again with one test thread. Five passed and the subfolder test received a temporary indexing reply. That test passed alone at 22:33:13. The separately run report recovery target passed all 24 tests with one thread at 22:38:02. The six MCP tests then passed together with two threads at 22:38:50. None of the reruns changed the source or the five-second startup wait. This leaves timing sensitivity on the loaded guest.

The focused `edit_check_test` selection passed all 14 checks at 22:29:37. It covers paths with spaces, Git renames, cleanup, index preservation, file status, base precedence and Stop.

```powershell
cargo test --locked -p code-kb-core --test edit_findings_test --test edit_conventions_test --test edit_registrations_test --test language_conformance_test --test context_conventions_test
cargo test --locked -p code-kb-cli --test cli_test --test mcp_test --test edit_hook_test --test report_recovery_test
cargo test --locked -p code-kb-core --test edit_check_test -- paths_with_spaces_are_checked a_check_leaves_the_main_index_file_and_its_rows_unchanged a_check_removes_its_temporary_folder a_file_renamed_in_git an_untracked_file_is_one_whole_file_diff a_deleted_file_removes_its_symbols a_given_base_wins_over_the_session_base a_session_base_that_git_no_longer_has_falls_back_to_head the_stop_reason a_likely_site_never_blocks_a_stop
```

The retry used the same MCP target with `-- --exact` and the following test names.

- `test_cli_stats_scoped_errors_no_cross_workspace_leak`
- `test_mcp_pinned_db_serves_only_the_launch_root`
- `test_mcp_project_root_drive_casing_and_trailing_slash_variants_reach_the_same_index`
- `test_mcp_project_root_subfolder_answers_from_the_enclosing_project`
- `test_mcp_symbol_id_from_lookup_resolves_in_get_symbol_body_for_the_same_project_root`
- `test_mcp_worktree_auto_copy_fast_path`

After two ACPI shutdown requests the guest was still running. A graceful Windows shutdown closed the remote session and `win-test status` confirmed `shut off` at 22:41:06 UTC.

### Scope limits

The comparison changed no reference proof logic or extractor package. No release checks or deployment ran. The remaining hosted CI targets are Linux ARM64, macOS ARM64 and Windows ARM64. No result is inferred for those targets.

## Before another trial

Run `python3 -B scripts/verification_replay.py audit-inputs --hashes evals/change-verification/offline/input.sha256` to reproduce the exact duplicate. It intentionally exits 1 for this historical inventory. The audit checks the entire base and the fault patch independently of the case name or control patches. Review shared patches and similar tasks manually before freezing a new set.

Prioritize linking marker changes to the affected test or consumer and distinguishing intentional contract migrations. Check whether an existing parser diagnostic outside the edited declaration can be isolated without weakening the stale-data guard. Use this result for diagnosis only. A revised or narrower candidate needs a fresh independent freeze. No host or agent trial follows this result.
