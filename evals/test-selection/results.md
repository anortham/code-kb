# Independent test selection for a diff

**Decision on 22 December 2026 UTC — keep the released behavior.** None of the three builds qualified. The best reached a registered failure on 5 of 24 faults, well below the required 12. On eight real faults across three projects, running selected commands first took a median 1.056 times as long as starting with the eligible suite. Keep this set closed to tuning and leave both warning experiments closed.

The main problem is getting from a plausible test name to an executable test with a trustworthy link to the edit. Released impact already returned a failing name in the first three for 14 faults. Expanded discovery (S3) retained a failing name somewhere in 16 answers, but 11 lacked a command for it. Four had no confirmed connection, four had only a name match and three had stronger links but no eligible command. None of S3's misses had an executable witness further down the list.

For a future trial, measure whether stronger links to the edited operation can turn those names into runnable tests. A test that starts a server may never send a request to the changed endpoint. Check actual runner scope against the test inventory and measure end-to-end time on a fresh set before adding more ranking rules. The trial provides no reason to change agent routing, hooks, edit checks or defaults.

## What reached a failure

Each cell counts faults. Rank is the position of the first command that reproduced the failure. A dash indicates that the older command lists have no equivalent discovery page.

| Build | Hits / 24 | Body / 8 | Member / 8 | Indirect / 8 | Real / 8 | Rank 1 / 2 / 3 | Any failing name | Absent | Commandless | Ranked below 3 | Wrong scope on a fault |
|---|---:|---:|---:|---:|---:|---|---:|---:|---:|---:|---:|
| Release check | 1 | 0 | 1 | 0 | 0 | 1 / 0 / 0 | — | — | — | — | — |
| Previous check | 1 | 0 | 1 | 0 | 0 | 1 / 0 / 0 | — | — | — | — | — |
| S1 commands | 3 | 3 | 0 | 0 | 1 | 3 / 0 / 0 | 15 | 9 | 11 | 1 | 0 |
| S2 ranking | 4 | 4 | 0 | 0 | 2 | 3 / 0 / 1 | 15 | 9 | 11 | 0 | 0 |
| S3 discovery | 5 | 4 | 1 | 0 | 2 | 4 / 0 / 1 | 16 | 8 | 11 | 0 | 0 |

The released impact walk retained 15 failing names, including 14 in its first three. Those are retrieval counts only. The three selectors had 3, 4 and 5 failing names respectively in the runnable first three. Each of those commands reproduced the expected failure. S2 added `C01` over S1. S3 added `D02` over S2. Neither displaced a hit. The two net additions fall short of the required four. No build met the minimum of three in each family.

| Specific commands that reproduced a failure | Python / 10 | Go / 6 | Node / 4 | .NET / 4 |
|---|---:|---:|---:|---:|
| S1 | 1 | 1 | 0 | 1 |
| S2 | 1 | 2 | 0 | 1 |
| S3 | 1 | 2 | 0 | 2 |

## Controls and integrity

| Measure | Required | S1 | S2 | S3 |
|---|---:|---:|---:|---:|
| Relevant command on 24 meaningful passing edits | ≥18 | 11 | 11 | 11 |
| Specific command on 12 unlinked edits | 0 | 0 | 0 | 1 |
| Passing answers with unrelated advice / 48 | ≤2 | 9 | 9 | 12 |
| Mismatched attempts / all default attempts | 0 | 1 / 41 | 1 / 41 | 1 / 48 |
| Unsupported claims / 72 edited snapshots | 0 | 3 | 3 | 3 |
| Faults with no specific command / 24 | — | 18 | 18 | 17 |
| Faults with only commandless locations / 24 | — | 12 | 12 | 12 |

A commandless miss counts a fault whose failing test was listed without a command. The control table's location-only count covers any fault with locations but no runnable command, including faults whose failing test was missing entirely.

All three offered a broader command on two faults, two meaningful controls and two restraint controls. No clean base received a command. Two restraint edits in each build received a registered relevant test. The same out-of-scope command in each build executed one test outside the registered pytest module on a restraint edit. Both historical checks reached 1/24, selected a command on one unlinked control, provided no relevant command on the meaningful controls and had six rejected .NET project selections in twelve attempts.

Two independent readers judged 216 edited answers each before scores were opened. They differed on 40 answers across 14 snapshots. Reconciliation used the source, actual command output and locked expectations. A cautious name-only label describes available index evidence. A broad runner outside the registered module counts as unrelated advice. A passing test directly using the edited behavior can still be relevant. Both readers identified a stronger error on three versions of one task. A caller chain was described as proven even though the test configured a different argument handler. It did not exercise the claimed helper.

## Work and elapsed time

| Build | Cases selected / eligible | On hits | On misses | Median share on hits | Median time ratio on real edits | Real edits faster / 8 | Median extra seconds on real passing edits |
|---|---:|---:|---:|---:|---:|---:|---:|
| Release check | 3 / 3,480 | 3 / 16 | 0 / 3,464 | 18.75% | — | — | — |
| Previous check | 3 / 3,480 | 3 / 16 | 0 / 3,464 | 18.75% | — | — | — |
| S1 | 27 / 3,480 | 8 / 64 | 19 / 3,416 | 14.29% | 1.546 | 3 | 0.133 |
| S2 | 27 / 3,480 | 11 / 493 | 16 / 2,987 | 11.43% | 1.092 | 3 | 0.121 |
| S3 | 30 / 3,480 | 14 / 508 | 16 / 2,972 | 14.29% | 1.056 | 3 | 0.170 |

Distinct cases count once per edit across all displayed commands. The median share across all faults and across misses was 0% for every build because most faults received no specific command. This passes the 25% ceiling through abstention. The paired workflow comparison charges a missed selection for its attempted commands and a real fallback run. Each of the eight real faults had three alternating pairs per selector. Each passing real edit was timed once per selector. The release and older check were command comparisons only. These local timings overlap other work on the host and do not establish a small speed difference reliably. None met the required median ratio below 1.

## What the trial tested

An agent has a local diff. It can run the eligible suite immediately, or ask for the first three tests and stop at the first confirmed failure. On a miss it must still run the suite. The [locked protocol](protocol.md) sets the thresholds, including a minimum result in each family and zero tolerance for a command that runs the wrong tests.

The trial used the product at 3.1.0, with the planning and memory changes on local `main` at `d91de2e`. The preserved research branch at `2514a88` supplied the plan and the public development inputs. The two historical warning experiments remained separate.

| Build | Source | What changed | Executable SHA-256 prefix |
|---|---|---|---|
| Release | `e92c126` | Ordinary impact and the original check | `724c9f5b728f` |
| Previous trial | `2dd224a` | Alternative check command list | `b284d73daa0d` |
| S1 | `e0b2da0` | Add executable commands in impact order | `5db5fc475196` |
| S2 | `c0519d8` | Rerank the same test identities using evidence and distinct edits | `906ee3d91b68` |
| S3 | `7de5cd6` | Also look up changed members, verified removals, fixture users and declaring types | `19e76b518484` |

The experimental view on `feat/test-selection` is `code-kb blast-radius --tests-only` or `blast_radius(project_root=…, tests_only=true)`. It never runs a test. A separate evaluator ran the displayed commands on independent copies. A single method could select its own parameter cases. Only exact project, method, case set, multiplicity, outcomes and exit status earned credit. No lower row replaced a failed attempt.

## Integrity of the comparison

- Independent authors prepared 24 tasks, each with a clean base, one fault and two passing edits. The [input lock](input.sha256) covers all 96 source snapshots and the private expectations. The 24 faults include eight each for body, member and indirect changes, with seven multi-change tasks and sixteen ambiguous or parameterized cases. Eight real changes cover three pinned projects. The set includes Python, Go, JavaScript and C#.
- An expanded check against 250 historical edits found a previously used fault mechanism during S1 development. The author replaced it before capturing any candidate answers. All 96 inventories were rerun under the replacement lock. Three registered pytest scopes each cover an entire module.
- The initial S1 and S2 captures disagreed on Git visibility. The evaluator had preserved timestamps on same-size edits. A serial reproduction returned 11 false clean trees. The regression test in `919cdf4` failed before the repair. The corrected evaluator checked Git against the expected paths on every copy, then recaptured all builds with identical input bytes, thresholds and binaries. The earlier captures are excluded.
- Ordinary impact and check JSON matched the release on all 96 snapshots for each selector. S1 preserved impact order separately for commands and locations without commands. S1 and S2 had equal complete candidate, evidence and command sets on every snapshot. Default rows matched the first three retained rows. The static captures were sealed before the execution stage and scoring.
- Linux used Julie 3.14.0 at `references`, Git 2.56.1, Python 3.13.14, pytest 9.2.0, Go 1.27.5, Node 26.15.0 and .NET SDK 10.0.115. The private fixtures, runner output and review notes stay outside version control. Reproduction requires those inputs.

## Public development checks

These cases were visible during development and never count toward the 24 faults.

| .NET change | First failing command in S1 | S2 | S3 |
|---|---:|---:|---:|
| Direct method | 3 | 3 | 3 |
| Transitive consumer | 3 | 3 | 3 |
| Deleted registration | 3 | 3 | 3 |
| New member observed through reflection | — | — | 2 |
| Removed component parameter | — | — | Outside first three |
| Blazor markup | — | — | — |

The [development manifest](development.json) names the inputs on the preserved branch. The clean fixture ran 32 tests. Each change produced one registered failure. All nine S1 commands, nine S2 commands and fifteen S3 commands selected their displayed tests. The failing test for a deleted registration was fifth in ordinary impact. Removing two helper rows put the failing test third even before ranking. A setup call says nothing about the route a client requested.

The eight public Radzen and Flask edits had ten registered failing cases. S1 and S2 reached none. S3 found the Radzen custom-star failure second and omitted Accordion. All three displayed Rating filters ran individually and failed, both as printed and with the manifest's .NET 10 arguments. Two were outside the registered pair, so only the custom-star test counts. Neither Tabs edit received a specific command. No selector reached any of the nine failing Flask cases. The repaired tenant change produced 17 commandless locations. A shared factory or URL cannot establish the application, HTTP verb and path a test exercises.

For all eight edits the CLI and MCP answers agreed, including the `impact` alias. On the same checkout, ordinary check, `--fail-on-proven`, impact, MCP check and Stop decisions matched the release. An independent replay on fresh checkouts changed only `diff_hash` in the ordinary check JSON for four Flask cases. The development harness created new Git base commits with different timestamps. The locked comparison used a fixed commit date. The broken Flask caller still blocked and the repair still cleared. The 47 historical Cobra, Express and Flask bug replays produced identical ordinary symbol and diff answers, excluding elapsed time. The two existing Vue ambiguities and the NodaTime parsing gap remain open.

## Performance on Linux

The combined measurement **failed its stability check**. The S3 warm CLI answer changed on the 21st repetition of the cut diff. The two cut selector rows below come from a separate diagnostic run on identical source, patch, binaries and measurement settings. The other 23 rows are the completed original measurements. The repeat cannot turn the original into a pass.

The five inputs, in row order, were a clean RadzenThemeTest checkout at `2947044`, the Agent-CT compiler fix at `17e1835` over `531b0ee` (two files), twelve selected RadzenThemeTest changes from `2947044` over `37640d8`, nine Agent-CT compiler and runner changes from `4abcacd` over `17415f3`, and thirteen code-kb changes from `f1d2926` over `v3.0.0`. The full fixture lock had SHA-256 `6ef27bc05311795fbaf258f7eaff82cfed22d46851b7322dafa377e504afeb61`.

Each row shows three fresh index runs, then the median and 95th percentile for 30 interleaved warm CLI runs and 61 calls to one live server. Times are milliseconds. Bytes compare CLI JSON with MCP text at depth two and limit 200. Memory is the server's peak and retained resident size in MiB after calls 1, 31 and 61. Counts show **impacted symbols / test locations** for impact and **specific commands / locations without a command** for tests. All completed server series repeated identical text and matched CLI text.

| Diff | View | Build | Cold CLI | Warm CLI | MCP | Bytes | Peak | Retained | Counts |
|---|---|---|---|---|---|---|---:|---|---|
| clean | impact | release | 218 / 188 / 187 | 25 / 29 | 11 / 12 | 315 / 113 | 15.8 | 15.5 / 15.6 / 15.6 | 0 / 0 |
| clean | impact | S1 | 213 / 219 / 187 | 27 / 31 | 10 / 12 | 315 / 113 | 15.2 | 15.1 / 15.2 / 15.2 | 0 / 0 |
| clean | impact | S3 | 223 / 216 / 226 | 27 / 30 | 10 / 11 | 315 / 113 | 15.8 | 15.7 / 15.8 / 15.8 | 0 / 0 |
| clean | tests | S1 | 206 / 211 / 198 | 25 / 33 | 11 / 11 | 183 / 23 | 15.0 | 14.9 / 15.0 / 15.0 | 0 / 0 |
| clean | tests | S3 | 261 / 177 / 162 | 26 / 30 | 10 / 11 | 183 / 23 | 15.8 | 15.7 / 15.8 / 15.8 | 0 / 0 |
| small | impact | release | 1196 / 1127 / 1222 | 327 / 351 | 288 / 320 | 1190 / 1210 | 78.1 | 19.3 / 19.6 / 19.5 | 2 / 1 |
| small | impact | S1 | 1161 / 1127 / 1204 | 319 / 343 | 288 / 327 | 1190 / 1210 | 78.5 | 19.1 / 19.3 / 19.4 | 2 / 1 |
| small | impact | S3 | 1158 / 1109 / 1195 | 324 / 341 | 290 / 348 | 1190 / 1210 | 79.4 | 19.5 / 19.9 / 19.8 | 2 / 1 |
| small | tests | S1 | 1959 / 2008 / 1535 | 344 / 418 | 315 / 398 | 1409 / 856 | 84.2 | 18.7 / 19.0 / 19.1 | 1 / 0 |
| small | tests | S3 | 1736 / 2156 / 1198 | 349 / 399 | 312 / 348 | 1409 / 856 | 79.3 | 19.1 / 19.5 / 19.4 | 1 / 0 |
| mixed | impact | release | 1274 / 255 / 288 | 83 / 92 | 62 / 69 | 1696 / 1358 | 27.5 | 18.4 / 18.8 / 18.8 | 1 / 0 |
| mixed | impact | S1 | 303 / 1069 / 258 | 82 / 91 | 62 / 70 | 1696 / 1358 | 27.3 | 18.3 / 18.7 / 18.7 | 1 / 0 |
| mixed | impact | S3 | 757 / 270 / 264 | 82 / 97 | 66 / 80 | 1696 / 1358 | 28.1 | 18.8 / 19.1 / 19.2 | 1 / 0 |
| mixed | tests | S1 | 330 / 302 / 291 | 77 / 86 | 59 / 66 | 418 / 297 | 27.1 | 18.2 / 18.6 / 18.6 | 0 / 0 |
| mixed | tests | S3 | 308 / 329 / 1195 | 109 / 118 | 100 / 108 | 569 / 454 | 27.8 | 18.7 / 19.0 / 19.0 | 0 / 0 |
| fan-out | impact | release | 1411 / 1444 / 1985 | 383 / 517 | 410 / 1317 | 5058 / 3409 | 81.1 | 18.6 / 19.0 / 19.0 | 8 / 13 |
| fan-out | impact | S1 | 1401 / 2296 / 2213 | 389 / 454 | 379 / 1677 | 5058 / 3409 | 80.1 | 18.2 / 18.6 / 18.6 | 8 / 13 |
| fan-out | impact | S3 | 1321 / 1525 / 2439 | 369 / 439 | 388 / 1521 | 5058 / 3409 | 81.6 | 19.1 / 19.5 / 19.6 | 8 / 13 |
| fan-out | tests | S1 | 1802 / 1688 / 1727 | 406 / 1419 | 395 / 1177 | 5946 / 3119 | 80.9 | 18.4 / 18.5 / 18.6 | 3 / 9 |
| fan-out | tests | S3 | 1984 / 1970 / 1884 | 664 / 2255 | 644 / 2485 | 118493 / 37777 | 81.0 | 19.9 / 20.2 / 20.0 | 3 / 197 |
| cut | impact | release | 6902 / 6605 / 5916 | 1070 / 1256 | 1061 / 2624 | 40205 / 20224 | 141.5 | 20.0 / 20.4 / 20.4 | 48 / 158 |
| cut | impact | S1 | 6696 / 7052 / 6117 | 1090 / 1231 | 1262 / 3802 | 40205 / 20224 | 139.1 | 19.8 / 20.1 / 20.2 | 48 / 158 |
| cut | impact | S3 | 6940 / 6707 / 6685 | 1078 / 1161 | 911 / 1046 | 40205 / 20224 | 140.6 | 20.6 / 20.9 / 21.0 | 48 / 158 |
| cut | tests | S1 | 5543 / 5916 / 5508 | 976 / 1053 | 933 / 967 | 59348 / 29987 | 140.0 | 19.5 / 19.7 / 19.7 | 14 / 144 |
| cut | tests | S3 | 7812 / 7445 / 7222 | 2577 / 2682 | 2567 / 2730 | 60966 / 30468 | 193.0 | 20.9 / 21.1 / 21.1 | 19 / 139 |

### What changed under load

- Some runs overlapped builds and other tests. S1 exceeded the ordinary impact p95 threshold on the fan-out and cut inputs over MCP. A lower-load diagnostic repeated 61 calls per server. Fan-out p95 was 415 ms for release and 384 ms for both S1 and S3. Cut p95 was 951 ms for release and 1,019 ms for S1. The original increases did not repeat. The CLI impact results stayed within the threshold.
- S3 exceeded the selector threshold for both CLI and MCP on both larger diffs. For fan-out the extra work yielded 197 locations linked only by the common name `Test`. Both versions offered the same three commands. Default text grew from 2,265 to 2,531 bytes. In a quieter repeat median MCP time rose from 324 to 574 ms, even as p95 fell from 1,238 to 697 ms. On the cut input the repeat added five commands and about 1.6 seconds to the median query. S3 peaked at 193 MiB. Across all completed series, retained memory grew by less than 0.2 MiB from call 31 to call 61.
- The small and fan-out answers disclosed callers beyond depth two. Fan-out reached 200 identities in S3. Both cut views reached the ordinary 200-row traversal ceiling. Mixed and cut also reported incomplete language coverage. A separate debugger count on the integrated debug binary observed 0, 2, 4, 0 and 0 original reference reports in fixture order. Supplemental checks used 0, 2, 5, 5 and 3 target slots in that diagnostic. Its first four JSON answers matched the release-mode S3 hashes. The slower debug run hit the time limit on the last fixture. The completed warm optimized runs on mixed, fan-out and cut reported the five-target or three-second limit in less than three seconds, indicating all five slots were used. The optimized answers do not expose an exact counter.
- In a controlled diagnostic, the cut command took 2.74 and 2.64 seconds alone before and after three concurrent copies on one CPU. Each concurrent copy took about 6.15 seconds. The only JSON difference was `limits`. The slower calls reported unchecked references and a declaration cut. All 19 commands, 139 other locations and their evidence were unchanged. The original failed run stopped without saving the differing body, so the diagnostic cannot establish exactly what changed in that run.

## Verification

All dates and times in this section are UTC on 22 December 2026. The [input lock](input.sha256) had SHA-256 `31884291f9fa2fbdfe70e3ee364b0ddeddb40b6d3a0dc7c3f0f24573150af37b`.

| Private stage | Start – finish | SHA-256 prefix of stage lock |
|---|---|---|
| Baseline | 03:00:56 – 03:02:06 | `3ff24b93c828f0bd` |
| S1 | 03:02:06 – 03:02:27 | `6624cecc0a6a72f8` |
| S2 | 03:03:09 – 03:03:33 | `abae8f68daec9a2a` |
| S3 | 03:07:04 – 03:07:18 | `242c149b01a4ced7` |
| Execute | 03:07:46 – 03:08:15 | `5b1638186edd7e37` |
| Timing | 03:11:33 – 03:25:54 | `4386f7300db690cd` |
| Score | 03:32:55 – 03:32:56 | `3e76dd5798e6e67a` |

### Stage checks on Linux

| Stage | Focused verification before scoring |
|---|---|
| S0 | 12 runner tests and 13 evaluator tests including the Git timestamp regression after the correction |
| S1 | 14 core selector tests, six CLI tests, 38 runner tests and 24 recovery tests |
| S2 | 17 core selector tests, 65 impact tests and three concurrent snapshot tests |
| S3 | 26 core selector tests, seven CLI tests, eight Git span tests, four cross-language graph tests, three conformance tests and 38 runner tests |

The conformance suite checks extraction across the 42 pinned languages. The [language notes](../../docs/language-support.md#experimental-test-selection-for-a-diff) distinguish general support from specific fixture, owner and runner rules. The actual fault comparison covered four runner families.

### Integrated Linux checks

The Linux branch checks ran from 03:05 to 03:20 on the integrated S3 source. The only subsequent Rust change, `7c036e3`, added an assertion to a mixed-deletion unit test. That test, formatting and Clippy passed again. No product or evaluator change followed scoring.

- `cargo build --release --locked`, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo package -p code-kb-core --locked` and `cmp AGENTS.md CLAUDE.md` passed.
- `RUST_TEST_THREADS=2 cargo test --workspace --locked` passed 2,547 tests with none ignored. This included edit checks, one-call context, CLI, MCP, recovery, hooks, snapshot consistency, language conformance and runner coverage. Shared reference proof and labels stayed unchanged, so the separate reach gate did not apply.
- `python3 -B -m unittest discover -s scripts -p 'test_*.py'` passed 329 with one skip. The skipped pytest inventory test passed separately with the pinned interpreter. `node --test tests/plugin/*.test.cjs` passed all 22 tests.
- Performance ran from 03:09 to 03:28. The cut repeat ran from 03:30 to 03:37. Load and target-count diagnostics are separate from the frozen scores.

### Windows NTFS checks

Windows 11 x64 passed **176 distinct tests** on `7c036e36d39b7257d3ae415bb97f8c7d7d5037a9` between 03:35 and 03:47. The guest used Rust 1.98.0 and Julie 3.14.0 with executable SHA-256 `9de1e3089ba62c4395e3c8fe43e1dcd22f247d7b7ab298c6663f2234bc675751`. A stuck connection after the initial eight tests prompted a successful repeat. Each test counts once.

| Target | Passed |
|---|---:|
| Git diff unit tests | 8 |
| CLI and MCP test selection | 7 |
| Core test selection | 24 |
| Report recovery | 24 |
| Impact snapshot | 3 |
| Cross-language graph | 4 |
| Language conformance | 3 |
| Test command languages | 38 |
| Ordinary impact | 65 |

```powershell
cargo test --locked -p code-kb-core --lib selection_diff -- --test-threads=1
cargo test --locked -p code-kb-core -p code-kb-cli --no-fail-fast --test test_selection_test --test blast_snapshot_test --test test_command_languages_test --test report_recovery_test --test cross_language_graph_test --test language_conformance_test -- --test-threads=2
cargo test --locked -p code-kb-core --test blast_radius_test -- --test-threads=1
```

Windows coverage was limited to these targets. Linux covered the two Unix-only core selector cases for external symlinks and unsafe paths. The full Windows workspace, Windows ARM and macOS were unverified. The private command study and timings ran on Linux only.
