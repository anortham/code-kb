# Explicit check trial 2

**Reject the combined candidate.** Keep it on the development branch. The first three commands found four more failing tests than milestone 1, preserving every prior hit. However, moving warnings to observations hid ten real failures. Thirteen valid edits still received unnecessary instructions. Keep Stop, the seven-tool interface and agent defaults unchanged.

The next experiment should isolate test selection from warning policy. Test whether the same commands still help when each suggested test must exercise the affected operation. The highest priority for warnings is to distinguish a client that still needs a route from one that migrated. The present evidence cannot make that distinction reliably. Use new confirmation tasks for any revision.

## Independent comparison

The three columns below use the **same** 24 faults and 48 valid edits. The [first trial](../results.md) used different inputs. Its scores cannot be subtracted from these.

| Measure | Released | Milestone 1 | Candidate | Required |
|---|---:|---:|---:|---|
| Useful marker-loss reviews | 0/8 | 8/8 | 5/8 | At least 6 |
| Useful missing-convention reviews | 0/8 | 7/8 | 7/8 | At least 6 |
| Useful registration-loss reviews | 0/8 | 7/8 | 0/8 | At least 6 |
| Valid edits with unnecessary instructions | 9/48 | 21/48 | 13/48 | At most 2 |
| Top three report commands reached a failing witness | 5/24 | 8/24 | 12/24 | At least 8 and at least 4 above the stronger baseline |
| False blocks on valid edits | 0 | 0 | 0 | No new blocks |
| Proven locations retained | 2/2 | 2/2 | 2/2 | All |
| Useful fault diffs / all alerted diffs | 0/13 | 22/44 | 12/26 | Report |
| Useful review findings / all review findings | No findings | 22/35 | 12/17 | Report |

Two readers independently examined 216 non-base answers including the full default text. They agreed on every useful finding before reconciliation. A factual change, unproven reference count or coverage notice alone earned neither credit nor a noise penalty. The readers resolved instruction disagreements against the requests and test bodies before totals. A test of an affected property or migrated constructor can still be relevant. A command testing another unchanged member counts as noise even beside a useful test. A fallback can be justified for a real fault with unresolved consumers. A broad test demand after a completed migration is unnecessary.

Five candidate controls received review findings. Eight more received unrelated commands without a review finding. All eight were field additions, including private changes, where the existing shape check recommended tests of unchanged fields. Counting only advisory rows would miss that problem. The candidate's 13 noisy edits break down into five marker controls, eight addition controls and zero registration controls. Eighteen milestone reviews became observations, eight on valid controls and ten on real faults. No confirmation case qualified for `updated_together`. The supported Python transition was exercised in development tests.

## Which tests were found

| Failing witness on 24 faults | Released | Milestone 1 | Candidate |
|---|---:|---:|---:|
| Anywhere in retained report or finding examples | 5 | 8 | 15 |
| Named among first three report recommendations | 5 | 8 | 12 |
| Actually reached by first three report commands | 5 | 8 | 12 |
| Anywhere in finding examples alone | 0 | 4 | 14 |
| Named among first three finding examples | 0 | 4 | 14 |
| Actually reached by first three finding commands | 0 | 4 | 14 |
| Executed test cases from first three report commands / eligible | 14/107 | 22/107 | 38/107 |
| Executed test cases from first three finding commands / eligible | 0/107 | 10/107 | 47/107 |
| Faults without a specific report command | 19 | 14 | 11 |
| Faults with a broader command | 0 | 11 | 0 |
| Unsupported or mismatched first-three commands | 0/14 | 0/22 | 0/38 |

All retained specific commands on faults matched the independent inventories and outcomes, including the lower ranks and expanded examples. There were 18 distinct attempts across faults in the release, 26 in milestone 1 and 59 in the candidate. No fault had a retained report test without a command or a skipped oracle case. No earlier direct hit was displaced. No proven location or proven-only exit changed across the 96 snapshots. The ordinary check never blocked.

| Family | Missing useful reviews | Witness anywhere | First three report commands | First three finding commands |
|---|---:|---:|---:|---:|
| Marker loss | 3/8 | 6/8 | 5/8 | 6/8 |
| Missing convention | 1/8 | 7/8 | 7/8 | 6/8 |
| Registration loss | 8/8 | 2/8 | 0/8 | 2/8 |

- Three lost markers had only factual evidence. These concerned validation, fixture injection and an abstract-class contract. Two witnesses were absent from all suggestions and one remained only in expanded evidence.
- One addition lacked a qualifying convention comparison but the shape check still found its witness. A separate case behind a project adapter produced a useful review with no matching witness.
- Seven route changes were observed without evidence of a specific outstanding request. One table-driven registration was missed entirely. Two factory-linked witnesses survived in expanded examples. Six route witnesses were absent. This explains why the test examples sometimes outperform the actionable list.
- The 24 tasks cover nine Python, eight C#, five Go and two JavaScript cases. Small, purpose-built groups cannot estimate performance across all projects.

## What was compared

The [protocol](protocol.md) and [input lock](input.sha256) were committed before product changes. Each of 24 tasks had a clean base, a fault and two valid edits. The independent full test runs covered 96 snapshots. Each executable then saw those same 96 snapshots with protected witnesses kept outside the indexed tree. The evaluator ran suggestions in fresh copies, checked actual runner membership and outcomes, and included unsupported suggestions in the denominator. No candidate edits or rescoring followed disclosure.

| Input | Revision | SHA-256 |
|---|---|---|
| Released 3.1.0 | `e92c126` | `724c9f5b728fba7a2272ea6169132a6aa68d7ca8d85f524b721123e0f7d4041e` |
| Milestone 1 | `75801ce` | `f92f6fbbc78b84700fbd62db4e410912807c987d30ddfa4cf545a53895521183` |
| This build | `2dd224ad6944e94cf00bd0fde8cab987483c14dc` | `b284d73daa0d797220b675ab4db5eff8fc1e69303dc496b3dd1b8ebb58701fad` |
| Julie at references | `3.14.0` | `1d1d8c8392b2846ef186a797fd84e01ee84149bd797ef672b30eb0c45ecdf077` |
| Confirmation input lock | `e1fde81` | `493b980ce8db681436e103ca60a07a47121cad24c864d5809be4a132aab10e0e` |

The Linux candidate ran from 00:02:27 to 00:04:44 UTC on 22 December 2026. The host ran Fedora 45 x86-64, kernel 7.3.9, Rust 1.100.1, Git 2.56.1, Python 3.15.3 with a separate Python 3.13.14 and pytest 9.2.0 environment, .NET SDK 10.0.115, Go 1.27.5 and Node 26.15.0. Reproduce with the [capture and scoring commands](protocol.md#replay) using the locked private inputs. The capture used three jobs. An earlier harness check corrected Node literal escaping and rechecked both baselines' recorded memberships before grading. One fixture’s partial migration was visible during input validation. No output from that case was used for development. This limits the claim of blinding.

## Development checks

- The [NodaTime replay](../nodatime/report.md) used `649ce5a1c8ddf439eaed7b3bf9157882363cb937`. The public 248 tests passed on base, faulty and accepted sources. Both changed versions passed both contract tests. Only the faulty version failed the separate purity test. The missing methods prevented the base contract tests from compiling as expected. The pinned parser still reports diagnostics in both edited files. CLI and MCP matched on the fault, repair and formatting edit. They disclosed incomplete checks and missed the purity violation.
- The [pinned inventory and consumer probes](../coverage/README.md) reproduced the previous per-case results across all 42 language IDs. Annotation checks completed in 41 of 43 cases. The annotation runner returned 1 for the two known Vue ambiguities. Of 52 runtime route probes, 24 detected a loss and 28 had insufficient evidence. Both OpenAPI documentation forms stayed separate. Every reset passed. The comparison ignored only candidate identity fields.
- The [eight Radzen and Flask replays](../development.json) ran from 00:02:01 to 00:13:30 UTC. Every real test exit matched its expectation, the seven-tool MCP server matched CLI text, and Stop agreed with the proven-only CLI outcome on all eight. Removing `RadzenRating.Stars`’s parameter marker put the failing custom-star-count test second and excluded Accordion. The comment edit stayed quiet. Losing the Tabs parameter triggered review without a specific test. The callback rename produced no advisory.
- Flask reported only `POST /create` as observed. The request tests failed, so this is an example of a real fault that an observation alone cannot catch. The reordered methods produced no finding. The changed `get_post` signature blocked on `update` and `delete` at lines 90 and 121. The repaired control passed with neither a block nor a finding.

## Separate .NET comparison

The [AgentCt study](agentct.md) used six visible development edits. Keep prior coverage out of the shipped selector. It did not add a top-three hit, even though the full affected set reached every failure by selecting the entire 32-case inventory each time. On the candidate, the removed-parameter witness came sixth and the reflection witness fourth. Both appeared among the commands the static check retained. Historical coverage for the parameter was incomplete and the new member had no earlier execution. Neither supplied the evidence needed to promote its witness.

The first harness attempt mishandled Git's leading space for a modified path. The next captured real test results but rejected commands prefixed with a change of directory. The evaluator preserved that evidence, parsed the exact project paths without a shell and ran all six milestone commands and all 15 candidate commands against the original uninstrumented sources. All 21 matched the full runs. After adding source tree hash and runner exit checks, a fresh end-to-end run reproduced all 21 command memberships, outcomes and ranks. The filter collision also ran both parameter cases, 2 and 20. The 24-task comparison uses a separate runner that already handled project directories.

## Timing and memory

The [paired performance run](../protocol.md#timing-and-memory) took place on the same Linux host from 00:05:25 to 00:24:54 UTC. The workspace suite, Windows VM and other replays overlapped. These are loaded-host measurements. Every sample completed. Each row has three fresh-index checks, 30 warm CLI checks and three live processes serving 30 MCP requests each. The MCP column uses requests 2 through 30 from each process. The last column gives median process peak and retained memory after 30 calls in MiB.

| Fixture | Build | Cold CLI ms | Warm CLI median / p95 ms | MCP median / p95 ms | JSON bytes | Unchecked | Peak / retained MiB |
|---|---|---|---|---|---:|---:|---|
| clean | release | 2341 / 2741 / 1862 | 650 / 1654 | 1614 / 1876 | 337 | 0 | 15.90 / 15.82 |
| clean | candidate | 1849 / 2208 / 1995 | 586 / 1700 | 1588 / 1805 | 355 | 0 | 16.85 / 16.52 |
| small | release | 3112 / 3147 / 2863 | 1602 / 1785 | 1512 / 1734 | 337 | 0 | 15.49 / 15.49 |
| small | candidate | 3383 / 1945 / 3275 | 1719 / 1909 | 1644 / 1871 | 1862 | 0 | 26.34 / 18.39 |
| mixed | release | 3101 / 3088 / 3048 | 1525 / 1757 | 1125 / 1667 | 1054 | 0 | 24.92 / 17.95 |
| mixed | candidate | 3007 / 2996 / 3048 | 1509 / 1865 | 597 / 1607 | 2615 | 0 | 25.55 / 18.06 |
| cut | release | 621 / 580 / 629 | 389 / 980 | 375 / 635 | 7625 | 10 | 17.13 / 16.67 |
| cut | candidate | 920 / 579 / 898 | 358 / 1003 | 348 / 1031 | 7709 | 10 | 18.15 / 17.16 |

No CLI p95 increase exceeded the larger of 100 ms and 20% of the release p95. For the 40-signature case, the live MCP p95 increased from 635 to 1,031 ms. This warranted a separate diagnostic. Alternating the two live servers on identical copies for 90 calls each produced warm p95s of 1,797 and 1,826 ms respectively. The original difference did not repeat. High variation under load limits conclusions about small timing differences. Both versions reported 30 of 40 changed symbols and disclosed the remaining ten.

Candidate retained memory at 30 and 60 requests was 16.41 and 16.40 MiB on the clean edit and 18.35 and 18.35 MiB on the mixed edit. At 30, 60 and 90 requests the small edit retained 18.35, 18.40 and 18.39 MiB. The cut case retained 17.25, 17.27 and 17.27 MiB. These samples show a higher fixed cost for the small edit and no sustained growth after warmup.

## Reproduction

The public checks use the test environments and pinned source checkouts from [milestone 1](../results.md). Run the [language probes](../coverage/README.md#reproduction) with the frozen candidate and revision. The comparison used fresh scratch directories under `target/precision` to preserve prior evidence. Run the [private comparison](protocol.md#replay) only on its original inputs. These commands cover the public replays and timing checks.

```bash
export CODE_KB_NO_TELEMETRY=1
candidate="$PWD/target/precision/frozen/code-kb"
python3 -B scripts/verification_replay.py run \
  --manifest evals/change-verification/development.json \
  --code-kb "$candidate" --extractor .tools/julie-extract \
  --python target/verification/development/flask-venv/bin/python \
  --repo radzen="$HOME/source/radzen-blazor" --repo flask="$HOME/source/flask" \
  --scratch "$PWD/target/precision/public/trees" --out "$PWD/target/precision/public/results.json"
python3 -B evals/change-verification/nodatime/replay.py \
  --source /tmp/change-verification-nodatime/source-full \
  --code-kb "$candidate" --extractor "$PWD/.tools/julie-extract" \
  --out "$PWD/target/precision/nodatime"
python3 -B scripts/verification_performance.py run \
  --old target/verification/old/code-kb --candidate "$candidate" --out target/precision/perf
```

## Branch verification

On 22 December UTC the locked release build, Rust formatting, workspace Clippy with warnings denied, core packaging and the two guideline files' byte comparison passed on Linux. The full two-thread workspace run passed 2,577 tests with zero ignored from 00:02:00 to 00:34:39. The final Python discovery passed 382 tests with the separate pytest environment. Node passed all 22 plugin tests. Shared reference proof and labels did not change.

```bash
cargo build --release --locked
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo package -p code-kb-core --locked
RUST_TEST_THREADS=2 cargo test --workspace --locked
export CODE_KB_PYTHON="$PWD/target/verification/development/flask-venv/bin/python"
python3 -B -m unittest discover -s scripts -p 'test_*.py'
node --test tests/plugin/*.test.cjs
cmp AGENTS.md CLAUDE.md
```

Windows NTFS passed **191 distinct tests** on the frozen source with Rust 1.98.0. The restored Julie 3.14.0 executable had SHA-256 `9de1e3089ba62c4395e3c8fe43e1dcd22f247d7b7ab298c6663f2234bc675751`. A clean copy of the frozen commit kept unrelated experiment files out of the VM transfer. The first sync reset during boot. The second succeeded after allowing more startup time. The first core run passed 29 tests before one expectation case exhausted the 20-second product budget ahead of shape comparison. The same test passed alone in 16.45 seconds with the budget unchanged. Remaining targets ran with one test thread. The guest returned its final results at 00:36:28. Windows coverage was targeted. macOS was unverified.

```powershell
$env:RUST_TEST_THREADS = "1"
cargo test --locked -p code-kb-core --test edit_conventions_test --test edit_custom_marker_test --test edit_expectations_test
cargo test --locked -p code-kb-core --lib development_trace
cargo test --locked --no-fail-fast -p code-kb-core --test edit_findings_test --test edit_registrations_test --test edit_selection_test --test language_conformance_test --test test_command_languages_test
cargo test --locked --no-fail-fast -p code-kb-cli --test cli_test --test mcp_test -- check_edit cli_check check_text route_loss disposition updated_together advisory verification findings
cargo test --locked --no-fail-fast -p code-kb-cli --test edit_hook_test --test report_recovery_test
```
