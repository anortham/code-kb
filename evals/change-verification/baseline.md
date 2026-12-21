# V0 development baseline

This is the code-kb 3.1.0 baseline for the eight public development cases in [`development.json`](development.json). NodaTime and offline holdout cases are excluded. Every case starts from a fresh clone at the frozen upstream commit, runs its baseline tests and clean-index checks, then applies one hash-locked patch. Flask cases initialize `examples/tutorial` as a nested Git root, so the project root passed to CLI, MCP and Stop is the tutorial directory.

## Frozen inputs and runtime

| Item | Identity |
|---|---|
| Radzen source | `50cafbbf9b84a0a77d12b5f68a4781c8da0c2e2b`, tree `e32089580d08ad7e7627617ade3aa24aa2737576` |
| Flask source | `d73fa1cdcbd8b1465c151db8924ba58b1dd14e35`, tree `d46b1a2a2cc4219b0ad5060ab618e9f5ae635680` |
| code-kb | `target/verification/old/code-kb`, 3.1.0, SHA-256 `724c9f5b728fba7a2272ea6169132a6aa68d7ca8d85f524b721123e0f7d4041e` |
| julie-extract | `.tools/julie-extract`, 3.14.0, SHA-256 `1d1d8c8392b2846ef186a797fd84e01ee84149bd797ef672b30eb0c45ecdf077` |
| Runtime | Fedora 45, .NET SDK 10.0.115; Python 3.13.14, Flask 3.1.3, Werkzeug 3.1.9 and pytest 9.2.0 (uv 0.12.1) |

The successful run started at `2026-12-21T21:29:44Z` and finished at `2026-12-21T21:34:48Z`. Its result record is `target/verification/development/results-v2.json`; full stdout and stderr, CLI JSON, MCP requests and context outputs are under `target/verification/development/results-v2.evidence/`. The result file records the manifest SHA-256 `cb9b2413ad70eaa820a3c0ba347b9aee491c3ac27d1727bdde4d25628227dc11`, executable hashes and each channel's output hashes. All eight records validate.

## Results

All eight clean baselines passed their selected tests and reported no shape changes. The CLI text and MCP `check_edit` text matched byte for byte in all cases. Each MCP result was successful and Stop ran once per changed snapshot.

| Case | Changed test result | 3.1.0 check result | `--fail-on-proven` | Stop |
|---|---|---|---:|---|
| `radzen-rating-parameter-removed` | 1 failed, 1 passed; `Rating_Renders_CustomStarCount` failed | No shape change | 0 | No block |
| `radzen-rating-comment-only` | 2 passed | No shape change | 0 | No block |
| `radzen-tabs-callback-renamed` | 40 passed | One class field delta: `ActiveTabChanged` added and `SelectedIndexChanged` removed; one unresolved site | 0 | No block |
| `radzen-tabs-parameter-removed` | 40 passed | No shape change | 0 | No block |
| `flask-create-post-removed` | 3 failed, 21 passed | `create` signature changed; no proven callers | 0 | No block |
| `flask-create-methods-reordered` | 24 passed | `create` signature changed; no proven callers | 0 | No block |
| `flask-get-post-tenant-required` | 6 failed, 18 passed | `get_post` changed from 1–2 to 2–3 parameters; `update` and `delete` were proven stale callers | 3 | Blocked with both sites |
| `flask-get-post-tenant-repaired` | 24 passed | Same `get_post` signature change; both call sites were in the diff | 0 | No block |

The rating context names `Rating_Renders_CustomStarCount` and reports `[Parameter]` on 4 of the other 5 `RadzenRating` properties. The whole-file blast-radius query still says no test reaches the changed symbol and suggests the full suite. This is the specific detection gap the V1 work targets.

The Flask POST removal makes the tests `test_login_required[/create]`, `test_create`, and `test_create_update_validate[/create]` fail. The released check calls this a function signature change and its context falls back to broad testing; it does not name those failures. The method reorder is a valid behavior-preserving control, but 3.1.0 also sees it as a signature change because the decorator's method order is represented in the extracted signature.

The tenant-parameter proof fails six tests: `test_author_required`, both `test_exists_required` parameters, `test_update`, `test_create_update_validate[/1/update]`, and `test_delete`. The check identifies exactly two proven stale call sites, and Stop blocks once. Updating both callers makes all 24 tests pass and clears the Stop block.

The tabs marker-loss context also lists `Accordion_ClientMode_SelectedIndexChanged`, a same-name test for another component. It is not a consumer of `RadzenTabs`; treat it as a name-only baseline false suggestion. The callback rename check itself reports the old and new fields with one unresolved site and no Stop block.

## Reproduce and verify

The baseline used the absolute old binary and pinned extractor paths and disabled telemetry:

```bash
JULIE_EXTRACT_BIN="$PWD/.tools/julie-extract" \
python3 -B scripts/verification_replay.py run \
  --manifest "$PWD/evals/change-verification/development.json" \
  --code-kb "$PWD/target/verification/old/code-kb" \
  --extractor "$PWD/.tools/julie-extract" \
  --python "$PWD/target/verification/development/flask-venv/bin/python" \
  --repo radzen=/home/murphy/source/radzen-blazor \
  --repo flask=/home/murphy/source/flask \
  --scratch "$PWD/target/verification/development/snapshots-v2" \
  --out "$PWD/target/verification/development/results-v2.json"
```

The validator rejects a missing baseline, changed patch, reused confirmation input, missing result, an unsafe case ID, failed clean tests and incomplete channel results. The final seven-test worker output is retained at `target/verification/development/worker-test-output.log`.

Validation and the assigned worker test command:

```bash
python3 -B scripts/verification_replay.py validate \
  --manifest evals/change-verification/development.json \
  --results target/verification/development/results-v2.json
python3 -B -m unittest discover -s scripts -p 'test_verification_replay.py'
```

An earlier harness attempt is retained at `target/verification/development/results.json` with its logs. That attempt resolved the venv's Python symlink to the base interpreter, which could not import pytest. The runner now preserves the venv path, and the successful v2 run above is the baseline. The source repositories' pre-existing untracked files were not copied into or changed by the snapshots.
