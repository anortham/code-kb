# NodaTime development replay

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

The context tool considers all direct method siblings, including static and private methods. 20/53 for `LocalDate`, 26/53 for `LocalDateTime`. Including all public methods gives 20/47 and 25/48. Public-instance-only cohorts are 20/26 and 25/31: both exceed two-thirds but neither is unanimous. The same-return groups have only two peers and no markers. Under the planned minimum of three unanimous comparable peers, this historical task is a measured miss. Lowering the threshold or encoding the test’s special-name exemptions would change the agreed rule.

## Reproduce and compare V2

`replay.py` checks the frozen input hashes, requires a clean source checkout at the exact pin, creates fresh isolated workspaces, runs CLI and MCP checks, captures blast-radius output, counts Julie marker rows, and runs the public and hidden tests. It refuses to overwrite an existing output directory.

```bash
python3 evals/change-verification/nodatime/replay.py \
  --source /tmp/change-verification-nodatime/source-full \
  --code-kb "$PWD/target/verification/old/code-kb" \
  --extractor "$PWD/.tools/julie-extract" \
  --out /tmp/change-verification-nodatime/replay-3.1.0
```

Use a fresh output directory and the candidate binary for the V2 comparison. The old binary reported no change on the faulty and conforming additions. V2 discloses the pre-existing parser errors instead. The absence of an advisory on the conforming and formatting controls does not certify either edit.

The V0 scratch output used for this report is `/tmp/change-verification-nodatime/replay-3.1.0`; it is not part of the frozen study artifacts or this repository diff.

## V2 replay

### Replay identities

- Source task: NodaTime `649ce5a1c8ddf439eaed7b3bf9157882363cb937`.
- Extractor: julie-extract 3.14.0, SHA-256 `1d1d8c8392b2846ef186a797fd84e01ee84149bd797ef672b30eb0c45ecdf077`.
- V2 f3f351b binary: SHA-256 `e0f3354d05df401a4c1b5f43924d57c389c7a37691dc9cc198417dc2236b7f80`.
- Final 75801ce binary: SHA-256 `f92f6fbbc78b84700fbd62db4e410912807c987d30ddfa4cf545a53895521183`.
- Both binaries report `code-kb 3.1.0`.

The full f3f351b replay completed with expected test exit statuses. The baseline’s hidden contract test fails because the methods are absent, its public LocalDate and LocalDateTime suite passes 248/248, and its purity test passes 1/1. The patch without `[Pure]` passes the 248 public tests and both contract tests, then fails the purity test with exactly `LocalDate.CompareToIgnoringCalendar` and `LocalDateTime.CompareToIgnoringCalendar`. The accepted patch with both markers passes all three test scopes. The final 75801ce replay did not rerun .NET tests.

### Candidate check results

The f3f351b and final 75801ce check results have no findings for the missing-marker or conforming patches. Both report an incomplete check with no shape changes confirmed. The final binary reports a clean baseline with no changed files.

The incomplete result comes from four extractor diagnostics already present on the pinned base. Julie reports an `error` and a `missing` diagnostic on the same valid C# statement in each file:

| Source | Diagnostic | Position | Source text |
|---|---|---|---|
| `src/NodaTime/LocalDate.cs:869` | `error` | line 869, columns 30–39, bytes 44915–44924 | `Unsafe.AsRef(in this) = pattern.Parse(text).Value;` |
| `src/NodaTime/LocalDate.cs:869` | `missing` | line 869, column 57, byte 44942 | same statement |
| `src/NodaTime/LocalDateTime.cs:1002` | `error` | line 1002, columns 30–39, bytes 51818–51827 | same statement |
| `src/NodaTime/LocalDateTime.cs:1002` | `missing` | line 1002, column 57, byte 51845 | same statement |

`message` is null for all four rows. The same diagnostic pair persists in the fault and conforming workspaces, at shifted lines 877/1014 and 878/1015 respectively. The formatting control retains them at 870/1002. The fault and conforming text checks both say advisory checks were skipped for both files, then report that potential moves prevent checking additions and HTTP registrations. JSON `findings` is empty. Formatting has the same cuts for `LocalDate.cs` only. This run does not establish whether the unanimous-peer rule would report the addition because the parser guard skipped that check.

The marker counts remain non-unanimous in the general method sibling set:

| Type | Direct methods / `[Pure]` | Public incl. static / `[Pure]` | Public instance / `[Pure]` | Public static / `[Pure]` | Public instance `int` peers / `[Pure]` |
|---|---:|---:|---:|---:|---:|
| `LocalDate` | 53 / 20 | 47 / 20 | 26 / 20 | 21 / 0 | 2 / 0 |
| `LocalDateTime` | 53 / 26 | 48 / 25 | 31 / 25 | 17 / 0 | 2 / 0 |

The two same-return peers are `CompareTo` and `GetHashCode`, both unmarked. The full owner-method sibling rates are 20/53 and 26/53; public-only rates are 20/47 and 25/48. Public-instance rates are 20/26 and 25/31, above two-thirds but not unanimous. The exact three-peer unanimous gate therefore cannot be considered satisfied by these facts. All extracted markers use `annotation_key=pure` with no carrier.

### Final CLI/MCP parity

The final binary was run against the already prepared f3f351b baseline, missing-marker, conforming, and formatting workspaces. CLI `check --base HEAD` matched MCP `check_edit` output on all four, ignoring only a trailing newline. CLI `blast-radius` matched MCP `blast_radius` on all four, including the clean baseline. Every CLI command and MCP call exited successfully; the `check_edit` schema still requires `project_root`.

- Clean baseline: reports no changed files and no shape changes.
- Missing-marker and conforming patches: identical check result, incomplete because both files have the parse diagnostics above; no findings in JSON.
- Formatting control: incomplete because `LocalDate.cs` has those diagnostics; no findings in JSON.
- Fault and conforming blast radius: both show 20 of 59 likely tests and 20 of 42 impacted symbols.
- Formatting blast radius: shows 3 likely tests and no downstream callers.

The capitalization-only change in MCP offset help did not alter these responses. Exact CLI and MCP outputs, JSON summaries, and parity booleans are saved under `/tmp/change-verification-nodatime/parity-75801ce/`. The full f3f351b replay and parser-diagnostic export are under `/tmp/change-verification-nodatime/replay-v2-f3f351b/`.
