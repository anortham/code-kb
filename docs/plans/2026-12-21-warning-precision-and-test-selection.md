# Fewer false alarms and better test suggestions

**Follow-up to milestone 1 · 21 December 2026 · Implemented · Combined candidate rejected**

The [second trial](../../evals/change-verification/precision/results.md) met the test-selection target with 12 of 24 faults. It missed all eight useful registration reviews and gave unnecessary instructions on 13 of 48 valid edits. Keep the candidate local. The [AgentCt comparison](../../evals/change-verification/precision/agentct.md) found no additional top-three hits.

**Goal.** After an edit, tell the agent which expectation may still be unmet and give it up to three specific tests worth running first. Keep an accurate record of a changed contract even when there is no reason to interrupt the agent.

**Spec.** Extend the [explicit check design](2026-12-21-change-verification.md#design-contract) under the [existing replay gate](2026-12-21-verification-evaluation.md#explicit-check-replay-gate). The [rejected candidate](../../evals/change-verification/results.md) is the starting point. Local implementation is authorized. This plan covers a fresh explicit check trial only. Automatic delivery, the agent campaign, a Julie upgrade and any installed AgentCt integration stay deferred.

**Architecture and technology.** Rust in `code-kb-core` uses the existing SQLite comparison to collect evidence, decide what merits review, and select tests. CLI and MCP render the same result. A separate Python replay measures what each recommendation actually runs. AgentCt is a .NET comparison in the replay only.

**Architecture quality.** Keep the evidence for each link until the report is assembled. A test that starts a server may exercise a different route. A test edited beside a registration may have been weakened. Losing either distinction can turn better test discovery into less trustworthy advice.

## What the first trial tells us

- [All 12 noisy controls](../../evals/change-verification/offline/results.md) changed an expectation alongside the contract. Four removed markers and eight removed registrations. The original check reported real changes, then asked the agent to investigate them again. The addition rule produced no noisy controls. Keep its unanimous-peer threshold.
- Across the 24 recorded faults, 20 reports contained neither a specific command nor a test without a command. Thirteen of those 20 offered a broader command. The four remaining reports each had one specific command. All four named the failing test, three through existing shape checks. Reordering those lists alone cannot improve this result.
- A fresh Julie 3.14.0 `references` scan of the original base sources found one `is_test` symbol per fixture. That cannot measure how well a selector chooses among plausible alternatives. The duplicate and the eight HTTP status corrections [limit the original evidence](../../evals/change-verification/offline/results.md#evidence-limits).
- In disposable copies of the base fixtures, `refs` on the C# app builder and Go handler factory surfaced both route tests. The Python and Java convention owners surfaced their reflection tests. One Java case lacked a command. A C# convention owner yielded name-only evidence, and a C# serialization owner yielded no test. These are leads for development, with no new score on the spent inputs.
- The tested request examples expose calls and identifiers, with no usable request records in the test methods. The current pairing key also includes symbol kind, so a Python property becoming a method can fall out of the marker comparison. A separate two-file Python probe showed that losing `@property` changes the declaration from `property` to `method`. Updating a test from `account.balance` to `account.balance()` changes its identifier from a `member_access` read to a `call` on the same receiver with zero arguments. That is the first concrete migration to support. Receiver spelling still needs an owner check.

## What to borrow from AgentCt

Evidence below is from the local `agent-ct` checkout at `9f70c39`. Paths in this table are relative to that repository.

| Evidence | Design consequence |
|---|---|
| `docs/verification/2026-12-14-milestone-2.md` and `tests/AgentCt.Tests/FilteredRunTests.cs` show ambiguous display names and a filter hitting both 2 and 20. | Compare actual case membership, multiplicity and outcome against an independent full run. A plausible command string can still run the wrong tests. |
| `docs/benchmarks/2026-12-14-milestone-4.md` reports 19 of 21 failures in the first affected run. Including transitive project consumers recovered both missing failures, with 114 of 118 cases selected. | Keep project coverage separate from precise recommendations. Include a consumer behind an untested intermediate project. Measure how much the fallback actually runs. |
| `src/AgentCt.Core/Selection/ImpactPlanner.cs` and `src/AgentCt.Core/Coverage/CoverageQueries.cs` distinguish incomplete mappings, changed tests, component coverage, historical evidence and complete inventories. | Rediscover changed tests in the evaluator. Broaden scope when necessary. A previous hit can suggest a test. An absent hit cannot rule one out, especially for new members, annotations, reflection or Razor markup. |
| `benchmarks/AgentCt.Replay/Oracle.cs` and `Comparator.cs` compare selected and complete results separately. | Check the same source bytes with an independent, uninstrumented runner. Keep missing, extra, changed and rejected observations visible, including initial failures that pass on retry. |

## Report contract

Use three dispositions on each finding. Keep the existing kinds and locations. Make the distinction visible in both JSON and text.

| Disposition | Required evidence | Default response |
|---|---|---|
| `review` | A specific outstanding use or expectation, or an established contract risk such as a qualifying convention with its exact peer count. | Name the concern, source and best matching tests. A suspected break remains advisory. |
| `observed` | A source change with insufficient evidence of an outstanding obligation. | Give the exact delta and any limits in one line. Avoid a repair request or a generic test demand triggered solely by this row. |
| `updated_together` | A uniquely paired, relevant consumer or assertion changed from the old expectation to the new one, with no contradictory evidence or material gaps in the comparison. | Show both locations and what changed. Say only that the edits occurred together. Never certify intent, correctness or test success. |

For example, a serializer test that still expects the former field name merits review. If that exact assertion now checks the replacement and another test still expects the old name, lead with the remaining test. If only the declaration is known, report the lost attribute and uncertainty. When the relevant assertion cannot be established, a nearby test edit earns no discount.

A factory link can suggest a test without proving an HTTP request. Preserve candidate reasons and limitations in expanded evidence. Keep the default action list for `review` and existing shape concerns. Preserve separate coverage notices and justified broader guidance for incomplete checks. Count the **whole visible answer** as noisy if a footer, duplicated test list or other section reintroduces an unnecessary instruction.

## Global constraints

- Keep seven tools, absolute `project_root`, CLI parity, worktree isolation, explicit base then session base then HEAD, and the current startup reconciliation. No new process, cache, persistent graph or production dependency. Code-kb never executes tests.
- Preserve existing calls, public released Rust structs, shape evidence, CLI exit codes, Stop and SubagentStop. Findings cannot introduce a block or hide a proven site. Preserve names, reasons, commandless tests, counts, cuts and paging. Add `disposition` to the unreleased finding representation with backward deserialization for old reports.
- Use Julie 3.14.0 at `references`. Keep the 200-file, 30-subject, 20-second step-start and 50-command limits. Shapes take priority. Keep three default findings, three test examples and eight evidence items per finding. Bound extra work by distinct targets and indexed queries within the same request. Disclose cuts and stale or ambiguous inputs. Keep [receiver evidence bounded](../decisions/003-bounded-receiver-evidence.md).
- Respect lexical owners, imports, language compatibility, package and runner boundaries, canonical paths, Windows file lifetimes, forward-slash output and output sanitization. No repository-wide text search, raw assertion values in reports or executable commands derived from arbitrary source text. Do not treat a matching URL, name or folder as a binding.
- Test shared behavior wherever the construct applies across the 42 pinned languages. Use real extraction, valid controls and explicit coverage gaps. Preserve the existing studies, inputs and scores. Keep `AGENTS.md` and `CLAUDE.md` identical.

## Verification strategy

Follow [project instructions](../../AGENTS.md), [CI](../../.github/workflows/ci.yml) and the [existing verification strategy](2026-12-21-change-verification.md#verification-strategy). Start each change with a failing case. A worker runs its named test target first with a case filter, then the affected target. The lead checks integration after each coherent batch. Diagnose failures, keep original observations and rerun affected cases after repairs.

- For a named Rust target use `cargo test --locked -p code-kb-core --test TARGET` or `cargo test --locked -p code-kb-cli --test TARGET`. For a Python file use `python3 -B -m unittest discover -s scripts -p 'FILENAME'`. Lead checks include `cli_test`, `mcp_test`, `edit_hook_test`, `report_recovery_test`, `language_conformance_test` and `test_command_languages_test`. Run `scripts/reach_gate.py run` if shared reference proof or labels change.
- At the branch gate run `cargo build --release --locked`, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo package -p code-kb-core --locked`, `RUST_TEST_THREADS=2 cargo test --workspace --locked`, `python3 -B -m unittest discover -s scripts -p 'test_*.py'`, `node --test tests/plugin/*.test.cjs` and `cmp AGENTS.md CLAUDE.md`. Verify affected suites on Windows NTFS and name unverified platforms.
- Expensive tier runs once for the integrated candidate. Include the full workspace, public replays, [consumer probes](../../evals/change-verification/coverage/README.md), paired performance runs and the fresh comparison. Record revision, binary and Julie hashes, platform, UTC time, command, outcome and omissions. Preserve the two incomplete Vue results and NodaTime diagnostics as known gaps until a real fix is demonstrated.
- Security scope has no separate CI secrets or dependency command. Exercise malicious paths, command quoting and hook isolation. The evaluator runs only trusted fixtures through allowlisted runner arguments, never a shell evaluation of a suggested command.

## Parallel execution contract

Paths below use `C` for `crates/code-kb-core`, `L` for `crates/code-kb-cli`, `E` for `evals/change-verification/precision` and `S` for `scripts`. New files are identified in each task. The table defines exclusive ownership within each batch. The lead integrates shared surfaces in order. Use `razorback:subagent-driven-development` for independent work or `razorback:executing-plans` for serial work.

| Task | Batch | File ownership | Serialization required | Dependency reason |
|---|---|---|---|---|
| P0 | A | `S/verification_precision.py`, `S/test_verification_precision.py`, `E/protocol.md`, `E/development.json`, `E/input.sha256` | Yes | Freeze grading and fresh tasks before changing product behavior. |
| P1 | B | `C/src/edit_check.rs`, `C/src/edit_check/findings.rs`, `C/src/formatters.rs`, `C/tests/edit_findings_test.rs`, `L/tests/cli_test.rs`, `L/tests/mcp_test.rs`, `docs/edit-check.md` | No | Uses P0 only. |
| P2 | B | `S/verification_agentct.py`, `S/test_verification_agentct.py`, `E/agentct.md` | No | Isolated development experiment using P0 records. |
| P3 | C | `C/src/edit_check/findings.rs`, `C/src/edit_check/findings/selection.rs`, `C/src/edit_check/registrations.rs`, `C/src/edit_check.rs`, `C/tests/edit_selection_test.rs`, `C/tests/edit_registrations_test.rs` | Yes | Needs P1 to keep suggested tests and displayed actions consistent. P2 has no product dependency. |
| P4 | D | `C/src/edit_check/git.rs`, `C/src/edit_check/findings.rs`, `C/src/edit_check/findings/expectations.rs`, `C/tests/edit_expectations_test.rs`, `L/tests/cli_test.rs`, `L/tests/mcp_test.rs`, `docs/edit-check.md` | Yes | Needs P3 links before comparing consumers. |
| P5 | E | `E/results.md`, `docs/language-support.md`, `docs/plans/2026-12-21-change-verification.md`, `AGENTS.md`, `CLAUDE.md` | Yes | Evaluate one frozen candidate after integration. |

## Tasks

### P0 · Make a wrong recommendation measurable

**Files and ownership.** Create the five P0 files in the table. **Serialization required** is yes, before any product edits. **Contract inputs** are the [old protocol](../../evals/change-verification/protocol.md), the [scoring limitations](../../evals/change-verification/offline/results.md) and the decision rule below.

**Interface.** A record identifies the base tree, exact patched tree, test inventory, runner configuration, eligible scope, expected subject, and before/after outcomes. Preserve the ordered suggestions, actual cases each command ran and all visible output. Reserve a field for the bounded development trace from P3. Separate absence at retrieval, loss during ranking, unavailable commands and incorrect command scope. Keep the answer key and confirmation sources isolated from development.

**Approach.** Reuse `audit_inputs` from `scripts/verification_replay.py` and add human review for renamed templates. Use a clean unfiltered run of the eligible scope for ground truth on each snapshot. Keep the eligible inventory and all exclusions explicit. A failing clean base or changed eligibility invalidates a pair unless the frozen task explicitly changes discovery. Measure the released `e92c126` and milestone `75801ce` on the same inputs. Keep historical replays unchanged. Freeze the following development contrasts separately from confirmation inputs.

| Edit | Failing example | Valid or misleading comparison |
|---|---|---|
| Remove a Python descriptor | A read still expects a value. | The same bound read becomes a call. A separate variant changes the wrong receiver. |
| Remove a serialization marker | A test still expects the published field. | Update the exact assertion, weaken it, or change a different field on the same owner. |
| Add a member | A reflection test enforces a marker on public members. | Include a conforming member and a test inspecting a different family on the same type. |
| Remove POST while retaining GET | A test reaches the old operation. | Include a GET-only test, a second app, a valid client migration and a wrong-status assertion. |
| Edit a shared dependency | A failing case reaches it through an intermediate project. | Include a same-named case outside that project and a parameterized filter collision. |

- [x] Register 24 new independent faults, eight per family, in at least four language families. Provide two passing controls per fault, including intentional migrations, harmless edits and unrelated test changes. Each fault has at least four plausible test methods in scope, including same-owner or same-app decoys, and a witnessed failing case. Reserve realistic multi-project and parameterized examples. Freeze before development. Reject overlaps with earlier sets, changed bytes between static and runtime capture, missing observations and duplicate tasks.
- [x] Include broken changes with a weakened, deleted or unrelated test, a partial migration with a second consumer still failing, and an intended removal whose test now expects the wrong HTTP status. Supply an independent failing witness when an edited test masks the failure. Keep protected witnesses out of the indexed project. Count unreachable witnesses as misses.
- [x] Compare runner, project, target, method, parameter identity and multiplicity. Separate a correctly named test, an executable targeted command and a broad fallback. Reject zero matches, ambiguous IDs, wrong projects, duplicate names and filters matching an unrelated method. Preserve rejected runs. Prove the grader detects a test-only correction after evidence capture.
- [x] Pass `test_verification_precision.py`, validate all bases and witnesses, and commit P0 using `serial-worker-commit`. A separate evaluator keeps confirmation identities and results private until P5.

### P1 · Separate a source delta from a request for action

**Files and ownership.** Modify the P1 files in the table. **Serialization required** is no. **Contract inputs** are the P0 development controls and report contract.

**Interface.** Classify each `Finding` before adding its tests or fallback reasons to `FoundTests`. Keep `VerificationReport` as the shared CLI and MCP answer. Sort review items first and preserve access to every factual row through paging. Reserve `updated_together` for P4.

**Approach.** Trace `Advisories::collect`, `FoundTests::fill`, `push_empty_shape_guidance` and `push_tests_incomplete`. Route findings currently add a blanket dispatch warning. Separate limitations from instructions to rerun a suite, including when the report contains only findings. Keep the existing shape path independent.

- [x] A lone registration removal with no consumer link reports the method, path, scope and uncertainty once. An unsupported marker delta stays factual. A known direct use and a qualifying missing convention remain actionable. Never imply a clean edit when evidence is missing.
- [x] Mixed reports retain proven sites, test ordering for unrelated shape changes, broader guidance where justified, and the same Stop decisions and exit codes. A factual row cannot consume a top-three action slot. Test zero limit, paging, empty shapes, JSON and CLI/MCP text equality.
- [x] Pass `edit_findings_test` and the affected CLI and MCP cases. Hand off using `parallel-lead-commit`.

### P2 · Measure what previous coverage adds on .NET

**Files and ownership.** Create the three P2 files in the table. **Serialization required** is no. **Contract inputs** are the P0 development records and the local AgentCt commands at `9f70c39`. Keep AgentCt read-only.

**Interface.** Produce a separate evidence file outside the project index. Join a test to an unambiguous project, target and case in the independently discovered inventory. Compare static selection alone, prior coverage alone, and a replay-only ranking that uses compatible hits to break ties within a static evidence tier. Use the same three places in all arms. For coverage alone rank cases hitting a uniquely mapped changed method before broader component hits, then break ties by project and case ID. Also report the size and failure recall of AgentCt’s full affected set separately.

**Approach.** Use trusted disposable worktrees and private `AGENTCT_HOME`. From a built AgentCt checkout use `verify ROOT --policy strict --cases` to establish the clean snapshot and `covering PATH --line N --root ROOT` for mapped base methods. After editing use `wait ROOT --after TOKEN --timeout 120`, `coverage ROOT --changed` and `verify ROOT --snapshot TOKEN --policy strict --cases` for diagnostics. Always `stop ROOT`. The ranker sees only pre-edit hits. Never feed changed-run outcomes or failure names back into selection.

- [x] Include a direct method edit, Blazor markup, a removed parameter, reflection over a new member, a deleted registration and a transitive project consumer. Measure missing mappings and partial, stale and superseded results. A whole-component hit is component evidence. It cannot identify a parameter by itself.
- [x] Bind baseline evidence to worktree, base content, AgentCt snapshot, target, runner, settings, inventory and tool versions. Reject mismatches, partial recordings and ambiguous case mappings for ranking. Display uncovered or absent mappings as unknown where appropriate. A changed test needs fresh discovery. The independent uninstrumented run decides the actual failures.
- [x] Report additional and displaced correct selections, selected cases versus eligible cases, cold collection, warm lookup, build and execution costs. Compare against milestone 1 initially. In P5 repeat against the final static selector on development cases only. Recommend an integration study only if extra hits survive realistic decoys and the cost is justified. Keep missing coverage in the denominator.
- [x] Pass `test_verification_agentct.py` and one end-to-end fixture including an ambiguous filter. Hand off using `parallel-lead-commit`.

### P3 · Find tests through the owner and registration site

**Files and ownership.** Modify the P3 production and registration test files, creating `selection.rs` and `edit_selection_test.rs` at the paths in the table. **Serialization required** is yes, after P1. **Contract inputs** are `CallingTest`, `reference_report_for_edit`, scoped commands and P0 examples.

**Interface.** For each subject, retain the reason, owner identity, evidence strength, test location and optional command. Resolve a bounded set of candidates before taking three examples. Expose the pre-ranking set to a test-only trace for the P0 development fixtures. Keep it out of product logs and public output. Use the same order in finding text, JSON and the report-wide command list, preserving existing priority for proven shape problems and fair turns across changes.

**Approach.** Keep direct uses and caller walks. Add one bounded lookup for a uniquely resolved declaring type or the surviving callable that registered a route. Preserve that identity while constructing the finding. Reuse indexed references and `CommandFinder::scoped_test`. Reuse a lookup within the request and impose a shared cap of one additional owner or factory lookup per retained subject, never more than the remaining subject allowance for the request. Avoid expanding every sibling or every test in a project.

- [x] Start with a test that enumerates members of an exact type and checks a convention. Cover a serializer constructing the owner and two apps serving the same template. A test calling the builder may be suggested with that reason. Only evidence of service, verb and path justifies an endpoint claim. Leave missing Flask request and Razor binding facts in [J1 and V3](2026-12-21-change-verification.md#3-follow-framework-bindings).
- [x] Prefer specific, supported uses to owner-only candidates. Preserve name-only labels and never use them to infer a migration. Include helper calls, duplicate names, same-owner decoys, multiple registrations in one factory, overloads, missing runners and nested packages. Keep direct hits ahead of a large owner fan-out. Deduplicate before truncation by test identity and then by runnable command.
- [x] Report tests without safe commands separately. Keep the shape list and broad fallback accurate when a query times out, a mapping is ambiguous or a project dependency is unknown. No shared reference label changes. Pass `edit_selection_test`, `edit_registrations_test` and existing direct-test priority cases. Commit using `serial-worker-commit`.

### P4 · Match the changed expectation and preserve counterexamples

**Files and ownership.** Modify the P4 files and create `expectations.rs` and `edit_expectations_test.rs` at the table paths. **Serialization required** is yes, after P3. **Contract inputs** are P3 links, paired declarations, the selected base, current indexed facts and exact changed spans.

**Interface.** Return the disposition, before and after evidence locations, and any remaining conflicting or unknown uses. Compare active consumers against the current index. `BaseIndex::build` contains only changed files, written under current paths. It cannot establish the absence of an unchanged consumer.

**Approach.** Start with the Python descriptor example above. Require the same uniquely resolved owner, paired member and paired test. Check that a read turned into a call on that member inside the retained assertion. A matching receiver string is insufficient. Map both sides of the edit through `ChangedFile.base_path`, including renames. Require a matching operation and a supported assertion or consumer transition inside that exact test. A changed line, test name, deleted assertion or changed file alone is insufficient. Use bounded indexed evidence and revision-checked spans. If the pin lacks the required syntax, record the gap for Julie and keep the existing concern or factual delta.

- [x] Only emit `updated_together` for a supported paired transition. Show where it changed. Never treat this as proof the migration is intentional. An unchanged contradictory consumer, weakened assertion, stale file, ambiguous target, untracked replacement, missing base or relevant cut prevents the discount. A test changed from 201 to an incorrect 404 while GET remains cannot establish a correct migration.
- [x] Improve marker recall alongside precision. Exercise a Python descriptor becoming a method with the same unique lexical owner, and the reverse and ambiguous cases. Keep that pairing local to marker comparison. For custom markers require independent contract evidence, such as a resolved test inspecting the marker on that exact owner. An isolated annotation name alone earns no new rule. Where the test only creates an owner or calls a builder, distinguish that candidate from a use of the exact contract. Keep any stronger unresolved concern visible. Preserve the unanimous addition rule.
- [x] Cover complete and partial migrations, unrelated edits in the same test, an independent second test, wrong app, dynamic route, deleted test, moved file and missing extractor facts. Verify text, JSON, paging and Stop. Pass `edit_expectations_test`, `edit_findings_test`, `edit_conventions_test` and focused CLI/MCP tests. Commit using `serial-worker-commit`.

### P5 · Decide on a fresh comparison

**Files and ownership.** Create `E/results.md` and update the P5 documents in the table. **Serialization required** is yes, after the static candidate is frozen. **Contract inputs** are the P0 freeze and decision rule below. Run the P2 comparison again on the development inputs with the frozen static selector and record it separately in the P5 results.

**Interface and approach.** Publish aggregate counts, per-family misses, source identities, commands, evidence limits and a keep or reject decision. Keep raw fixture sources, execution traces and hidden answers private. Two readers adjudicate disputed alerts against the request, source and tests before seeing totals.

- [x] Run the public Radzen, Flask and NodaTime cases. Retain the `Stars` test, exclude the unrelated Accordion test, identify only the lost POST and preserve the two proven stale callers and their repair. Check original language and performance limits. Do not substitute another extractor for missing facts.
- [x] Score the new static candidate once. Count eligible tests found anywhere in the retained report, named in the first three and actually reached by the first three specific commands separately. Show findings-only and whole-report results, selection breadth, unsupported commands, missed witnesses, valid-edit noise, per-diff and per-finding precision, false blocks and any lost legacy hits.
- [x] Complete the branch gate and record the decision using `serial-worker-commit`. A failure ends this comparison. Preserve the result and require a new independent set for a revision.

## Decision rule frozen at P0

Retain every original requirement. All mandatory development checks pass, each family has at least **6/8 useful findings**, at most **2/48** valid edits receive unnecessary instructions, all proven catches survive and no new false blocks appear. A factual delta alone earns zero fault credit. Keep all unsupported examples in the denominator. For ranking use the whole report’s ordered, deduplicated `tests` commands before any broader command. Count one hit per fault and record per-finding suggestions separately. Measure [latency and retained memory](../../evals/change-verification/protocol.md#timing-and-memory) under the existing limits.

The test-selection requirement applies to both the absolute score and the improvement. On the same fresh 24 faults the first three distinct specific commands must exercise a failing witness on **at least 8/24** and **at least four more faults than the stronger baseline**. This requires a meaningful gain over the original four hits and guards against an easier new set. A method command may run its own parameter cases if its declared scope matches the observed inventory. A project run, mismatched filter or command that cannot run earns zero. Compare against both baselines using the same rule. Record displaced direct hits individually and require the existing proven-shape regression controls to pass. Report how many findings became factual and how many real failures that would have hidden. Include the fallback line when judging valid controls.

A pass qualifies the explicit check for a separate rollout decision. It grants no approval to merge, change defaults, run a model campaign or add a runtime dependency.
