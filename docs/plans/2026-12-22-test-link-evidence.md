# Proving which changes a test exercises

**Goal** — Recover useful exact test commands when the index can identify the affected implementation or value. Keep ambiguous names as leads.

**Research status, 2026-12-23**

See the [locked protocol](../../evals/test-selection/evidence/protocol.md)
and [results](../../evals/test-selection/evidence/results.md). The code-kb changes are local.
The Node and Python allocation cases need the separate research extractor. The released extractor pin did not change.
The shared report checks the bindings. The graph skips the ancestry query only for a complete empty owner map.
The lock includes real library source files in isolated projects. A separate Go package replay used all ten original tests. Full repository trials remain open.

**Starting point** — Work locally on `feat/test-selection` from `39f8986`, which includes the [Julie 3.15.0 release](https://github.com/anortham/julie-extractors/releases/tag/v3.15.0). The [diagnosis](../../evals/test-selection/diagnosis/results.md#where-the-evidence-stopped) describes eight opportunities. Seven already had runnable commands. The Node dispatch case also needs independent runner detection. The three other Node runner misses are outside this plan.

**Architecture** — Use Julie's schema 9 facts and bounded Rust/SQLite queries. Resolve calls in shared reference logic, then let the existing impact walk and `EvidenceMap::record_report` carry the evidence to the selector. Keep changed-value matching specific to the diff. Keep command generation independent. No new CLI or MCP surface, installation, promotion, push or release.

## Global constraints

- Keep the [original trial](../../evals/test-selection/protocol.md), locks, hashes, evaluator and scores frozen on 3.14. Use new projects for development and separate unseen projects for evaluation. Count faults and methods separately. The 23 affected methods in one Python project represent one fault.
- Preserve scope, overload, owner, language compatibility and package checks. No proof by name, path proximity or unverified source text. Every hop must have evidence. Preserve removed targets, uncertainty, existing depth, time, row and output limits and the [bounded evidence rules](../decisions/003-bounded-receiver-evidence.md).
- Use real extraction. Inventory the applicable constructs across all 42 language IDs before changing shared logic. Exercise each applicable language and record missing coverage in `docs/language-support.md`. If a fact is absent, keep the case unproven, reduce it to a valid fixture for julie-extractors and specify the required output. Add and test that fact upstream before consuming it through a verified pin. No speculative schema dependency.
- Commit local slices serially. The owner of each task also owns its coverage notes and tests. Run focused tests red then green. Each slice must stand alone and preserve prior controls. Stop a failed slice from advancing until repaired or a missing upstream fact is documented.

## Verification strategy

Use `cargo test --workspace --locked --test test_selection_test` for core selection and CLI/MCP parity. Run `cargo test --locked -p code-kb-core --test reference_report_test` and `--test nested_receiver_test` for shared binding changes. Verify selected identities by collecting and executing argv directly in isolated trusted projects, including parameters and package boundaries. Compare base, fault, relevant passing edit and unrelated edit with identical discovery and skips. A passing test can be relevant.

At the combined gate run the repository build, format, Clippy, plugin and workspace tests on Linux and restore and run the workspace suite on Windows. Measure warm query p95 and retained server memory on identical inputs before and after. Investigate increases over the larger of 100 ms and 20%, or sustained memory growth. Record revision, binary hashes, platform, command, time, results and skipped checks in the new evaluation report. Never count unknown checks as passes.

## Parallel execution contract

Execution is serial because the query builders, evidence records and regression fixtures overlap. Paths in the table are relative to `crates/code-kb-core/` unless prefixed by `repo/`. Each row defines file ownership and dependency.

| Task | Files | Dependency |
|---|---|---|
| 0. Baseline | repo/evals/test-selection/evidence/protocol.md, repo/scripts/selection_evidence.py, repo/scripts/test_selection_evidence.py | Freeze expectations first |
| 1. Python imports | src/reference_report.rs, tests/reference_report_test.rs, tests/test_selection_test.rs | Baseline |
| 2. Inline instances | src/queries.rs, src/reference_report.rs, tests/nested_receiver_test.rs, tests/test_selection_test.rs | Reuse unique import resolution |
| 3. Go wrappers | src/queries.rs, src/reference_report.rs, tests/reference_report_test.rs, tests/test_selection_test.rs | Share package binding with task 2 |
| 4. Python fields | src/queries.rs, src/reference_report.rs, tests/nested_receiver_test.rs, tests/test_selection_test.rs | Compose tasks 1 and 2 |
| 5. Removed attributes | src/test_selection/subjects.rs, src/test_selection.rs, tests/test_selection_test.rs | Reuse owner evidence |
| 6. Dispatch keys | src/test_selection/subjects.rs, src/test_selection.rs, tests/test_selection_test.rs | Share changed-value handling |
| 7. Independent check | repo/crates/code-kb-cli/tests/test_selection_test.rs, repo/evals/test-selection/evidence/results.md | Freeze candidate after all slices |

### 0. Establish the 3.15 baseline

Use the [fresh observations](../../.memories/2026-12-22/150030_1792.md) as development hypotheses. Build paired small projects with the same reachable call and one changed source of ambiguity. Record the changed symbol, each proven or missing hop, selected identity, reason, command and actual runner membership. Keep runner absence distinct from weak evidence.

- [x] Reproduce each mechanism with an independent lookalike control. Confirm the failing test actually detects the fault. Record behaviors already fixed by 3.15.
- [x] Before coding, lock a separate unseen set with positive and unrelated controls for every mechanism, including real projects, expected identities and supported runners. Keep evaluation inputs outside development. Test the harness with `python3 -B -m unittest discover -s scripts -p 'test_selection_evidence.py'` and commit the protocol and baseline.

### 1. Pair Python stubs with their runtime definitions (one fault)

Start at `other_import_matches` and `imported_definitions`. Resolve the import binding through package aliases and demonstrable re-exports. Associate overload declarations in a sibling stub only with a unique runtime definition in the same importable module and qualified owner. Preserve stubs for lookup.

- [x] A direct import and a package alias through a literal wildcard export retain both exact commands when a matching stub is added. On 3.15 the fresh control still drops from two to zero. Check a helper hop separately.
- [x] Stub-only packages, shadowing, dynamic or conflicting exports and competing runtime modules cannot acquire unsupported proof. A rival outside a direct import must leave that direct call intact. Run reference and selection checks and commit.

### 2. Resolve methods on freshly constructed values (three faults)

Feed uniquely bound Python class construction and Go composite literal types into the same owner checks as typed locals. Prefer structured receiver evidence. Check that the call belongs to this expression and scope.

- [x] Inline and local forms select the same test for Python and both Go cases, including a qualified type. A rival method on another type receives no credit.
- [x] Reject unknown factories, shadowed constructors, ambiguous owners and reassigned locals. Run receiver and selection checks and commit.

### 3. Follow a Go package call through a wrapper (one fault)

Share the module and import resolution behind `go_import_owner_sql` with package functions. Resolve the qualifier, explicit alias, nearest module and exact target package before letting the existing walk traverse the wrapper.

- [x] A test of the wrapper reaches the unique changed function with both hops visible, including an external test package. A same-name function in a different package gets no credit.
- [x] Test nested modules, unresolved replacements, shadowed aliases and competing build variants. Preserve uncertainty when the active implementation is unknown. Run reference and selection checks and commit.

### 4. Bind a Python configuration field (one fault)

Extend `typed_receiver_chain_owner_sql` and its shared proof inputs only where needed. Bind the local instance, field declaration through inheritance, and declared factory return to the exact method owner.

- [x] Direct calls and calls through a loader identify the changed method. Test a typed root and a root inferred from construction.
- [x] An override, reassignment, conflicting factory result or ambiguous base breaks the affected chain. Verify bounded query cost, run receiver and selection checks and commit.

### 5. Follow a renamed class attribute (one fault)

Use the old-side declaration and matching reads through a property getter. Narrow `subjects_at` to supported, owned value changes. Keep ordinary variables excluded.

- [x] Renaming or deleting a read attribute links its getter's tests to the old owner and changed line. Same-name attributes elsewhere, writes alone and unused additions cannot authorize commands. Run selection checks and commit.

### 6. Prove a Node dispatch key (one fault)

First inspect 3.15 facts for the changed entry, table identity, lookup and literal argument. The 3.14 trace lacked key-specific facts. Require a bounded connection between the test argument and the changed entry, even when multiple keys share a handler.

- [x] Distinguish the edited key from another key, a different table and a dynamic argument. Exercise a configured runner and a project without runner evidence. Only the former may get a command. Record runner absence separately.
- [x] If Julie lacks the key relation, deliver the extractor regression and contract described above. Keep the slice open until the consumer passes real extraction and selection checks. Commit each verified part separately.

### 7. Decide whether the evidence improved

Compare the frozen 3.15 baseline and candidate on the same unseen inputs. Keep the command gate, ordering, pagination and runner configuration fixed. Record exact top-three fault hits, relevant passing edits, unrelated commands, command membership, breadth, latency and time including full-suite fallback. Report unsupported cases in the denominator.

- [x] Require net new exact fault hits, no lost baseline hits, zero wrong identities, zero commands on unlinked controls and no unsupported proof. Require parity across CLI and MCP and no lost proven references. Attribute improvements by mechanism and reject any slice that trades precision for coverage.
- [x] Run the combined gate, document unresolved gaps and commit the report. This study decides which changes to keep on the research branch. A default product change requires a separate decision.
