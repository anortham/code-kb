# Frozen baseline result

- Source: `d91de2e27172cd20fb804cf0fad1cfe342398507`.
- Binary: code-kb 3.1.0, SHA-256 `724c9f5b728fba7a2272ea6169132a6aa68d7ca8d85f524b721123e0f7d4041e`.
- Extractor: Julie 3.14.0, SHA-256 `1d1d8c8392b2846ef186a797fd84e01ee84149bd797ef672b30eb0c45ecdf077`.
- Input manifest SHA-256: `134beb00d25a3dc413d10af6202f0d1063cc84a1e5be732d289389fd24b7bd96`.
- Runner SHA-256: `f48cf30b2b191e82f41e20419ec76ce0a901b834cd8b3f38199e5a35e8f4bff2`.
- Command: `python3 -B evals/change-verification/offline/replay.py baseline` (the runner sets `JULIE_EXTRACT_BIN=$PWD/.tools/julie-extract` and `CODE_KB_NO_TELEMETRY=1`).
- 24/24 clean bases passed, 24/24 fault tests failed, 48/48 primary valid controls passed, and 8/8 supplemental body controls passed.
- All 24 fault and 48 primary control patches applied cleanly. All 106 baseline `check --base HEAD --json` invocations exited 0.
- The separate existing-proven-caller guard passed before the edit, failed its test after the signature change, reported one proven stale site, and returned exit 3 with `--fail-on-proven`.
- The three runner unit tests passed. Raw test and CLI outputs remain under ignored `target/verification/offline/results/`.

Candidate scoring has not run. The primary control patch hashes were verified unchanged against `input-v0.sha256` before this baseline.
