# Development baseline for test selection

These small projects reproduce the missing links in the [evidence plan](../../../docs/plans/2026-12-22-test-link-evidence.md).
They share code and faults. Do not count them as independent evaluation projects.
Keep the [Julie 3.14 trial](../protocol.md) closed.

## Run the checks

Use Git, Python with pytest, Go, Node and the pinned Julie 3.15.0 binary.
On Windows, add `.exe` to the binary path.

```sh
cargo build --locked --release
python -B -m unittest discover -s scripts -p test_selection_evidence.py
python -B scripts/selection_evidence.py target/release/code-kb > target/selection-evidence.jsonl
```

Use the results only after a successful exit and 120 complete records.
Each project gets a temporary Git repository. Each edit starts from the same source.
The index stays in place to exercise normal updates.

- Run the full suite on the original source, a fault, an equivalent edit and an unrelated edit.
- Require the same test identities each time. Reject skips, duplicates, unexpected failures and runner errors.
- Require every affected test to fail only on the fault. The second dispatch key must always pass.
- Ask `blast-radius --tests-only` for its default first page. Keep the complete report, including reasons and missing commands.
- Run each proposed command separately. Match its actual test identities and outcomes to the full suite.
- Check each recommendation against the affected identities. Count unrelated commands and missing proof separately.

The probe uses the existing [runner](../../../scripts/precision_runner.py) and passes arguments directly.
It runs pytest through the current Python interpreter. It disables Go test caching.
For simple Node names, it removes the shell escape before the final dollar sign inside double quotes.
The report keeps the original command. This checks argument membership, not shell portability.

## Observed results on Windows

The release build used revision `1959003` on Phoebe on 2026-12-23.
Python 3.11 used pytest 9.1.1. Go was 1.26.5 and Node was 24.19.0.

| Executable | SHA-256 |
|---|---|
| code-kb | `9e89ecce5a3b3ba3a15b72658a7ddfced5fc024a9e89182f37cd580bfd19e70c` |
| julie-extract | `c670d045732fa03ecbfac16859ff0668842003e62564f13587b21defad6c64e3` |

Eight of 30 project variants produced nine exact commands on the fault.
The same commands ran on equivalent edits. All 18 invocations selected the expected test.
Original sources and unrelated edits produced no commands.

| Change and expected test | Observed link on the fault |
|---|---|
| Python `charge` → `test_direct` and `test_alias` | Both calls had proof. A sibling stub removed both commands. A rival module alone removed only the package alias command. |
| Python `charge` → `subtotal` → `test_direct` | Both steps had proof until the stub was present. |
| Python `Price.total` → `test_price` | A local variable worked with or without a rival. Inline construction gave only a name match. A rival removed that match. |
| Python `Price.total` through inherited `Cart.rate` → `test_price` | Neither a type annotation nor construction proved the field owner. Adding `load` kept only a name match. |
| Python `Price.amount` → property `total` → `test_price` | Renaming the attribute left a location without proof. |
| Go `Price.Total` → `TestPrice` | A local variable worked with or without a rival. Local and imported inline literals gave no command. |
| Go `rates.Total` → `Quote` → `TestPrice` | The wrapper test had no proven path. A rival package removed the lead. |
| Node `prices.normal` → `quote` → `normal` | Both keys shared a handler. Only `normal` failed. Both locations lacked proof with and without a configured runner. |
| Node `quote` → `normal` | Both projects proved the direct call. Only the configured runner gave a command. |

## Boundary

The separate unseen project set still needs a lock before any resolver change.
Include real projects, expected runner identities, passing edits and unrelated controls for each mechanism.
Do not use these development cases to decide whether to ship a change.

## Locked comparison

The [input lock](inputs.json) at `93d8d3f` fixes all source hashes, runner names and test identities.
It covers eight projects and four edits per project. Keep it unchanged.
Use Python 3.11.9 and Go 1.26.5 to supply the original library sources.
Use Node 24.19.0 and pytest 9.1.1 for runner checks.
The probe rejects a different source hash before it runs a command.

Three cases use complete library source files from CPython and Go in small independent projects.
The other five use new code. The projects use focused tests, not the original upstream suites.
The two Go literal cases use the same source file. Count them as two edits of one implementation.
This comparison measures specific call paths. It cannot predict repository-wide savings.

Use a separate output file for each run. Keep the released extractor in `.tools`.
Build the baseline from `a956c53`. Build the candidate from `96130f3`.
For the third run, use the Windows debug build from the [research revision](julie-research.json).
The command verifies the binary hash before use. A different build needs a separate evaluation.
The released pin stays unchanged.

```sh
python -B scripts/selection_holdout.py --binary target/evidence-base.exe > target/base-timed.jsonl
python -B scripts/selection_holdout.py --binary target/verified-code-kb.exe > target/verified-stock.jsonl
python -B scripts/selection_holdout.py --binary target/verified-code-kb.exe --research-extractor ../julie-extractors/target/debug/julie-extract.exe > target/verified-research.jsonl
python -B scripts/selection_audit.py target/base-timed.jsonl target/verified-stock.jsonl target/verified-research.jsonl
```

Each fault starts a live server. Compare the first answer and five warm answers with the CLI.
Measure the 95th percentile over 40 warm calls. Record the Windows working set after calls one and six.
Working set measures resident pages. Six calls cannot exclude a slow memory leak.

For each fault, add the CLI query time and the measured time of the selected commands.
If no exact command catches the fault, add the measured full suite time.
Exclude validation calls and setup. This estimates fallback cost from the same run.
The audit rejects duplicate records, changed discovery, missing proof, wrong identities and commands on unrelated edits.
A candidate must retain every baseline fault hit and add at least one.
Report timing separately from accuracy.

## Repeat the checks after the latency changes

Keep both locks and the original replays. The follow-up uses the same projects.
It tests regressions on known cases. It cannot estimate performance on unseen projects.
Use the [second research build](julie-research-v2.json) for the new facts.
The runner checks its hash before the replay. Keep the stock extractor in `.tools`.
Finish all builds and tests before the timing run. The script rotates the three configurations for each fault.

```sh
python -B scripts/selection_pairs.py target/evidence-base.exe target/release/code-kb.exe ../julie-extractors/target/debug/julie-extract.exe > target/recheck-pairs.jsonl
python -B scripts/selection_holdout.py --binary target/release/code-kb.exe --research-extractor ../julie-extractors/target/debug/julie-extract.exe > target/recheck-research.jsonl
python -B scripts/selection_holdout.py --binary target/release/code-kb.exe > target/recheck-stock.jsonl
python -B scripts/selection_holdout.py --binary target/release/code-kb.exe --color-package > target/recheck-color.jsonl
python -B scripts/selection_audit.py evals/test-selection/evidence/replays/base-timed.jsonl target/recheck-stock.jsonl target/recheck-research.jsonl
```

For the separate development check, install Vitest 4.1.12 in a disposable folder.
Give the script the folder with its `node_modules`.
The script runs Vitest with Node and the arguments from the selected command.
It checks each method against the whole suite and requires the other key to stay skipped.
It also checks clean and unrelated edits. These projects do not contribute to the locked score.

```sh
python -B scripts/selection_vitest.py target/release/code-kb.exe ../julie-extractors/target/debug/julie-extract.exe target/runner
```

For three rounds, run the paired command twice more with file names
`recheck-pairs2.jsonl` and `recheck-pairs3.jsonl`.
Keep all three rounds. Use the following command to check and combine them.

```sh
python -B scripts/selection_audit.py --pairs target/recheck-pairs.jsonl target/recheck-pairs2.jsonl target/recheck-pairs3.jsonl
```

## Published Julie 3.16.0 replay

Use the original locked projects and tool versions. Keep the research runs separate.
Use the Windows x64 binaries in [the release manifest](julie-releases.json).
The manifest records both archive and executable hashes.
Build code-kb from `a956c53`, `93c341e` and `0783d0e` for the baseline, previous and current runs.
Put the previous binary and Julie 3.15.0 in `target/before316`. Restore Julie 3.16.0 in `.tools`.
The paired check uses 3.15.0 for the baseline and previous runs. It verifies both extractor hashes.

```sh
python -B scripts/selection_holdout.py --binary target/release/code-kb.exe > target/published316.jsonl
python -B scripts/selection_holdout.py --binary target/release/code-kb.exe --color-package > target/color316.jsonl
python -B scripts/selection_audit.py evals/test-selection/evidence/replays/base-timed.jsonl evals/test-selection/evidence/replays/recheck-stock.jsonl target/published316.jsonl
python -B scripts/selection_vitest.py target/release/code-kb.exe .tools/julie-extract.exe target/runner --release 3.16.0
for round in 1 2 3; do
  python -B scripts/selection_pairs.py target/evidence-base.exe target/release/code-kb.exe .tools/julie-extract.exe --previous target/before316 > "target/pairs316-$round.jsonl"
done
python -B scripts/selection_audit.py --published-pairs target/pairs316-1.jsonl target/pairs316-2.jsonl target/pairs316-3.jsonl
```

## Compare selection builds with one extractor

Build the Windows binaries from `6f627f2` and `1d19a49`. Save the first as `target/pre-gap.exe`.
Use the same published Julie 3.16.0 binary for both. Run the timings without other benchmarks.
The development check requires every affected test exactly once for both relevant edits.
It rejects unrelated commands. Keep all three timing rounds.

```sh
python -B scripts/selection_evidence.py --require-exact target/release/code-kb.exe > target/development-after.jsonl
python -B scripts/selection_holdout.py --binary target/release/code-kb.exe > target/holdout-gaps.jsonl
python -B scripts/selection_audit.py target/holdout-gaps.jsonl
for round in 1 2 3; do
  python -B scripts/selection_pairs.py target/pre-gap.exe target/release/code-kb.exe .tools/julie-extract.exe --same-release 3.16.0 > "target/gaps-latency-$round.jsonl"
done
python -B scripts/selection_audit.py --same-release target/gaps-latency-1.jsonl target/gaps-latency-2.jsonl target/gaps-latency-3.jsonl
```
