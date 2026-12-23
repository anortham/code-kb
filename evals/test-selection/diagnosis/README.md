# Test selection trace probe

This [test-only patch](trace.patch) applies to a disposable Git export of S3 at `7de5cd619e4c91afc297188c745d03a559b4a69e`. The checkout, original binaries and sealed trial stay unchanged.

## Build and run

Start in the `feat/test-selection` worktree root. Use a fresh directory, even when the original local run is available.

Keep the original Linux 3.14.0 executable at `target/selection/legacy-3.14/julie-extract`. The probe checks its original digest. The product uses its own executable under `.tools`. For the historical evaluator itself, use the pre-upgrade revision `f731f3d` with its matching restore script.

```bash
set -eo pipefail
mkdir -p target/selection/diagnosis
DIAG=$(mktemp -d "$PWD/target/selection/diagnosis/probe-XXXXXXXX")
patch="$PWD/evals/test-selection/diagnosis/trace.patch"
export JULIE_EXTRACT_BIN="$PWD/target/selection/legacy-3.14/julie-extract"
mkdir "$DIAG/probe-src"
git archive 7de5cd619e4c91afc297188c745d03a559b4a69e | tar -x -C "$DIAG/probe-src"
(
  cd "$DIAG/probe-src"
  export GIT_CEILING_DIRECTORIES="$DIAG"
  git apply --check "$patch"
  git apply "$patch"
  CARGO_TARGET_DIR="$DIAG/probe-target" cargo test --locked -p code-kb-core --lib \
    --no-run --message-format=json > "$DIAG/cargo.jsonl"
)
PROBE=$(python3 -c '
import json, sys
binary, = [r["executable"] for r in map(json.loads, sys.stdin) if r.get("executable")]
print(binary)
' < "$DIAG/cargo.jsonl")
```

For one smoke test, set `snapshot` to an absolute, disposable, already indexed Git root with an uncommitted edit. Supply a fresh output path and an opaque key. The combined reader below sets these variables for each copy automatically.

```bash
CODE_KB_DIAG_ROOT="$snapshot" \
CODE_KB_DIAG_TRACE="$DIAG/smoke.json" \
CODE_KB_DIAG_KEY=smoke \
"$PROBE" --exact test_selection::diagnosis_probe::selection_diagnosis_probe_exports_report_and_trace --nocapture
```

To reproduce the positive example, create a pytest project with `pytest.ini` and a function in `src/logic.py`. Import and call it directly in `tests/test_logic.py`. Commit the base, then change the return expression. The withheld example changes a method on a class in `handler.py`, with a test calling the method on an untyped parameter. For each example, index the changed copy using the frozen `target/selection/bin/s3 --root "$snapshot" blast-radius --tests-only --limit 200 --json` from the worktree root. The untyped test is an indexing fixture only.

## Trace shape

Each invocation writes one JSON record after selection returns. The `report` is the direct serialization of `select_diff_tests` at depth 2, offset 0 and limit 200. The record also contains `schema_version`, `case_key` and `events`. Each event has a contiguous `sequence`, a `stage`, a decision, an `outcome`, an optional `{name, path, line}` candidate and structured details.

Events cover selection, impact, location, identity, evidence, command construction, attribution, ranking and limits. The reader joins three observations by exact candidate location. It checks safety, the command before attribution and the displayed result. In the smoke examples, the direct call retains its command. The untyped parameter leaves only name evidence and the selector suppresses its command.

The probe buffers observations in memory. Recording still adds work during timed selection. A trace approaching the three-second or five-target limit can diverge. Always require the same full report before explaining a loss. The Linux executable used on 22 December had SHA-256 `59578a84480bdc9dcc8465d72420056a0914b5af5ed59936ea3f1954ea2e6c06`. A new build path can change that hash.

## Replay the archived diagnosis locally

This needs the private trial checkout, its original [environment](../protocol.md#replay), all seven sealed stages in `target/selection/study`, the five original binaries in `target/selection/bin` and the pinned extractor. The public repository alone can run the reader's synthetic tests. Keep the study closed. Do not rerun a trial stage, refresh a lock, or use an untrusted test binary.

From the worktree root, set `PROBE` to the absolute path of the libtest executable built above. For the original host, recover the interpreter and dependency paths from `baseline.lock`. Set `PYTEST_ADDOPTS`, `PYTHONPATH` and `CODE_KB_PYTHON` as recorded. Put the directory containing that Python first on `PATH`.

```bash
export JULIE_EXTRACT_BIN="$PWD/target/selection/legacy-3.14/julie-extract"
export CODE_KB_NO_TELEMETRY=1
run="$PWD/target/selection/diagnosis/$(date -u +%Y%m%dT%H%M%SZ)"
python3 -B scripts/selection_diagnosis.py --out "$run/full" --probe "$PROBE"
CODE_KB_NODE_DIAG_DIR="$run/node" python3 -B -m unittest discover -s scripts -p test_selection_node_diagnosis.py
```

Omit `--probe` for a read-only archive join without executing project tests. Always choose a fresh output directory. Tool drift is recorded on a read-only join and blocks a live probe. The original runner and evaluator code, inputs, locks, stage contents and executable digests must match. The review file has its own recorded digest but is outside the seven locks.

The combined run checks the unmodified S3 answer and the traced report against the same sealed 200-row page on every snapshot. The three-row page must agree with its prefix. The first pass builds the index on a fresh Git copy. The test binary opens that database read-only. An answer mismatch stops execution before any method probes. Preserve the offending output and investigate the specific divergence.

- `cases.jsonl` and `candidates.jsonl` hold stage-level counts, actual attempts, review flags and candidate identities. Use the snapshot key, stage, list and one-based rank. Validate the path, line and displayed name against the trace. A symbol ID only has meaning inside its own snapshot.
- `original/` and `probes/` retain the two answers. `trace.jsonl` contains the observations. `facts/` holds SQLite backups for the 24 fault snapshots, taken after the timed selection for independent inspection of symbol, import, receiver and call facts.
- `attempts.jsonl` joins to the S3 `without_command` list by snapshot key and rank. A withheld command comes from the attribution event. An inventory control comes from an independently collected method when the trace has no command. Both must pass the frozen allowlist and resolve to the complete expected identity before execution in another fresh copy. The runner compares every parameter, repeated case, outcome and process exit with the original full inventory.
- `manifest.json` records hashes and counts. Treat the entire output directory as private, including the Node control projects. The reader never calls the scorer.

See the [diagnosis](results.md) for the interpretation and verification record.
