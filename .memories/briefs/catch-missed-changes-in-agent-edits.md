---
id: catch-missed-changes-in-agent-edits
title: Catch missed changes in agent edits
status: active
created: 2026-12-21T20:46:44.697Z
updated: 2026-12-22T03:43:24.074Z
tags:
  - project-direction
  - change-verification
  - agent-outcomes
---

## Product direction

An editing agent should learn what it missed, which consumer depends on the change and which test would check it. Keep the seven existing tools, CLI parity, explicit project_root, bounded SQLite reads, Windows support and all pinned languages. Julie owns syntax facts. code-kb owns evidence linking an edit to a consumer. Goldfish and Razorback remain independent. Preserve the proven-only Stop policy and CLI exits.

## Decisions

The November navigation trial matched native acceptance and used more calls. Two local warning trials on feat/change-verification failed their gates. Keep those experiments closed. The independent diff selector on feat/test-selection also failed. See evals/test-selection/results.md on that branch. The best version reproduced 5 of 24 faults within three commands, made unsupported claims on three answers and did not save median elapsed time on real projects. Keep the released defaults, hooks and routing. No rollout was approved.

## What would change the decision

The existing impact order already retrieved a failing name in the first three on 14 faults. Expanded discovery found a name somewhere in 16, with no supported command for 11 of them. Continuing this line of work would require evidence connecting a test to the exact operation, a validated runner scope and lower overhead. A setup call does not prove the requested endpoint or component behavior. Use the old trials only as development evidence. Test any revised approach on an independent set with actual command execution, passing controls and time including full-suite fallback. Never tune on the closed tasks.

The original direction is in docs/plans/2026-12-21-change-verification.md. The local studies give no authorization for installation changes, model campaigns, publication or releases.
