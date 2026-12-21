# Explicit change verification · 2026-12-21

This is the V0 freeze for the [replay gate](../../docs/plans/2026-12-21-verification-evaluation.md#explicit-check-replay-gate). Only explicit checks are candidates here. No host, model, plugin configuration, or navigation defaults change.

## Fixed inputs

- Compare code-kb 3.1.0 from e92c126 (Linux x86_64 executable SHA-256 `724c9f5b728fba7a2272ea6169132a6aa68d7ca8d85f524b721123e0f7d4041e`) with a locked release build. The plan commit d91de2e adds documentation and memory only.
- Use Julie 3.14.0 from 54051873 for both arms, SHA-256 `1d1d8c8392b2846ef186a797fd84e01ee84149bd797ef672b30eb0c45ecdf077`, extraction level `references`. Give each repository its own index. Set `CODE_KB_NO_TELEMETRY=1`.
- This host runs Linux 7.3.9-300.fc45.x86_64, Git 2.56.1, Cargo 1.100.1, Python 3.15.3 and .NET SDK 10.0.115. Case reports record any isolated runtimes.
- Use the [development cases](../../docs/plans/2026-12-21-verification-evaluation.md#development-cases) exactly as specified. Recreate tracked snapshots in private disposable repositories. Hash patched contents before running the evaluator. Keep real test results separate from static evidence, suggested commands, the exit code with `--fail-on-proven` and Stop. Never use the historical campaigns as confirmation inputs.
- Inventory all 42 languages including configuration and data. Distinguish declared metadata, actual observations and verified behavior. A missing row or unsupported consumer supplies no evidence of safety.

## Blind comparison

A separate worker owns the unseen corpus. Freeze source inputs, patches, grading and failing witnesses independently before tuning. Keep raw inputs outside version control. Use three groups of eight faults and sixteen clean controls, at least four language families in total. Keep intentionally removed contracts, updated consumers and unrelated edits in the valid denominator.

Score the selected executable once. A useful finding must name the expected subject, change and source location. A fallback or a shape alone earns zero. A correct observation that needlessly interrupts a valid edit counts as noise. Review disputes against source and test evidence with two readers before exposing totals. Keep misses, unsupported cases and inconclusive runs. Count failing tests in the first three suggestions out of 24 separately. Report useful diffs and useful individual findings over all alerted diffs and findings respectively.

Pass only with every mandatory development check, at least six useful hits in **each** group, at most two noisy valid diffs out of 48, no new false blocks and all baseline proven catches preserved. A failure rejects the combined candidate. Keep development work and report the failure. Any revised candidate requires fresh confirmation inputs.

## Timing and memory

Interleave the binaries on the same fixed clean, small, mixed and cut-triggering diffs. Use 30 warm checks per binary and fixture, plus three fresh-index runs per binary and repository. Record each cold time, warm median and p95, peak and retained live server memory, unchecked work and output bytes. Investigate p95 growth over the larger of 20% and 100 ms or sustained retained growth. Keep the same timeouts. Treat these as local checks only.

The hard product limits stay at 200 files, 30 changed subjects, 20 seconds to start a step and 50 retained commands. Existing shape checks have priority. Report partial evidence and keep every advisory out of the blocking policy.
