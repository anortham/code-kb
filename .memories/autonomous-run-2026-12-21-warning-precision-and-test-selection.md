# Warning precision and test selection

**Complete locally. The combined candidate failed its rollout criteria.** All six tasks in the [plan](../docs/plans/2026-12-21-warning-precision-and-test-selection.md) and all five batches are complete. See the [trial results](../evals/change-verification/precision/results.md) and [AgentCt study](../evals/change-verification/precision/agentct.md). The run started around 23:05 UTC on 21 December 2026 and finished around 00:43 UTC on 22 December.

## What changed

- P0 froze the protocol, input hashes and independent command checks in `e1fde81`. The Node escaping repair in `aa77674` preserved both baselines' recorded case memberships.
- P1 separated reviews, observations and paired updates in `1e38760`. P3 added bounded test selection through declaring types and surviving registration functions in `f556221`.
- P4 used resolved Python property reads and preserved assertions to recognize a paired update in `2dd224a`. The same commit froze the product. A remaining conflicting read prevents a discount. No private confirmation case earned this discount.
- P2 compared prior coverage, static selection and their combination on six .NET edits in `2a66046`. A clean end-to-end repeat verified all 21 static commands after correcting Git path parsing and directory-prefixed test commands. The full affected set needed all 32 cases each time.
- P5 scored the frozen executable once. The top three commands reached 12/24 failures, up from 8/24. Unnecessary instructions fell from 21 to 13 of 48, above the limit of two. There were no new false blocks. Ten genuine failures received observations in place of reviews. Keep both comparisons closed and preserve the original thresholds.

## Review and verification

Two independent readers assessed 216 non-base answers and reconciled instruction judgments before seeing totals. This was evaluation of the outputs. No external-model review or campaign was requested or run. Campaign rounds and external invocations were both zero. There are no campaign findings to triage.

- Linux passed 2,577 Rust tests, 382 Python tests, 22 plugin tests, build, formatting, Clippy, packaging and guideline equality.
- Windows NTFS passed 191 distinct targeted tests. One hit the time budget during the first batch and passed alone with the same budget. The VM is shut off. macOS was unverified.
- The public examples preserved the proven callers and the repair. Two Vue ambiguities and the NodaTime purity miss remain. The performance report preserves the initial live latency spike and the interleaved diagnostic.
- The private inputs, raw runs and traces stay under the ignored `target/precision` directory. Replaying those tasks cannot establish a new improvement.

## Source control and next experiment

The owner authorized implementation and local commits only. No push, PR, merge, release, plugin install or defaults change. Work remains together on `feat/change-verification` in `/home/murphy/source/code-kb/.worktrees/change-verification`. The main checkout remains at `d91de2e`. AgentCt remains at `9f70c39`. The separate Windows transfer copy holds the frozen source only. No task changes are stranded.

The changes since `0c4127e` cover core edit checking and formatting, tests for core and both interfaces, evaluator scripts and fixtures, documentation and memory. Use `git diff --stat 0c4127e..HEAD` for the file list. Keep the branch for comparison. No implementation blocker remains.

A future trial should isolate test selection, require evidence for the affected member or HTTP operation and use new independent edits. Leave prior coverage offline.
