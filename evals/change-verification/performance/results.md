# Explicit-check performance run: 75801ce

The paired gate completed with no failed samples. It ran 3 fresh-index checks and 30 warm checks per binary and fixture, plus 3 fresh live-server processes per binary and fixture, each serving 30 `check_edit` requests. The full run took 5m 40s.

## Inputs and environment

- Old binary: code-kb 3.1.0, source `e92c126`, SHA-256 `724c9f5b728fba7a2272ea6169132a6aa68d7ca8d85f524b721123e0f7d4041e`.
- Candidate: code-kb 3.1.0 at `75801cefb4a6eb1a9260691b70a929a340def598`, SHA-256 `f92f6fbbc78b84700fbd62db4e410912807c987d30ddfa4cf545a53895521183`.
- Julie: 3.14.0, extraction level `references`, SHA-256 `1d1d8c8392b2846ef186a797fd84e01ee84149bd797ef672b30eb0c45ecdf077`.
- Host: Linux `7.3.9-300.fc45.x86_64`, x86_64, 12th Gen Intel Core i9-12950HX, 24 logical CPUs, Python 3.15.3, Git 2.56.1.
- `RUST_TEST_THREADS=2 cargo test --workspace --locked` was active from the beginning through the end of the gate. `ps` also observed intermittent `dotnet test` runs and other candidate `code-kb check` processes from concurrent replay work. Treat these as loaded-host measurements; the co-load can distort elapsed times.
- Each arm used its own fresh copy of the identical frozen input. `CODE_KB_NO_TELEMETRY=1` and the pinned `JULIE_EXTRACT_BIN` were set for every process.

## Report counts and output sizes

Finding counts below came from one separate, untimed JSON check per arm and fixture on the same frozen inputs. The timed gate independently recorded shape-change counts, cuts, unchecked counts, and JSON byte sizes.

| Fixture | Changed files | Shape changes, old → candidate | Candidate findings | Cut / unchecked symbols | Timed JSON bytes, old → candidate |
|---|---:|---:|---|---|---:|
| Clean body edit | 1 | 0 → 0 | 0 | None | 337 → 355 |
| C# parameter marker loss | 1 | 0 → 0 | 1 `marker_removed` | None; 1 test has no known run command | 337 → 1,831 |
| Mixed route, convention, and shape edit | 3 | 2 → 2 | 2: `registration_removed`, `missing_convention` | None | 1,054 → 2,572 |
| 40-signature cut | 1 | 30 → 30 | 0; limit leaves no room for advisory checks | `Checked 30 of 40`; 10 unchecked in both arms | 7,625 → 7,709 |

The mixed fixture metadata estimated one shape change, but both binaries actually reported two: `create` as `signature changed` with no outside sites, and `parse_payload` as parameters `1 → 2` with one proven site. The candidate reported both expected advisory families. The clean fixture stayed silent, and the cut fixture correctly preserved the 30-symbol limit while saying advisory checks had no room.

## CLI timings

Cold times are the three individual first checks on fresh indexes. Warm columns show median / p95 across 30 checks.

| Fixture | Old cold ms | Candidate cold ms | Old warm median / p95 ms | Candidate warm median / p95 ms | p95 delta / investigation threshold |
|---|---|---|---:|---:|---:|
| Clean | 392.9, 497.3, 438.3 | 348.9, 506.1, 452.2 | 169.3 / 264.3 | 145.8 / 226.6 | −37.7 / 100 ms |
| Small | 760.3, 330.8, 423.3 | 489.0, 426.5, 492.0 | 261.9 / 1,649.3 | 279.9 / 1,597.7 | −51.6 / 329.9 ms |
| Mixed | 325.1, 376.0, 390.8 | 413.6, 573.4, 382.4 | 233.7 / 1,342.3 | 236.8 / 926.9 | −415.4 / 268.5 ms |
| Cut | 634.1, 796.4, 996.0 | 585.8, 1,036.4, 833.1 | 280.3 / 816.4 | 264.6 / 950.0 | +133.6 / 163.3 ms |

The proposed p95 investigation rule is an increase above `max(20% of old p95, 100 ms)`. No fixture crossed it. Cut is the only warm p95 increase; its +133.6 ms is below the 163.3 ms threshold. Cold times vary substantially under the concurrent test and replay load.

## Live-server RSS

Each value is the median of 3 fresh live `serve` processes. Peak is Linux `VmHWM`; retained is `VmRSS` after 30 identical `check_edit` requests. Growth is the retained RSS after request 30 minus retained RSS after request 1.

| Fixture | Old peak / retained / growth MiB | Candidate peak / retained / growth MiB |
|---|---:|---:|
| Clean | 16.27 / 16.22 / 0.25 | 17.59 / 17.14 / 0.27 |
| Small | 15.65 / 15.64 / 0.23 | 26.38 / 18.61 / 0.39 |
| Mixed | 25.18 / 17.97 / 0.38 | 25.97 / 18.43 / 0.38 |
| Cut | 17.56 / 16.88 / 0.28 | 18.28 / 17.61 / 0.35 |

The small candidate has a higher peak HWM by 10.73 MiB and retained RSS after 30 requests by 2.97 MiB. That is a fixed memory-cost difference worth keeping in view. It did not continue to climb with repeated requests.

## Small-case stabilization diagnostic

One old and one candidate server each handled 120 requests on the same frozen small fixture. Values are MiB sampled after the listed request; each process handled all samples in one session.

| Requests | Old retained RSS | Candidate retained RSS | Old peak HWM | Candidate peak HWM |
|---:|---:|---:|---:|---:|
| 1 | 15.53 | 18.22 | 15.56 | 26.24 |
| 30 | 15.80 | 18.64 | 15.80 | 26.24 |
| 60 | 15.79 | 18.65 | 15.79 | 26.24 |
| 90 | 15.80 | 18.62 | 15.80 | 26.24 |
| 120 | 15.79 | 18.65 | 15.79 | 26.24 |

Both arms plateaued after request 30. From request 30 to 120, candidate retained RSS changed by about 0.02 MiB and old RSS was flat within sampling noise. The candidate retained roughly 2.9 MiB more than the baseline on this fixture. Neither showed sustained growth.

## Artifacts

- Full paired sample record: `target/verification/performance/results/75801ce/results.json`.
- Untimed finding and shape counts: `target/verification/performance/results/75801ce/advisory-counts.json`.
- Same-process 120-request diagnostic: `target/verification/performance/results/75801ce/diagnostic-small-rss.json`.
- The frozen lock is `evals/change-verification/performance/baseline.json`.
