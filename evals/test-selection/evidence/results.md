# Test selection on the locked projects

The second research build selected all eight failing tests and all eight relevant passing edits.
The released extractor selected six of each. Keep the research changes local.
The [locked inputs](inputs.json) did not change. This follow-up repeats known cases.
The original independent results follow below.

## Follow-up on Phoebe, 2026-12-23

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

The [protocol](protocol.md) includes the replay commands. The release pin stays at 3.15.0.
The research extractor needs a verified upstream release before distribution.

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
