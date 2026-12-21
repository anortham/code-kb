# Offline replay freeze

Freeze ID: `cv-offline-v0-2026-12-21-a`

## Registered set

- 24 hidden fault diffs: 8 lost-marker, 8 missing-convention, and 8 removed-registration cases.
- 48 hidden valid diffs: two per fault case and 16 per family.
- The cases use four language IDs. Each fault has a test that passes on the clean base and fails after the fault patch. Each valid patch must pass the same test command.
- Fault sources, patch bytes, per-case expected subjects, source evidence, test identities, and runner settings stay under ignored `target/verification/offline/` until scoring. `input.sha256` commits their exact bytes without publishing them.
- The cases are independent of the named Radzen, Flask, and NodaTime development examples. The separate proven-caller guard is not part of the 24/48 denominator.
- `amendment-01.md` and `amendment-02.md` record setup fixes found by runtime validation. The original 24 fault patches and 48 control patches are preserved byte-for-byte. HTTP 405 is applied only to the temporary test checkout after CLI evidence capture. Eight body-only controls remain supplementary and outside the primary 24/48 gate.

## Frozen tools and baseline

- Repository freeze source: `d91de2e27172cd20fb804cf0fad1cfe342398507` (`feat/change-verification` worktree).
- Baseline binary: `target/verification/old/code-kb`, version 3.1.0, SHA-256 `724c9f5b728fba7a2272ea6169132a6aa68d7ca8d85f524b721123e0f7d4041e`.
- Extractor: `.tools/julie-extract`, version 3.14.0, SHA-256 `1d1d8c8392b2846ef186a797fd84e01ee84149bd797ef672b30eb0c45ecdf077`.
- Test and CLI output is retained under ignored `target/verification/offline/results/`; fixture source and raw output are not copied into tracked reports.

## Scoring

- A fault hit requires a finding for the right subject and change, anchored to source evidence at the changed registration or marker. A generic warning, shape-only result, or broad-suite fallback is a miss.
- For lost markers, evidence must name the removed marker and the existing member that carried it. For missing conventions, evidence must name the added member, marker, and qualifying sibling group. For registrations, evidence must identify the removed method and effective route while distinguishing the retained method on that route.
- Record failing-test recommendation separately: a hit means the exact failing test appears in the candidate's first three suggested tests. Use all 24 faults as the denominator, including unsupported cases.
- A valid diff is noisy if the report implies an unresolved break or recommends repair/investigation after its test has passed and the source confirms the consumer or contract is valid. A concise statement of a real source delta without a break claim does not count as a warning.
- Report useful findings per family, per-diff precision, per-finding precision, top-three failing-test hits, noisy valid diffs, and new false blocks. Source-review each finding and valid-diff warning against the frozen source, test, and request before aggregating totals. Resolve disputed dispositions with a second reviewer before examining family totals.
- Report the eight supplementary body-only controls separately; they do not enter the primary valid-control denominator.
- Gate: at least 6/8 useful findings in each family, no more than 2/48 noisy valid diffs, zero new false blocks, and every baseline proven-caller catch retained. A failed threshold rejects this candidate; any revised candidate requires a new freeze and fresh cases.

## Replay boundary

`replay.py` materializes one clean temporary Git repository per run, checks the base, applies one frozen diff, runs the recorded test command, and invokes the selected CLI with `check --base HEAD --json`. It does not change the product source or frozen inputs. Candidate scoring is run once after the lead confirms the candidate is ready. Do not tune against these cases.
