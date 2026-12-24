---
id: catch-missed-changes-in-agent-edits
title: Catch missed changes in agent edits
status: active
created: 2026-12-21T20:46:44.697Z
updated: 2026-12-23T14:37:37.377Z
tags:
  - project-direction
  - change-verification
  - agent-outcomes
---

## Product direction

An editing agent should learn what it missed, which consumer depends on the change and which test would check it. Keep the seven existing tools, CLI parity, explicit project_root, bounded SQLite reads, Windows support and all pinned languages. Julie owns syntax facts. code-kb owns evidence linking an edit to a consumer. Goldfish and Razorback remain independent. Preserve the proven-only Stop policy and CLI exits.

## Decisions

The November navigation trial matched native acceptance and used more calls. Two local warning trials on feat/change-verification failed their gates. Keep those experiments closed. The independent diff selector on feat/test-selection also failed. See evals/test-selection/results.md on that branch. The best version reproduced 5 of 24 faults within three commands, made unsupported claims on three answers and did not save median elapsed time on real projects. Keep the released defaults, hooks and routing. No rollout was approved.

## Current research direction

Continue on feat/test-selection. Julie 3.15.0 is integrated on main and this branch. The closed 3.14 study found a failing name somewhere on 16 faults, including 11 without an executable recommendation. The diagnosis confirmed the failing methods. Eight lacked sufficient evidence linking the edit to the test and three had direct links but no detected Node runner. One of the eight also needs runner support.

Prioritize proving the exact implementation and changed value while preserving the command threshold. The Python stub issue still reproduces on 3.15. The implementation plan is docs/plans/2026-12-22-test-link-evidence.md. Work on it has not started. See evals/test-selection/diagnosis/results.md and docs/plans/2026-12-21-change-verification.md.

## Success criteria

Keep the old trials closed. Require new exact top-three hits on fresh unseen projects with no lost baseline hits, wrong identities, unsupported claims or commands on unlinked controls. Verify real runner membership, relevant passing edits, fallback time, bounded costs and Windows behavior. A setup call alone cannot prove the affected behavior. Preserve release defaults pending a separate product decision.
