# Performance gate

`fixtures.json` names the four fixed diffs used by the explicit-check timing gate. The small fixture removes a C# `[Parameter]` marker while an unchanged test assigns the property. The mixed fixture removes Flask POST while retaining GET, adds a C# method without the unanimous `[Pure]` convention of three existing peers, and changes a Python signature while leaving its test caller unchanged. The cut fixture changes 40 Python function signatures against the 30-symbol limit. The clean fixture changes only a Python function body.

Fixture source is generated from the versioned templates in `scripts/verification_performance.py`; `freeze` records each clean base commit and patch hash in `baseline.json` before candidate tuning. Materialized repositories and all run output stay under ignored `target/verification/performance/`.

Freeze the inputs against the released binary and Julie pin:

```bash
python3 -B scripts/verification_performance.py freeze
```

After the candidate binary is ready, run the paired gate on the same host and Julie binary:

```bash
python3 -B scripts/verification_performance.py run \
  --old target/verification/old/code-kb \
  --candidate target/verification/candidate/code-kb \
  --out target/verification/performance/results/<run-name>
```

The runner interleaves three fresh-index checks and 30 warm checks per binary and fixture. It also starts three fresh live `serve` processes per binary and fixture, sends 30 identical `check_edit` requests to each process, and records peak RSS plus retained RSS after the first and final request. It records every cold time, warm median and p95, cut and numeric unchecked fields, and output bytes. The required host, old-binary and Julie fingerprints must match `baseline.json`; an existing output directory is an error. Failures remain in the paired results. No timeout is extended to mask a regression.
