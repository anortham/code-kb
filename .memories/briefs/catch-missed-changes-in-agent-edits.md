---
id: catch-missed-changes-in-agent-edits
title: Catch missed changes in agent edits
status: active
created: 2026-12-21T20:46:44.697Z
updated: 2026-12-21T22:26:00.584Z
tags:
  - project-direction
  - change-verification
  - agent-outcomes
---

## Product direction

Editing agents should be able to ask what changed, which consumer depends on it and which test verifies that concern. Keep Goldfish responsible for intent, Razorback for workflow and code-kb for indexed worktree evidence. Preserve all seven tools, bounded SQLite queries, CLI parity, worktree isolation, proven-only Stop, Windows and all pinned languages.

## Milestone 1 result

The owner requested V0–V2. Implemented the explicit check on feat/change-verification. See docs/plans/2026-12-21-change-verification.md and evals/change-verification/results.md. The frozen candidate 75801ce failed its promotion rule. It caught 4/8 marker losses and raised unnecessary alerts on 12/48 valid diffs. Only one additional failing test was named in the first three. Counting the duplicate once does not change the decision. Do not promote the combined candidate. Keep release defaults untouched.

## Next decision

Use the spent comparison only for diagnosis. Investigate consumer evidence, intentional migrations and selecting the actual failing test. Any narrower or revised candidate needs new independent tasks, screened for duplicates before freezing. Later milestones, automated delivery and agent trials remain deferred. No change to plugin installs, extractor pin or releases was requested.
