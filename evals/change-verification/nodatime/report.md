# NodaTime development baseline

## Result

The released 3.1.0 check misses the `[Pure]` requirement on both added methods. Its text and JSON CLI results, plus the equivalent MCP `check_edit`, report no shape change for the faulty and conforming patches. The protected purity test rejects only the faulty patch.

The task comes from the frozen NodaTime case at `649ce5a1c8ddf439eaed7b3bf9157882363cb937`. The request and accepted reference patch match the October task. The corrected frozen case adds the existing `AllPublicStructMethodsArePure` test to the public grading commands; it does not change the request or patch. The task asks for calendar-neutral comparisons on `LocalDate` and `LocalDateTime` while retaining calendar-sensitive `CompareTo`, equality, and operators.

## Reproduction inputs

| Item | Identity |
|---|---|
| NodaTime source | `649ce5a1c8ddf439eaed7b3bf9157882363cb937` |
| Corrected case tree | `80ac1e39e6333f5e2723371b800d1c852510e14966b870c4fbdd62ed244e00df` |
| `case.json` | `c36c5556e7510f4a64b571952bcf89c295b13e73907b6cf3391705ff4254c7ed` |
| Request | `3e517864268aa4954b1b519ecd26b50143b9f3033491a71084c311afce4b50af` |
| Accepted patch | `14b7a9bdd6a1fd0ee6a025f8ed860e7d0202c6fba098d8cadc85897514918be3` |
| Hidden contract test | `1c281a6a669808ecb5fbeebc8c612fd4657a23358031e294b5cb7cead61516cf` |
| Released checker | code-kb 3.1.0, SHA-256 `724c9f5b728fba7a2272ea6169132a6aa68d7ca8d85f524b721123e0f7d4041e` |
| Extractor | julie-extract 3.14.0, SHA-256 `1d1d8c8392b2846ef186a797fd84e01ee84149bd797ef672b30eb0c45ecdf077` |
| Test runtime | .NET SDK 10.0.115, runtime 10.0.15, VSTest 18.0.2 |

The original frozen NuGet input hash is `b33c5d38a4b9541a64ea5105150e5bbcd49ba2b5a7cd583b7cdee8faf9cb11dd`. That prepared archive is not available in this environment. The replay used the installed global NuGet cache with the case-pinned package versions and the same `net10.0` filters. It ran on SDK 10.0.115; the original tool archive’s exact SDK version was not recorded in the available case metadata. The public checks and reference patch passed.

## Variants and checks

Each variant was created from a fresh copy of the pinned source. The faulty patch is the accepted reference patch with only its two added `[Pure]` lines removed. The conforming control is the unchanged accepted patch. A separate control only wraps an existing `GetHashCode` expression onto the next line. Hidden grading code was overlaid only in test workspaces, not in code-kb workspaces.

| Variant | LocalDate / LocalDateTime tests | Calendar-neutral contract | Purity test | 3.1.0 `check --base HEAD` |
|---|---:|---:|---:|---|
| Pinned base | 248/248 passed | Expected compile failure: 5 missing-method diagnostics | 1/1 passed | No changed shape |
| New methods without `[Pure]` | 248/248 passed | 2/2 passed | Failed; names both new methods | No changed shape |
| Accepted patch with `[Pure]` | 248/248 passed | 2/2 passed | 1/1 passed | No changed shape |
| Formatting-only control | Not run | Not run | Not run | No changed shape |

For all four code-kb workspaces, text and JSON checks exited 0. The faulty and conforming JSON results each report two changed files and empty `changes`, `tests`, and `cuts`. The formatting control reports one changed file and the same empty result. MCP `check_edit` matches the text CLI result for the faulty, conforming, and formatting variants; its listed schema requires `project_root`.

`blast-radius` on the faulty and conforming diffs is file-wide: both report 20 of 59 likely tests and 20 of 42 impacted symbols, without naming either added method as a failing test. The formatting control reports 3 likely tests and no downstream callers. The protected purity test is the only check here that isolates the missing marker.

## Extracted marker counts

Counts below come from `symbols` and `symbol_annotations` in the Julie 3.14.0 artifact for the pinned base. “Direct methods” are `kind=method` rows whose `parent_symbol_id` is the type. Public counts include static methods. Pure markers all have `annotation_key=pure` and no carrier.

| Type | Direct methods / `[Pure]` | Public methods incl. static / `[Pure]` | Public instance / `[Pure]` | Public static / `[Pure]` | Private instance / `[Pure]` | Public instance `int` methods / `[Pure]` |
|---|---:|---:|---:|---:|---:|---:|
| `LocalDate` | 53 / 20 | 47 / 20 | 26 / 20 | 21 / 0 | 5 / 0 | 2 / 0 |
| `LocalDateTime` | 53 / 26 | 48 / 25 | 31 / 25 | 17 / 0 | 4 / 0 | 2 / 0 |

Each same-return public instance `int` group consists of `CompareTo` and `GetHashCode`. Neither has `[Pure]`; the existing purity test exempts those exact names. The test also exempts `Equals` and `ToString`. After excluding those exact names, the remaining public-instance peer counts are 20/20 and 25/25. This is descriptive evidence only; the candidate will not encode these exceptions.

The candidate’s general sibling comparison sees all direct method siblings, including static and private methods: 20/53 for `LocalDate`, 26/53 for `LocalDateTime`. Including all public methods gives 20/47 and 25/48. Public-instance-only cohorts are 20/26 and 25/31: both exceed two-thirds but neither is unanimous. The same-return groups have only two peers and no markers. Under the planned minimum of three unanimous comparable peers, this historical task is a measured miss. Lowering the threshold or encoding the test’s special-name exemptions would change the agreed rule.

## Reproduce and compare V2

`replay.py` checks the frozen input hashes, requires a clean source checkout at the exact pin, creates fresh isolated workspaces, runs CLI and MCP checks, captures blast-radius output, counts Julie marker rows, and runs the public and hidden tests. It refuses to overwrite an existing output directory.

```bash
python3 evals/change-verification/nodatime/replay.py \
  --source /tmp/change-verification-nodatime/source-full \
  --code-kb "$PWD/target/verification/old/code-kb" \
  --extractor "$PWD/.tools/julie-extract" \
  --out /tmp/change-verification-nodatime/replay-3.1.0
```

For the V2 comparison, rerun the same command with the built candidate binary and a fresh `--out` path. The expected comparison is explicit: the candidate should retain a clean result for the conforming and formatting controls; the faulty NodaTime addition remains a miss under the general, unanimous-peer gate unless the implementation’s documented comparability rule admits it. Record the candidate’s full `check_edit` output and test results beside this baseline; do not count the historical miss as a successful V2 finding.

The V0 scratch output used for this report is `/tmp/change-verification-nodatime/replay-3.1.0`; it is not part of the frozen study artifacts or this repository diff.
