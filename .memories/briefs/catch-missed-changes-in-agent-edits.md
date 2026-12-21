---
id: catch-missed-changes-in-agent-edits
title: Catch missed changes in agent edits
status: active
created: 2026-12-21T20:46:44.697Z
updated: 2026-12-21T20:46:44.697Z
tags:
  - project-direction
  - change-verification
  - agent-outcomes
---

## Product direction

The owner endorsed a pivot toward change verification and asked for a plan on 2026-12-21. The question for an editing agent is what it missed, which consumer depends on the change and which test would check it. Keep all seven navigation and verification tools, CLI parity, absolute project_root, bounded SQLite reads, Windows and all pinned languages.

## Proposed first milestone

See docs/plans/2026-12-21-change-verification.md and docs/plans/2026-12-21-verification-evaluation.md. First prove explicit check_edit findings on the current Julie 3.14.0 pin. Test lost annotations, new-member conventions and removed route registrations against real broken and valid changes. Preserve proven-only Stop policy and CLI exit behavior. Test optional navigation and nonblocking automatic delivery in isolated profiles before choosing defaults. Julie owns syntax facts. Keep ownership proof in code-kb and Goldfish and Razorback independent.

## Decision evidence

The November trial (hooks disabled) matched native acceptance and used more calls. Its data and the Radzen and Flask examples are for development. Compare fresh agent edits, missed regressions, unnecessary interruptions, repair rounds and end-to-end latency before promotion. Keep incomplete coverage visible.

## Authority

Planning only. The proposed thresholds and rollout are pending review. There is no authorization here to start implementation, dispatch experiments, change installations, push or release. Historical approvals do not carry over.
