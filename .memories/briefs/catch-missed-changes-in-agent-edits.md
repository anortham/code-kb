---
id: catch-missed-changes-in-agent-edits
title: "code-kb: maintenance only after the December benchmarks"
status: active
created: 2026-12-21T20:46:44.697Z
updated: 2026-12-27T22:55:37.000Z
tags:
  - project-direction
  - change-verification
  - agent-outcomes
---

## Product direction

Maintenance only. On 2026-12-27 the owner removed code-kb from every agent on this machine, because the benchmarks showed no meaningful gain in quality, time or tokens. Keep it working for the people who still use it: fix reported bugs and take needed julie-extract updates.

## Decisions

- Do not continue feat/test-selection, feat/change-verification or docs/plans/2026-12-22-test-link-evidence.md. Their trials failed their gates.
- Do not start new features, hooks or routing work to raise adoption.
- Reopen the direction only when the owner asks. A new proposal states the largest possible saving, the pass mark and the stop date before any code.

## Evidence

- Benchmark reports on the owner's machine: ~/.code-kb/reports/benchmark-2026-12-26, short-benchmark-2026-12-27, hard-benchmark-2026-12-27 and session-time-2026-12-27.
- Agents spent about 1% of real session time on search. Answers already scored 96 to 99.9 out of 100 without code-kb.
- Earlier verdict, 2026-11-16: maintenance mode. It was reopened on 2026-12-21, and the new trials failed as well.
