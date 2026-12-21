# Development replay results

## Frozen candidate and final binary

The eight development cases in `evals/change-verification/development.json` were run against two binaries, each on fresh snapshots. The first frozen candidate was from source `f3f351b63ff37ce3135e9a94bc7a0683c805f0eb`, SHA-256 `e0f3354d05df401a4c1b5f43924d57c389c7a37691dc9cc198417dc2236b7f80`. The final binary was built from source `75801cefb4a6eb1a9260691b70a929a340def598`, SHA-256 `f92f6fbbc78b84700fbd62db4e410912807c987d30ddfa4cf545a53895521183`. Both report code-kb 3.1.0 and use Julie 3.14.0, SHA-256 `1d1d8c8392b2846ef186a797fd84e01ee84149bd797ef672b30eb0c45ecdf077`.

The final run used Fedora 45, .NET SDK 10.0.115, Python 3.13.14, Flask 3.1.3, Werkzeug 3.1.9 and pytest 9.2.0. It ran from `2026-12-21T22:04:15Z` through `2026-12-21T22:09:42Z`, with telemetry disabled. Its complete results are in `target/verification/final/results.json`; channel outputs are in `target/verification/final/results.evidence/`. The manifest SHA-256 was `cb9b2413ad70eaa820a3c0ba347b9aee491c3ac27d1727bdde4d25628227dc11`.

The second binary changed only the `check_edit` offset help sentence in `tools/list`. Its text is `Text page offset for shape rows and findings (default 0). After an index change, restart at offset 0. The offset may exceed 200.` The full MCP tool lists matched after normalizing that one description. Across all eight cases, CLI text, JSON findings and shape changes, test exit statuses, and Stop decisions matched between the frozen candidate and final binary.

## Final run

Every clean baseline passed its tests and returned no shape changes. Every replay completed the text and JSON check, whole-diff blast-radius text and JSON, CLI context text and JSON, MCP handshake/tool discovery/check, Stop hook, and actual changed-source test run. The MCP `check_edit` text was byte-identical to CLI check text in all eight cases.

| Case | Changed tests | Findings and shape report | `--fail-on-proven` | Stop |
|---|---|---|---:|---|
| `radzen-rating-parameter-removed` | 1 failed, 1 passed; `Rating_Renders_CustomStarCount` failed | No shape change. One `marker_removed` finding for `RadzenRating.Stars`; the failing test is among its first three suggestions. | 0 | No block |
| `radzen-rating-comment-only` | 2 passed | No shape change or finding. | 0 | No block |
| `radzen-tabs-callback-renamed` | 40 passed | One field delta: `ActiveTabChanged` added and `SelectedIndexChanged` removed; one unresolved site. No advisory finding. | 0 | No block |
| `radzen-tabs-parameter-removed` | 40 passed | No shape change. One `marker_removed` finding for `RadzenTabs.SelectedIndexChanged`; coverage explicitly has no linked test. | 0 | No block |
| `flask-create-post-removed` | 3 failed, 21 passed | One `registration_removed` finding: `POST /create`. Coverage says HTTP client/test reachability is not established. Existing check also reports a `create` signature change. | 0 | No block |
| `flask-create-methods-reordered` | 24 passed | No advisory finding. Existing check still reports `create` signature changed because decorator method order changes the extracted signature. | 0 | No block |
| `flask-get-post-tenant-required` | 6 failed, 18 passed | The existing `get_post` shape change retains two proven stale callers at `flaskr/blog.py:90` and `:121`. | 3 | Blocks with both sites |
| `flask-get-post-tenant-repaired` | 24 passed | Same shape change, both caller sites are in the diff, and no proven sites remain. | 0 | No block |

For the tenant-parameter fault, the six failures are `test_author_required`, both `test_exists_required` cases, `test_update`, `test_create_update_validate[/1/update]`, and `test_delete`. The repair control supplies the new argument at both callers.

No clean or repaired control produced a Stop block. The route finding is intentionally advisory and does not claim a linked Flask test; the general test guidance remains available. The parameter-removal finding for tabs similarly discloses missing linked tests. The valid reorder retains only the pre-existing shape change, with no registration advisory.

## Validation

The final results passed the replay validator. Manual assertions checked all eight baseline and changed test outcomes, exact findings, route evidence limits, the rating test's top-three placement, CLI/MCP parity, context and blast-radius success, the proven-site lines, `--fail-on-proven` exit codes, and Stop behavior. The separate frozen-candidate run also passed validation and is preserved in `target/verification/candidate/results.json`.

```bash
python3 -B scripts/verification_replay.py validate \
  --manifest evals/change-verification/development.json \
  --results target/verification/final/results.json
```
