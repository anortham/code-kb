# Independent diff test selection

The scoring policy was frozen before product edits. The reference plan is `docs/plans/2026-12-21-independent-test-selection.md` on the preserved research branch at `2514a88`. Main `d91de2e` has the product source of release `e92c126`. No advisory or blocking change enters this trial. The [development checks](development.json) and both earlier trials are excluded from grading.

## Lock

Independent authors supply 24 trusted tasks in `target/selection/private`. Each directory holds a case record, a clean source tree and three source overlays. Each overlay is applied separately to the committed base in a disposable repository. Screen for reused mutations, renamed templates and accidental exposure. The lock records a content digest over all relative paths and bytes for each resulting snapshot and a manifest digest covering the complete private directory, including all runner settings and expectations. The evaluator keeps identity, sources, judgments, full outputs and failures outside version control.

Use eight changes to implementations, eight member or contract changes and eight indirect cases. Cover Python, Go, JavaScript and C#, at least eight real edits across at least three pinned repositories, six multi-change and four ambiguous or parameterized tasks. Each eligible scope has at least twelve runnable cases and five plausible competing methods. Register relevant tests, direct witnesses, control expectations, reason types and justified fallback scope before output. A complete clean run passes. Each fault fails the pre-registered witnesses. A meaningful valid change merits a targeted test. Twelve additional controls have no linked test. Twelve more make cosmetic changes where a test of the same unit is acceptable.

Run the complete registered scope on all 96 snapshots, independently of the index and without coverage instrumentation. Three locked entries use an entire pytest module as their eligible suite. Use the same registered command for inventory and both timing paths. A recommendation outside that scope cannot score. Other entries use the full runner default in the registered project. Record all identities including parameters, projects, outcomes, skips and process exits. Require unchanged discovery and skip status. Reject missing and duplicate observations, source drift, conflicting runner results and mismatched build hashes. Check original source bytes after execution. Exclude generated cache and build outputs. The fixture and process boundary assumes trusted projects. Never interpret generated commands using a shell.

### Screening correction

An extended comparison against 250 prior edits identified one repeated mechanism after initial screening and the first inventory lock. Work on the public S1 interface had begun. An independent author replaced the task without seeing any product output. The replacement passed the same screen and the four full-run checks. The first lock at `4c0efc3` is superseded. Only five hashes changed, covering one task's four snapshots and registration. The earlier evidence remains separate. No candidate had been run on any of these tasks. Use the replacement lock for every arm, including a fresh historical capture.

**Snapshot correction before scoring.** Initial captures disagreed about whether a registered overlay changed the repository. Local Git could miss same-size edits copied with matching file timestamps. A serial replay reproduced 11 false clean trees. Preserve those captures separately and exclude them from scoring. The evaluator now gives changed tracked files a different modification second, fixes the synthetic commit date and checks Git's tracked and untracked path set against the registered byte differences before every query or run. Recapture both historical baselines and all selectors with the same corrected evaluator. The input lock, frozen builds, runner, thresholds and grading stay fixed.

## Capture and grading

- Capture the first three names from released impact at default depth with a 200-row discovery limit. Separately compare released and research (`2dd224a`) `check --base HEAD --json` command lists. Neither list supplies ranking input.
- S1 maps the original impact order to runnable commands. S2 ranks that same candidate pool. S3 may extend it. Freeze their executable digests independently. Before unblinding, check that each default answer matches its retained first page and that S1 and S2 have identical pools. Record compact text and page data. One 200-row page covers each retained list.
- Run each distinct first-three recommendation in a fresh copy. Share identical attempts only on the same task, variant and displayed identity. Check exact project, method, parameter set, multiplicity, outcomes and exit against the independent inventory. Verify displayed identity. A method may run its own parameters. A broader, rejected, unavailable or skipped recommendation gets no credit. No replacement from later ranks. Deduplicate before taking three. Separately count retrieval, commands, order losses, wrong scope, actual hits by rank and distinct executed cases over eligible cases.
- Two readers independently assess each default selector answer before seeing totals. Reconcile against the private expectations, source and actual tests. Count unrelated recommendations including fallback instructions on valid edits. Distinguish warnings about incomplete data from instructions. Mark unsupported claims, including claiming a client exercises an endpoint solely because it starts a server. Private `reviews.json` contains distinct `readers` and `resolved[arm][task-variant]` entries with boolean `noise` and `overclaim` for every non-base answer.
- For each real fault, interleave three matched measurements per arm. Use fresh copies with identical dependencies and a warm CLI query. Time selection and serial commands through the first exact failure. On a miss or abstention add a real full suite. Compare with immediately running the same full eligible suite. Include process and build time, exclude snapshot setup. Take each edit's median ratio then the median across real edits. For each real passing edit measure a separate warm query plus serial attempts once and report the median overhead. Keep timings separate from scoring attempts.

## Decision

Require at least 12/24 exact top-three hits, at least three per family and at least the stronger historical check on these tasks. S2 and S3 also require at least four net hits over S1 and no lost direct S1 hit. Require at least 18/24 relevant recommendations on meaningful passing edits. No specific commands on the twelve unlinked controls and at most two noisy answers among all 48 valid edits. Require zero mismatched top-three commands and zero unsupported claims. Median fault breadth must be at most 25%. Median real-project time ratio must be below one. Include all unsupported tasks in the denominators.

Require ordinary behavior unchanged, no new block, lost proven site or silent cut and all applicable development and branch checks. Compare ordinary impact against release and opt-in performance against S1. Investigate unexplained warm p95 increases beyond the larger of 20% and 100 ms or sustained retained memory growth. Among qualifying builds prefer more exact hits, then lower real-project ratios, then simpler implementation. Require the exact qualifying revision to pass the branch gate. Close the set on disclosure. No tuning, publication or defaults change follows from this comparison.

## Replay

Use the pinned Linux Julie 3.14.0 binary at `references`. Place the locked executables under `target/selection/bin` named `release`, `research`, `s1`, `s2` and `s3`. Use a Python environment with pytest and fixture dependencies. Set `CODE_KB_PYTHON` to that interpreter and put its bin directory first on PATH. Use the Flask trial environment plus asgiref 3.12.1 on PYTHONPATH and `PYTEST_ADDOPTS="-p no:cacheprovider"`. Ensure Git, .NET, Go and Node are on PATH. Run the following from the root, with the private corpus available. The first command creates the public lock once. Skip it when reproducing a locked trial. Each later command writes a fresh stage under `target/selection/study`. Use a new `--out` under `target/selection` to preserve earlier runs.

```bash
python3 -B scripts/selection_replay.py freeze
python3 -B scripts/selection_replay.py baseline
python3 -B scripts/selection_replay.py s1
python3 -B scripts/selection_replay.py s2
python3 -B scripts/selection_replay.py s3
python3 -B scripts/selection_replay.py execute
python3 -B scripts/selection_replay.py timing
python3 -B scripts/selection_replay.py score --reviews target/selection/reviews.json
```

Every completed stage records its UTC interval, environment, tool versions, executable digests and a lock over the captured evidence. Preserve failed runs privately. Score once, after adjudication. Report aggregate results only.
