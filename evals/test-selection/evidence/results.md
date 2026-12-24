# Test selection on the locked projects

## Windows latency targets, 2026-12-23

Both builds used Julie 3.16.0 on the same machine. The targets were 100 ms for the median
and 140 ms for the 95th percentile of warm test selection calls.
Each build ran 120 warm calls across [round one](replays/goal-pair-1.jsonl),
[round two](replays/goal-pair-2.jsonl) and [round three](replays/goal-pair-3.jsonl).
All 288 live answers, including first calls, matched the CLI.

| Build | Median, ms | 95th percentile, ms | Largest final working set, MiB |
|---|---:|---:|---:|
| Before, `764e802` | 111 | 169 | 18.50 |
| After, `e3b3f7e` | 76 | 124 | 18.22 |

The median fell 32% and the 95th percentile fell 27%. All eight project medians improved.
The slowest case was the Python field, down from 169 to 122 ms.
The caller walk now uses the same prepared receiver query as the reference report.
Direct calls and constructor calls also share one pending-call check.

On Windows x64, the standard Git installation can run the underlying executable directly.
The shortcut checks the executable search order, installation layout and home directory.
Other layouts use the normal Git launcher. These timings apply to the tested Windows setup.

The [locked replay](replays/holdout-goal.jsonl) selected the correct test for all eight faults and all eight passing edits.
No unrelated edit produced a command. Fault selection with fallback took 7.070 seconds.
The full suites alone took 6.785 seconds. These small projects show a query speedup without an overall test time saving.
The nine-project reference evaluation matched the previous scores in every language and split.

The [development replay](replays/development-goal.jsonl) kept all 34 affected tests for both relevant edit types.
The [Go control](replays/color-goal.jsonl) and [Vitest checks](replays/vitest-goal.jsonl) matched the previous results.
All 2,530 workspace tests passed. The Windows plugin suite passed 14 and skipped eight.

Use the [same-release protocol](protocol.md) with these revisions.
The new Windows binary SHA-256 was `08176e0e984471cc9627de7ca178e776b4f0b310076364c04e1d567b62446716`.

## Verified Git overlap and SQLite statement reuse, 2026-12-23

Both Windows builds used Julie 3.16.0. Each ran 120 warm calls across
[round one](replays/confirmed-pair-1.jsonl), [round two](replays/confirmed-pair-2.jsonl)
and [round three](replays/confirmed-pair-3.jsonl). All 288 live answers matched the CLI.

| Build | Median, ms | 95th percentile, ms | Largest final working set, MiB |
|---|---:|---:|---:|
| Before, `bf476c0` | 131 | 193 | 18.58 |
| After, `52802e4` | 108 | 160 | 18.45 |

All eight project medians fell. The Go wrapper fell from 168 to 115 ms.
The Python field fell from 179 to 156 ms and remained the slowest case.
The 95th percentile fell 17%. Use the paired results because machine load varies.

- Git can start a diff from a loose reference while it checks the revision.
  It uses that diff only if Git confirms the exact commit. Other layouts keep the standard lookup.
- In debug tests the reference query took 19 to 38 ms to prepare and under 1 ms to read.
  The new build reuses compiled queries on the request connection. It keeps no open database between requests.
- Internal impact reports skip unused sections and defer runner commands until selection.
  MCP records query and reconciliation times for test selection.
- An initial version computed evidence for rejected rows. Repeated C# checks left more sites unresolved.
  The final version filters those rows in SQLite before computing evidence.

The [locked replay](replays/holdout-confirmed.jsonl) retained all eight fault hits and eight passing hits.
It had no wrong test identities or unrelated commands. Selection with fallback took 8.348 seconds.
Full suites alone took 5.815 seconds on these small projects.
The [development replay](replays/development-confirmed.jsonl) retained all 34 affected identities for both edit types.
The [Go control](replays/color-confirmed.jsonl) and [Vitest checks](replays/vitest-confirmed.jsonl) passed.
All 2,528 Windows workspace tests passed. The plugin suite passed 14 and skipped eight.

The nine-project reference gate matched the baseline scores in every language and split.
Four repeat checks per build on Newtonsoft.Json kept all eight proven sites for `ToString`.
The unresolved count varied from 48 to 111 before and 54 to 110 after under the report time limit.

The new binary SHA-256 was `b37c60d32e5d2c53c99f5bb430797e30b3fe52de9db1312be4bb61fb5d2afe9a`.
Use the [same-release protocol](protocol.md) with the revisions above and a separate output directory.

## Selection and query time after the four fixes, 2026-12-23

The [development replay](replays/development-after.jsonl) selected all 34 affected tests for faults
and all 34 for equivalent edits. The [previous build](replays/development316.jsonl) selected 30 of each.
A single wildcard export and a literal Python `__all__` distinguish the package function from a sibling.
An explicit `node:test` import supports a focused command when the package has no competing runner.
No clean or unrelated edit produced a command across the 30 projects.

The [locked replay](replays/holdout-gaps.jsonl) kept all eight fault hits and all eight passing hits.
It selected no wrong test. The projects and expected identities stayed fixed.
Selection with fallback took 8.945 seconds for the faults. Full suites alone took 6.832 seconds.
The [Go package](replays/color-gaps.jsonl) and [Vitest controls](replays/vitest-gaps.jsonl) also passed.

### Paired Windows queries

Both builds used the published Julie 3.16.0 executable. Each measured 120 warm calls.
The [first](replays/gaps-latency-1.jsonl), [second](replays/gaps-latency-2.jsonl)
and [third](replays/gaps-latency-3.jsonl) rounds alternated build order across projects.
All 288 live answers including the first calls matched the CLI.

| Code-kb | Median, ms | 95th percentile, ms | Largest final working set, MiB |
|---|---:|---:|---:|
| Before, `6f627f2` | 244 | 375 | 17.75 |
| After, `1d19a49` | 146 | 205 | 18.10 |

The 95th percentile fell 45% in this comparison. The earlier run measured 241 ms for the old binary.
Use the paired measurements because machine load varies.
The selector overlaps untracked file discovery with revision lookup.
One Git diff supplies both tracked paths and changed lines. A truncated listing triggers a separate path check.
The new Windows binary has SHA-256 `146d304c2cd74be77ddddbec741905e8539fd9a7c7cce918263ff21fb090bd44`.

All 2,524 Windows workspace tests passed. Both nine-project reference checks passed.
With other tests running, Java had 752 proven sites and C# had 56 more unresolved sites.
The isolated run matched all prior language and split scores, including 766 proven Java sites.

## Published Julie 3.16.0 on Windows, 2026-12-23

The [published build](https://github.com/anortham/julie-extractors/releases/tag/v3.16.0)
selected the right test for all eight faults and all eight relevant passing edits.
Julie 3.15.0 found six of each. Python allocation and JavaScript dispatch account for the two gains.
The [replay](replays/published316.jsonl) had no wrong test identities or commands on unrelated edits.
The [locked projects](inputs.json) did not change. This repeats known cases.

The eight fault checks took 8.117 seconds including fallback. Full suites alone took 6.549 seconds.
These small projects show better selection but no overall time saving.

### Live calls

Each configuration ran 120 warm calls over [round one](replays/pairs316-1.jsonl),
[round two](replays/pairs316-2.jsonl) and [round three](replays/pairs316-3.jsonl).
All 432 live answers, including the first calls, matched the CLI.

| Code-kb and Julie | Median, ms | 95th percentile, ms | Largest final working set, MiB |
|---|---:|---:|---:|
| Original baseline and 3.15.0 | 192 | 403 | 18.66 |
| Previous candidate and 3.15.0 | 195 | 236 | 18.14 |
| Current candidate and 3.16.0 | 197 | 241 | 17.89 |

The new pin adds five milliseconds at the 95th percentile in this run.
The [protocol](protocol.md) and [extractor hashes](julie-releases.json) identify the builds.
The Windows candidate used code-kb at `0783d0e`.
Its SHA-256 was `93e20114c256fa1caa866dcf603b4a4a303c0523b1cebc4eff71d3807d2acd7d`.

### Separate controls

- The [Go control](replays/color316.jsonl) selected only `TestPalette` for both relevant edits.
- All 16 [Vitest selections](replays/vitest316.jsonl) ran only the affected test across four file types and two module formats.
- The [development projects](replays/development316.jsonl) selected 30 of 34 affected test identities for each relevant edit type.
  Two Python alias calls had a competing module. Two Node projects lacked a configured runner.
  No command selected a wrong test or ran on a clean or unrelated edit.
- All 15 corpus checks passed. No call edge or typed receiver call changed.
  One Alamofire search returned different HTML headings with the same score.
- The nine-project reference gate passed. Recall remained below 90% in C#, Java and TypeScript.
- All 2,521 Windows workspace tests passed. The plugin suite passed 14 and skipped eight.

## Earlier research follow-up on Phoebe, 2026-12-23

The released version in this section was Julie 3.15.0.

| Check | Original baseline | Released Julie | Research Julie |
|---|---:|---:|---:|
| Fault hits within three commands | 0/8 | 6/8 | 8/8 |
| Relevant passing edits | 0/8 | 6/8 | 8/8 |
| Wrong identities | 0 | 0 | 0 |
| Commands on unrelated edits | 0 | 0 | 0 |
| Median fault time with fallback, seconds | 1.205 | 1.082 | 1.034 |
| Total fault time with fallback, seconds | 12.077 | 8.284 | 8.867 |
| Full suites alone, seconds | 7.603 | 5.326 | 6.381 |

The [released](replays/recheck-stock.jsonl) and [research](replays/recheck-research.jsonl) replays include the runner results.
The full suites alone took less time on these small projects.
The separate [Go package control](replays/recheck-color.jsonl) retained only `TestPalette` for both relevant edits.
Its ten tests ran for each version. Neither the clean nor the unrelated edit produced a command.

### Live query cost

The [paired replay](replays/recheck-pairs.jsonl) rotates the three configurations on each fault.
The first round included a 723 ms wrapper call with released Julie.
We kept that run and added a [second](replays/recheck-pairs2.jsonl) and [third](replays/recheck-pairs3.jsonl) round.
All 432 live answers matched the CLI. Each column combines 120 warm calls.

| Paired check | Baseline | Released Julie | Research Julie |
|---|---:|---:|---:|
| Median, milliseconds | 188 | 198 | 197 |
| 95th percentile, milliseconds | 406 | 257 | 252 |
| Largest final working set, MiB | 18.96 | 17.89 | 17.86 |

The earlier paired check measured 494 ms for research Julie at the 95th percentile.
The same-run baseline is the best comparison because host load varies.
Six calls per server cannot exclude slow memory growth.

- In a debug trace, SQLite spent about 250 ms preparing the caller query for the inherited field.
  The [empty owner rule](../../../docs/decisions/003-bounded-receiver-evidence.md) avoids that work when no owner resolves.
- A live session keeps up to five previous-file indexes on disk. Each call opens the index read-only.
  A root, revision or extractor change invalidates reuse. The current diff is always fresh.
- Git checks the worktree and resolves the revision in one process.
- The attribute check now compares a changed value with its previous declaration.
  The research build also handles the fraction constructor and the arrow function in the dispatch table.

### Other controls and verification

The [Vitest controls](replays/vitest.jsonl) used build `0887fd5` and Vitest 4.1.12.
Each import form ran in JavaScript, JSX, TypeScript and TSX.
Each selected command ran only the affected test. It failed on the fault and passed on the equivalent edit.
The later Python stub fix does not change the dispatch checks.

The Windows workspace passed 2,519 tests before the last binding changes.
On Linux, 2,560 passed in the first run. Two tests lacked npm and one reached the report time limit.
After installing npm, both affected groups passed with two test threads. They ran 24 and 65 tests.
The final reference and nested receiver suites passed 483 tests on each platform.
Windows passed 46 selection tests per extractor. Linux passed 40 core selection tests with released Julie.
Both release builds, formatting and Clippy passed. The plugin suite passed 22 tests on Linux.
Windows passed 14 plugin tests and skipped eight. Seven harness tests passed.
Julie passed 80 argument and metadata tests, Clippy and the strict language quality check.

The [protocol](protocol.md) includes the replay commands. The pin was 3.15.0 during this comparison.

| Binary | Revision | SHA-256 |
|---|---|---|
| Windows candidate | 93c341e | `6f80b6ecce0fe4c37057c10e53980b0142fcc854bb06c66eb796dd42b7ee8b3c` |
| Linux candidate | 93c341e | `26797d020bd7ec68aa828e74bc411d8af4ef974fa620c9231c38917561c688ca` |
| Windows research Julie | 1cd801ea | `fa4353f25d35901f96432f30c2cdad26214ce6983e94a69453370b0c97b36beb` |

## Original results on Phoebe, 2026-12-23

The [protocol](protocol.md) defines the [eight locked inputs](inputs.json).
Each fault has one failing method. The eight paired edits preserve behavior.
An unrelated edit changes an unused function in each project.

| Check | Baseline | Candidate with released Julie | Candidate with research Julie |
|---|---:|---:|---:|
| Faults caught within three commands | 0/8 | 6/8 | 7/8 |
| Relevant passing edits with an exact command | 0/8 | 5/8 | 5/8 |
| Wrong identities | 0 | 0 | 0 |
| Commands on unrelated edits | 0 | 0 | 0 |
| Commands lost from baseline | 0 | 0 | 0 |
| Median fault time with fallback, seconds | 1.205 | 1.073 | 1.810 |
| Total fault time with fallback, seconds | 12.077 | 9.227 | 14.391 |
| Full suites alone, seconds | 7.603 | 6.506 | 9.020 |
| Warm 95th percentile, milliseconds | 505 | 489 | 807 |
| Largest final working set, MiB | 18.26 | 18.28 | 18.30 |

The CLI and MCP gave the same text for all 144 comparisons.
Each recommended command selected one method. The runner confirmed its identity and outcome.
The baseline gave no exact commands. This makes the separate positive control important.

| Fault | Result |
|---|---|
| Python runtime function with a sibling stub | The direct import reached the implementation. |
| CPython fraction construction | No command. The class defines a custom constructor. The call stayed a name match. |
| Inherited Python field | The field type and factory result reached the same method owner. |
| Renamed Python attribute | The old declaration and the getter read reached the test in two steps. |
| Go point literal | The local type reached the method. |
| Imported Go point literal | The package alias reached the method. |
| Go wrapper | The package function reached the test through the wrapper in two steps. |
| Node dispatch | Only the research extractor linked the literal to the changed key. The other key stayed unproven. |

The passing attribute edit kept the name. The passing dispatch edit changed the entry to an arrow function.
Neither produced a command. The fraction case also missed the passing edit.
The comparison counts all three misses.

### Separate positive control

After freezing the candidate, we [locked another project](color.json) before running either binary on it.
It uses the complete Go 1.26.5 `image/color` package and all ten original tests.
Both binaries chose only `TestPalette` for the fault and the equivalent edit.
Both left the clean and unrelated cases empty. This control does not affect the eight-case score.
Use `--color-package` with the baseline and released-extractor candidate commands in the protocol.

### Timing limits

The first runs overlapped other verification work. Full-suite times varied across runs.
The research extractor is a Windows debug build. The released extractor is optimized.
Do not infer a speedup from these measurements. Running the full suite alone was faster on these small projects.
A first probe found extra work on edits to Python methods in files with properties.
The final candidate skips the previous-file scan when no class variable or removal needs it.
The research run still crossed the investigation threshold.

We repeated the live checks after the builds stopped. We rotated the three binaries for each fault.
Each project started with a fresh index. The [paired measurements](replays/paired.jsonl) contain five warm calls per fault.

| Warm check | Baseline | Released Julie | Research Julie |
|---|---:|---:|---:|
| Median, milliseconds | 187 | 195 | 208 |
| 95th percentile, milliseconds | 389 | 445 | 494 |
| Maximum final working set, MiB | 18.90 | 18.29 | 18.30 |

The research increase of 105 ms exceeds the 100 ms investigation threshold.
The two checks that extract the previous file show the largest increases.
The median attribute call rose from 168 to 399 ms. Dispatch rose from 179 to 423 ms.
The fraction case stayed within four milliseconds of the baseline after the filter change.
These samples show no higher peak final working set. They cannot establish long-term stability.
Keep the research build out of the default release pending a cost review.

## Verification and scope

- Windows and Linux used Rust 1.97.1. The full workspace passed 2,514 tests on Windows and 2,557 on Linux.
- These full runs preceded the last Go replacement guard. The targeted runs below include that guard.
- The final Windows selection suite passed 41 tests with each extractor. The Go reference and receiver checks passed 26 tests.
- Linux passed 43 selection tests and all 483 reference and nested receiver tests on the final candidate.
- Release builds, formatting and Clippy passed on both platforms. Linux passed all 22 plugin tests. Windows passed 14 and skipped eight.
- The extractor passed 77 argument tests, Clippy and the strict language quality check. The replay harness passed six tests.
- The independent inputs use three full library files and five synthetic projects. The extra package control is separate.
- The published 3.15.0 archive does not emit the new facts. A verified upstream release is required for distribution.
- The extractor test covers JavaScript, JSX, TypeScript and TSX. The CommonJS development probe selected the right key in JavaScript and JSX.
- The same probe produced no selection in TypeScript or TSX. ES imports gave locations without proof. No runner execution was verified for JSX, TypeScript or TSX.
- See [language coverage](../../../docs/language-support.md) for other limits. The study does not certify equivalent constructs across all 42 languages.

## Reproduction

The [recorded replays](replays/) contain the selected identity, reason, evidence, timings and runner membership.
Run the following command from the project root.

```sh
python -B scripts/selection_audit.py evals/test-selection/evidence/replays/base-timed.jsonl evals/test-selection/evidence/replays/verified-stock.jsonl evals/test-selection/evidence/replays/verified-research.jsonl
```

| Binary | Revision | SHA-256 |
|---|---|---|
| Windows baseline | a956c53 | `9e89ecce5a3b3ba3a15b72658a7ddfced5fc024a9e89182f37cd580bfd19e70c` |
| Windows candidate | 96130f3 | `588ab5d2f740a5d7182e8c51ac5e8e573d9d781e04de0711170df2db85387c12` |
| Linux candidate | 96130f3 | `60c1906984302e83ae6b314c1703cb63a99de610f9b8b1b6271e731ccb7b1ea9` |
| Windows Julie | 3.15.0 | `c670d045732fa03ecbfac16859ff0668842003e62564f13587b21defad6c64e3` |
| Linux Julie | 3.15.0 | `3a8f2a6f0e0a3dfbd05ca5c422de701ce52ac06bde8063e48bba85d217d089fc` |
| Windows research Julie | 74493966 | `2319eee54d0430a1174845bb5a607c9a01927a697dea68a48e7de4ab36dd923e` |
