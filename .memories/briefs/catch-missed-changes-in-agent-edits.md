---
id: catch-missed-changes-in-agent-edits
title: Catch missed changes in agent edits
status: active
created: 2026-12-21T20:46:44.697Z
updated: 2026-12-22T00:42:11.098Z
tags:
  - project-direction
  - change-verification
  - agent-outcomes
---

## Product direction

Editing agents should be able to ask what changed, which consumer depends on it and which test verifies that concern. Keep Goldfish responsible for intent, Razorback for workflow and code-kb for indexed worktree evidence. Preserve all seven tools, bounded SQLite queries, CLI parity, worktree isolation, proven-only Stop, Windows and all pinned languages.

## Milestone 1 result

The owner requested V0–V2. Implemented the explicit check on feat/change-verification. See docs/plans/2026-12-21-change-verification.md and evals/change-verification/results.md. The frozen candidate 75801ce failed its promotion rule. It caught 4/8 marker losses and raised unnecessary alerts on 12/48 valid diffs. Only one additional failing test was named in the first three. Counting the duplicate once does not change the decision. Do not promote the combined candidate. Keep release defaults untouched.

## Second explicit check trial

All six follow-up tasks are complete on the same local branch. See evals/change-verification/precision/results.md. Frozen build 2dd224a improved the first three specific commands from 8/24 to 12/24 on fresh tasks without losing earlier hits. It still interrupted 13/48 valid edits, missed all eight useful registration reviews and reduced ten genuine warnings to observations. Keep the combined candidate off the release path. Historical AgentCt coverage added no top-three hits on six separate .NET edits.

## Next decision

Evaluate selection separately from warning policy on new independent tasks. Focus on evidence that a test exercises the changed operation, including the actual HTTP method and endpoint. Test whether a migrated consumer still has an unmet expectation before suppressing a review. Both prior comparisons are closed. Keep AgentCt offline. Later milestones, automated delivery and agent trials remain deferred. No change to plugin installs, extractor pin or releases was requested.
