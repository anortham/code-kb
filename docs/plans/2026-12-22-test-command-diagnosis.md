# Why a test name can lose its command

**Investigation plan · 22 December 2026 · Local research only**

**Goal** — Explain each of the 11 faults where the selector found a failing test name but offered no command for it. Decide which missing evidence, if any, is worth fixing first.

**Spec** — Follow the [closed trial protocol](../../evals/test-selection/protocol.md), [results](../../evals/test-selection/results.md), [runner rules](../reach-sections.md#tests-that-call-or-use-it) and [language coverage](../language-support.md#experimental-test-selection-for-a-diff).

## Start with two separate questions

1. **Can the runner execute this exact test?** Establish which project, method and parameter cases would actually run. A name in an index is a lead.
2. **Should an agent run it for this edit?** Establish which changed operation the test exercises. A perfectly runnable test can use a different handler or only start the server.

The released impact walk put a failing name in the first three on 14 of 24 faults. The expanded selector (S3) found one anywhere on 16 and reproduced a failure with a displayed command on five. These counts use different lists and cutoffs. Join them by fault and identity before attributing a loss.

| S3 observation | Faults | Runner breakdown | First question |
|---|---:|---|---|
| Exact failure reproduced | 5 | 1 pytest, 2 Go, 2 .NET | Can the investigation explain the successes too? |
| Stronger link, no specific command | 3 | 3 Node | Did the runner go unrecognized? |
| Name match only | 4 | 2 pytest, 2 Go | Which receiver, import or owner would distinguish the right target? |
| Location without a confirmed link | 4 | 2 pytest, 1 Go, 1 Node | Was the link absent, discarded, or too costly to check? |
| Failing name absent | 8 | 5 pytest, 1 Go, 2 .NET | Where did discovery stop? Keep these outside the 11. |

The breakdown uses the saved [name-matching rule](../../scripts/selection_replay.py#L466) and counts faults once regardless of how many test cases failed. Both .NET misses were discovery misses. Use the two .NET successes to check project and filter identity.

**First lead.** All three faults with stronger links and no command were Node tasks. The matching files mention `node:test`, yet their nearest `package.json` has neither a test script nor a recognized alternative runner dependency. A fourth Node fault shares this configuration and also lacks a confirmed link. [Runner detection](../../crates/code-kb-core/src/test_commands.rs#L736) looks at the package. The [evaluator](../../scripts/precision_runner.py#L123) already knows which runner to start. Test whether that difference explains the missing commands.

Even recovering all three stronger-link misses would take five hits to at most eight, short of the previous requirement of twelve. The other eight commandless faults need separate investigation. [`selected`](../../crates/code-kb-core/src/test_selection.rs#L383) can discard a constructed command and hide an earlier rejection reason when the link is weak. The final message cannot tell us how many have both problems.

## Scope and design

**Architecture and tools** — Use a small offline Python reader, the existing shell-free runner and disposable Git fixtures with Julie 3.14.0 at `references`. Trace the existing Rust decision points only where the saved answers cannot distinguish causes. The product stays unchanged.

**Architecture quality** — Keep discovery, test identity, command construction, evidence of use and observed runner results separate. Preserve every rejection along a path. Derive counts from recorded decisions, never by parsing human-readable reasons.

### Global constraints

- Work on `feat/test-selection` using the local evidence at `d1fcef8` and frozen S3 source `7de5cd6`. Keep `main` and `feat/change-verification` untouched. The request covers this plan. Execution and any subsequent product work are separate decisions.
- Read the original inputs and stage outputs in place. No rescoring, tuning, new thresholds, replacement commands in old results or modifications to frozen scripts, fixtures, binaries or locks. Use a new ignored `target/selection/diagnosis/<run>/` directory. Publish only aggregate findings and independent minimal examples.
- Use the same indexed snapshot, path and freshness checks, depth two, 200-row limit, five extra targets and shared three-second allowance. Preserve unknowns and cuts. No CLI, MCP, hook, ranking, extractor, runtime dependency or installation changes.
- Only the offline harness runs project tests. Use [`snapshot`](../../scripts/selection_replay.py#L250) for trusted archived inputs, with a separate disposable copy per attempt. Never evaluate a command string through a shell. Preserve runner allowlists, project boundaries and argument checks. Keep source, private names, full commands and raw failures out of tracked reports.
- Cover the four measured runner families. Record platform and language gaps. Any later shared rule must satisfy [project-wide language and Windows requirements](../../AGENTS.md), including valid controls. No rollout, push or PR.

## Verification strategy

- **Worker checks.** Use `razorback:test-driven-development` for new diagnostic helpers. Run `python3 -B -m unittest discover -s scripts -p 'test_selection_diagnosis.py'` for the reader and its focused tests. Each fixture author runs only their assigned controls. Fix failing diagnostics and preserve the failed evidence.
- **Combined checks.** Run the new tests plus `test_selection_replay.py` and `test_precision_runner.py` with the same discovery command and each corresponding filename. Use the pinned interpreter and dependencies from the [replay instructions](../../evals/test-selection/protocol.md#replay). Report skips, drift and unsupported commands separately.
- **Final gate.** Verify the input and stage hashes again, reconcile every row with its source, compare traced and frozen answers, review report links and run `git diff --check`. Record UTC time, revisions, tool versions, commands, results and omissions. The expensive work is one combined diagnostic pass over the affected cases and controls. Reuse existing full inventories. A mismatch warrants only a focused reproduction.
- **Security scope.** No dedicated scanner is declared. Verify unsafe names, escaped arguments, project escapes, ambiguity, and out-of-scope filters fail closed. No production build or workspace suite is needed for the offline report. Product changes would need a separate plan and the [branch checks](../../AGENTS.md#build-and-test).

## Parallel execution contract

Use `razorback:executing-plans` for the sequence. When separate workers help, use `razorback:subagent-driven-development` for D1 and D2. Both read D0's ledger and write separate private results. The lead checks their joins and owns the conclusions.

| Task | Batch | File ownership | Serialization required | Dependency reason |
|---|---|---|---|---|
| D0 | A | Create `scripts/selection_diagnosis.py` and `scripts/test_selection_diagnosis.py` | Yes | Establish shared identities and verify the archive |
| D1 | B | Create `scripts/test_selection_node_diagnosis.py` | No | Independent runner controls after D0 |
| D2 | B | Create `evals/test-selection/diagnosis/trace.patch` and `evals/test-selection/diagnosis/README.md` | No | Independent test-only tracing after D0 |
| D3 | C | Create `evals/test-selection/diagnosis/results.md` | Yes | Reconcile both explanations before choosing a direction |

### D0 · Reconstruct what happened

**Contract inputs and ownership** — Own the two D0 files above. Use [`selection_replay.py`](../../scripts/selection_replay.py), `evals/test-selection/input.sha256`, `target/selection/private` and `target/selection/study`. Read the seven stage locks, original inventories, impact lists, default and retained selector answers, execution records and existing judgments. Check which private evidence is covered by a lock.

**Interface** — Write private `cases.jsonl` with one record per snapshot and `candidates.jsonl` with one per candidate and stage. Join on opaque task, variant, origin, relative path, location and qualified identity. Keep source symbols and runner case IDs distinct. Store missing and ambiguous joins explicitly. Index-local IDs never establish identity across snapshots.

- [x] Check `inputs(..., freeze=False)`, stage contents, executable hashes and recorded tool versions against the [verification record](../../evals/test-selection/results.md#verification) and stage locks. Distinguish archive corruption from local tool drift. Never rewrite a lock. Missing evidence stays unverified.
- [x] Account for 24 faults, 24 clean bases and 48 valid edits. Cross-tabulate the release's first three and full list against S1, S2 and S3 by fault. Preserve the published `listed` classification beside an independent check against the actual owner, project, file or package, method and parameters. Flag false or ambiguous name matches without changing the original score.
- [x] Reconcile the five successes, eleven commandless faults and eight absences. Count each fault once. Retain every matching row, including multiple witnesses, duplicate titles and merged locations. Keep dropped rows, commands below the cutoff, broader suggestions and failed attempts distinct.
- [x] Verify with synthetic same-name decoys, duplicate cases, missing rows and a tampered lock. Apply `serial-worker-commit`.

### D1 · Test the Node runner hypothesis

**Contract inputs and ownership** — Own the D1 test file. Read D0's runner categories, [`CommandFinder::script`](../../crates/code-kb-core/src/test_commands.rs#L1651), [the CLI's configured Node example](../../crates/code-kb-cli/tests/test_selection_test.rs#L647) and [`precision_runner.py`](../../scripts/precision_runner.py). Write private `node.jsonl` keyed by control and variant.

**Approach** — Create a new tiny Node project with a direct call, a passing sibling and a failing edit. Compare identical source and diff with and without `scripts.test` set to `node --test`. Make the manifest part of each clean base. Use the unchanged S3 binary. Verify the registered full suite works in both versions.

- [x] Compare extracted facts, resolved test, link, command, rejection and actual cases. If only the package script changes the outcome, demonstrate whether the same exact selector works on the scriptless copy. Mark that attempt as diagnostic only. Preserve the result if the hypothesis fails.
- [x] Pair real CommonJS and ESM uses with comments, a local lookalike, duplicate or nested titles, a competing runner and a nested package with its own boundary. Check escaped names and a file with no trustworthy runner signal. Determine what Julie can actually distinguish. No inference from a filename, text substring or the evaluator's runner label.
- [x] Run `python3 -B -m unittest discover -s scripts -p 'test_selection_node_diagnosis.py'`. Record the exact command's result and compare with instrumented membership. Hand off with `parallel-lead-commit`.

### D2 · Trace where identity or evidence disappears

**Contract inputs and ownership** — Own the D2 files. Read D0's candidate records. Apply a test-only observation patch to a disposable source export of `7de5cd6`. Include a reproducible build and invocation in the README. Keep the tracked Rust sources and measured binaries unchanged. Write private `trace.jsonl` keyed to D0.

**Approach** — Follow the real code once, observing values before each filter. Buffer observations outside timed work. A traced answer must agree with the frozen candidate identities, ordering, commands, evidence and limits before it can explain that answer. Isolate and report any timing-sensitive difference.

| Decision | Source | Record |
|---|---|---|
| Location reaches a test | [`resolve_locations`](../../crates/code-kb-core/src/test_selection.rs#L497) and [`selection_tests_at`](../../crates/code-kb-core/src/reference_report/sections.rs#L3573) | Original or supplemental path, stale file, start line, helper, owner, ambiguity and cuts |
| Command can be built | [`selection_with_commands`](../../crates/code-kb-core/src/reference_report/sections.rs#L3681) and [`selection_command`](../../crates/code-kb-core/src/test_commands.rs#L1243) | Nearest project, runner, qualified filter, unsafe arguments, broad scope, collisions and any command before suppression |
| Edit justifies a test | [`EvidenceMap`](../../crates/code-kb-core/src/test_selection.rs#L166) and [supplemental subjects](../../crates/code-kb-core/src/test_selection/subjects.rs) | Changed span, extracted facts, owners, imports, receiver, caller chain, binding before and after filtering, missing facts and budget |
| Recommendation survives | [`select_diff_tests`](../../crates/code-kb-core/src/test_selection.rs#L588) and `selected` | Command before and after attribution, all blockers, deduplication, retained rank and default visibility |

- [x] Trace all 11 losses and five successes. For the eight absent faults, identify the last observed discovery step or state what is unknown. Include the mismatched pytest recommendation, the unsupported caller-chain claims and the unlinked control with a suggestion. Check relevant passing and clean counterparts.
- [x] Independently determine whether the test exercises the changed operation. A shared name, fixture, factory, or declaring type can be genuine while the test exercises another behavior. Distinguish missing Julie facts, consumer logic, ambiguity, time limits and correct restraint. Use a fresh positive and a confusable negative example for each proposed repair.
- [x] For each safe withheld command, compare actual membership with the full inventory. Where no command was built, use the inventory to construct an independent, allowlisted method-level control if possible. Record it as a diagnostic. Separate justified refusal, evaluator rejection, wider scope, unavailable environment and execution failure. Never run unsafe candidates.
- [x] Verify the probe against an existing positive and an intentionally withheld test under `cargo test --locked -p code-kb-core --lib` with a focused filter in the export. Document parity, trace limits and reproduction. Hand off with `parallel-lead-commit`.

### D3 · Decide what is worth fixing

**Contract inputs and ownership** — Own the D3 report. Reconcile D0–D2 with the previous execution and review records. Use [`intended_ids`](../../scripts/precision_runner.py#L90) for predicted membership, `run_inventory` for actual membership, and [`resolve` and `exact`](../../scripts/selection_replay.py#L179) for displayed identity, parameters, multiplicity, outcomes and exit status. Inspect the full inventory independently for mistaken identity or a runner outside the evaluator's supported syntax.

- [x] Cross-tabulate exact execution and justified links for the 11 faults. Include unknowns on both axes. Both conditions must hold for the **same test** to count as a recoverable fault. If different tests satisfy each condition, report that separately. Show counts by runner for faults and candidate rows. Explain any disagreement with the initial split.
- [x] For each proposed fix, give a reproducible example, a valid counterexample, the missing fact or decision, the responsible layer and an upper bound on additional distinct faults it could help. Show overlaps, possible false positives and expected query or process costs. A command that runs the right test still needs evidence that the recommendation is appropriate.
- [x] Recommend one narrowly scoped experiment or stop. Favor a runner change only if exact execution is demonstrated with independent runner evidence. Favor a binding change only if the evidence separates the intended operation from a plausible decoy. If neither holds, preserve the uncertainty. Leave reranking and broader selection out of this investigation.
- [x] Run the final gate, including both new Python test files. Record the recommendation and unresolved evidence with `serial-worker-commit`. Any later implementation needs fresh independent confirmation, passing controls and elapsed time including full-suite fallback.
