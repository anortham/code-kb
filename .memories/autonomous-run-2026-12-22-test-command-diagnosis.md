# Test command diagnosis

**Complete locally on 22 December 2026 UTC.** The [investigation](../docs/plans/2026-12-22-test-command-diagnosis.md) ran from about 13:55 to 14:41 UTC on `feat/test-selection` at `7cffc19`, in `.worktrees/test-selection`. The approved scope ends with the [aggregate report](../evals/test-selection/diagnosis/results.md) and local evidence. No installation, publication, PR, VM reset, product change or new scoring run was requested. Main at `d91de2e` and the earlier verification branch at `2514a88` remain separate.

## Findings and decisions

- D0 joined 1,111 rows from the archived trial at `d1fcef8`. Checking the owner ruled out two wrong-class pytest matches in each experimental arm. All eleven faults still had genuine matches.
- D1 isolated a manifest-dependent Node runner decision and a separate argument decoding problem. Two fresh module formats showed how a displayed command could exit successfully without running the test. Correct arguments still missed nested titles.
- D2 compared a disposable source export at `7de5cd6`, the frozen S3 binary and the archived reports. All 96 agreed. All 108 eligible withheld commands and all 82 independent Node controls ran exactly. The harness declined the other 34 rows outside a registered module.
- D3 recommends testing a single top-level Node method on fresh projects with an independently bound registration and explicit arguments. Keep the evidence requirement. At most three additional faults were candidates, all synthetic. An unused factory property gave ten direct links to irrelevant tests. The original result remains five hits out of 24.

## Verification and limits

The archive reader landed in local commit `93d1d61`, the runner checks in `2107333` and the trace in `870e7b4`. The lead reviewed the Node fixtures and test-only patch, integrated the archive reader and ran the combined pass. The private directory `target/selection/diagnosis/20261222-1355` contains the logs. The first Node control exposed the escaped end anchor. The initial Rust smoke had no completion event and a subsequent build exposed a moved diagnostic value. Both were fixed before the archive run. A later probe edit was removed, restoring the exact binary hash used for that run.

All 44 focused Python checks passed without skips. Both Rust smoke cases passed. Formatting, lint, patch application, archive integrity, links and whitespace were checked. This was a Linux-only offline investigation. No external review campaign ran. The original study stays closed. Any follow-up implementation requires a separate decision and independent confirmation.
