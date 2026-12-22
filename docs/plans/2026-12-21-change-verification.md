# Make code-kb catch missed changes

**Implementation plan · 21 December 2026 · Milestone 1 implemented · Combined candidate rejected**

An agent should be able to edit normally, then learn **what changed, which consumer it may have missed, and which test would check that concern**. A routine edit should cost no extra navigation calls. Keep all seven tools available for investigation.

Start with one small win. Removing `[Parameter]` from `RadzenRating.Stars` compiled and broke a real test. Today the agent has to suspect that property and ask for its context. Make the diff surface the evidence on its own.

> **Example of the proposed answer**
>
> `RadzenRating.Stars` lost `[Parameter]` at `Radzen.Blazor/RadzenRating.razor.cs:44`.
> `Rating_Renders_CustomStarCount` passes `Stars` at `Radzen.Blazor.Tests/RatingTests.cs:36`.
>
> From the test project, run `dotnet test --filter "FullyQualifiedName~RatingTests.Rating_Renders_CustomStarCount"`.

The evidence establishes a change worth checking. Only the test run establishes a failure. Once Julie provides the binding facts, include `RatingStars.razor:2` as a second, independent reason to check.

## Milestone 1 decision

The [explicit-check replay](../../evals/change-verification/results.md) rejected the combined candidate. The public examples improved, but the locked comparison missed half the marker losses and interrupted too many valid edits. Keep these changes on the development branch. Revisit consumer evidence and test selection before a fresh independent replay. H1 and the agent comparison remain deferred. The [follow-up](2026-12-21-warning-precision-and-test-selection.md) improved exact top-three selection from 8 to 12 on a fresh set of 24 faults. The [second trial](../../evals/change-verification/precision/results.md) rejected the combined change because it hid ten real failures and still interrupted 13 of 48 valid edits.

The [independent test-selection plan](2026-12-21-independent-test-selection.md) proposes an opt-in view of the existing impact tool on the released code line. It measures which commands actually catch failures and whether running them first saves time. The warning experiments remain closed.

## Roadmap

| Milestone | What the agent gains | Decision |
|---|---|---|
| 1 · [Check the diff](#1-check-the-diff) | Lost annotations, missing conventions, changed HTTP registrations and relevant tests in one existing call | Prove these on Julie 3.14.0 before changing defaults. |
| 2 · [Deliver findings](#2-deliver-findings) | Optional navigation and a short, automatic warning after a supported edit | Compare real agent outcomes against native tools and the released workflow. Keep useful explicit checks if automation loses. |
| 3 · [Follow framework bindings](#3-follow-framework-bindings) | Explain which Razor consumers and HTTP tests rely on a changed contract | Develop the missing syntax facts in Julie. Require source-backed matches, valid controls and a verified pin before enabling them. |
| 4 · [Expand selectively](#4-expand-selectively) | More kinds of missed changes where replay shows demand | Rank by additional failures caught per false alert. |

**Scope and authority.** The owner requested milestone 1 (V0–V2). Automatic delivery, agent comparisons, installation changes, extractor publication and later milestones remain proposals. The [frozen protocol](../../evals/change-verification/protocol.md) sets the decision rule for the explicit checks.

**Spec.** The [design contract](#design-contract) and [evaluation protocol](2026-12-21-verification-evaluation.md) travel together. The baseline is code-kb 3.1.0 at `e92c126` with Julie 3.14.0 at `54051873`. Recheck versions and worktrees before execution.

## Why this pivot

- [November's controlled study](../../evals/edit-2026-11-03-toolkit-efficiency/results/report.md) accepted 12/12 patches in each arm. The released workflow at the time added 114 MCP calls while removing 18 shell calls. Indexing accounted for about 28 of the 303 extra seconds. Its [profile disabled hooks](../../evals/edit-2026-11-03-toolkit-efficiency/profiles/current/code-kb/config.toml). It tells us little about automatic checks.
- In [October](../../evals/edit-2026-10-27/results/report.md), both rejected native patches missed a required C# `[Pure]` attribute on the same task. That makes the case a useful regression fixture. A general advantage remains unproven.
- [Version 3.1.0](../release-notes/v3.1.0.md) made a common reference query on Julie about eight times faster. The new performance budget is worth spending on a few high-value checks. Measure the entire edit, including hook latency and cold starts.

## Design contract

### Product boundaries

**Goldfish** records intent and durable decisions. **Razorback** sets the evidence and verification discipline. **code-kb** derives current evidence from the selected worktree. **Julie** extracts source-local syntax into SQLite. No new dependency between plugins. Keep editors, test execution and final judgment in the host. Do not send code, logs or findings to a memory service automatically.

### Architecture quality

| Boundary | Design and test surface |
|---|---|
| Owner and inputs | Rust in `code-kb-core` owns one comparison of the chosen Git base with current indexed source. Reuse `PendingCheck`, the temporary base index, pairing, moves, parse diagnostics, reference reports and test selection. |
| Caller-facing interface | Extend MCP `check_edit(project_root, base?, offset?, limit?)` and CLI `code-kb check` together. Preserve CLI JSON, text paging and exit semantics. Keep navigation tools and their current loading policy available. |
| Locality | Put comparison rules under `edit_check/`. Keep evidence shared with context, references and impact in their existing query modules. CLI, MCP and hooks only choose scope and render results. |
| Public Rust API | `EditCheck`, `ShapeChange` and `SessionState` are public structs. Prefer an additive verification report wrapping the current check, flattened for CLI JSON. Preserve existing struct literals and old entry points. Run the comparison once per request. |
| Failure behavior | Missing or stale evidence, ambiguous ownership and budget cuts stay explicit. An advisory failure cannot erase known shape changes or suppress a proven Stop decision. |
| Risk | Medium. A wrong owner, stale row or advice delivered as a block can waste work or cause a bad edit. Test the real CLI, MCP and hook boundaries as well as negative fixtures. |

An eighth tool would require another agent decision and another call. A general dump of framework facts would leave the hard join to the model. Use the existing check as the entry point and keep raw `facts` available for diagnosis.

### What a finding means

Keep `changes` for existing shape checks. Add a sibling `findings` array to CLI JSON. Each finding carries a stable rule kind, subject, before and after values where known, root-relative location and revision side, evidence with locations and reasons, suggested tests with their selection reasons, and coverage limits. Give each test its path and line and a command only when the runner supports it. Do not expose raw source blobs or unrelated literal values.

| Evidence | Presentation | Effect |
|---|---|---|
| Existing proven stale site | Existing shape report | Keep the current Stop exclusions and separate CLI `--fail-on-proven` rule. |
| Directly observed change, such as a removed route verb | State the before and after, then identify any supported consumer links | Advisory. Intentional removals are valid. |
| Inference, such as a missing sibling convention | Show the comparison group and exact count. Identify why the suggestion might apply. | Explicit check only until independently validated. |
| Unavailable evidence | State what could not be checked and how to verify more broadly | Never count this as clean, proven, or a test that passed. |

Order existing proven issues first, then changed contracts with affected consumers, other observed deltas, and finally convention hints. Combine duplicate explanations of one change. Show at most three advisory findings by default, with a count and drill-down for the rest. The explicit report keeps bounded paging, cuts and broader test guidance even with zero shape changes. A clean answer names the scope checked. Never promise the edit is safe.

### Global constraints

- Keep all seven MCP tools, required `project_root`, CLI parity, worktree isolation, explicit base then session base then HEAD, native editing, and current startup reconciliation. Do not introduce a second index or persistent watcher.
- Use the pinned `references` extraction level and indexed SQLite reads. Preserve the [bounded receiver evidence rules](../decisions/003-bounded-receiver-evidence.md). A same-name match, shared URL or nearest folder alone cannot establish ownership.
- Keep the 200-file, 30-symbol and 20-second step-start limits in [edit checks](../edit-check.md). Give existing shape checks priority. Use remaining capacity for additional subjects and disclose all cuts. Bound evidence per subject and keep the current 50-test retention and broader-scope warnings.
- Inventory every language in `julie-extract languages --json`. Apply a shared check everywhere the construct exists. Include real extraction and valid controls. Track missing facts and unsupported consumers as explicit gaps in [language support](../language-support.md). Only absent constructs are inapplicable.
- Preserve Windows paths, canonical identity, safe handle lifetimes, forward-slash output and synchronized `AGENTS.md` and `CLAUDE.md`. Do not change receipts or gates in historical studies.
- Introduce each behavior with failing tests first. Each slice must build and be independently reversible. Never bypass a pin, relax a release gate or add spending approval requirements.

## Verification strategy

The [project instructions](../../AGENTS.md), [CI](../../.github/workflows/ci.yml) and [release procedure](../RELEASING.md) govern execution. Restore the pin with `bash scripts/restore-julie-extract.sh` or `pwsh scripts/restore-julie-extract.ps1` in a fresh checkout.

- **Worker scope and ceiling.** Run the newly failing case, then the affected test target. For example, use `cargo test --locked -p code-kb-core --test edit_check_test`, `cargo test --locked -p code-kb-cli --test edit_hook_test` or the matching script unit test. Check both valid and broken inputs. Fix failures in scope and report any unresolved evidence.
- **Lead scope.** After each coherent batch check changed core and CLI targets, CLI/MCP parity, real extraction, affected language fixtures and routing mirrors. Measure live `serve` RSS before and after changes to retained state, on the same corpus and queries.
- **Branch gate.** Run `cargo build --release --locked`, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo package -p code-kb-core --locked`, `RUST_TEST_THREADS=2 cargo test --workspace --locked`, `python3 -B -m unittest discover -s scripts -p 'test_*.py'`, `node --test tests/plugin/*.test.cjs` and `cmp AGENTS.md CLAUDE.md`. Verify Windows behavior and the existing CI matrix. Record any platform still unverified.
- **Expensive tier.** Run the full suite once per branch gate. Run real repository replays and live host trials at the [specified milestones](2026-12-21-verification-evaluation.md), outside routine worker loops. Changes to reference proof also require the existing reach gate. Retain release corpus, dogfood and reach requirements before release.
- **Security scope.** No separate code-kb secrets or dependency command is declared in CI. Check hook input boundaries, malicious paths and output sanitization. Use Julie's own `cargo deny check` for its branch.
- **Evidence.** Record command, invariant, source SHA, binary and extractor hashes, platform, time, result and omissions per scope. Reuse results for the same tree and scope. Preserve unsuccessful runs. No general savings claim follows from a microbenchmark.

## Parallel execution contract

Paths are relative to code-kb unless prefixed by `J/` for the sibling julie-extractors repo. `Core/` means `crates/code-kb-core/`, `Cli/` means `crates/code-kb-cli/`, and `E/` means the new `evals/change-verification/`. Each task owns its **Files** list. The lead reconciles shared docs and tests between batches. Use `serial-worker-commit` for serial slices and `parallel-lead-commit` for parallel work. Use Razorback's executing-plans workflow for a single agent or subagent-driven-development for independently owned work.

| Task | Parallel batch | File ownership | Serialization required | Dependency reason |
|---|---|---|---|---|
| V0 | A | V0 files | Yes | Freeze baseline and controls before tuning. |
| V1 | B | V1 files | Yes | Establish the report, limits and first real finding. |
| V2 | C | V2 files | Yes | Reuse V1 and close the explicit-check gate. |
| H1 | D | H1 files | No | Needs V2. Independent of the host measurement harness. |
| H2 | D | H2 files | No | Needs V0. Keep profiles separate from product code. |
| H3 | E | H3 files | Yes | Freeze the integrated H1 and H2 candidate before exposure. |
| J1 | F | J1 files in Julie | Yes | Establish new facts and verify artifacts before consumption. |
| V3 | G | V3 files | Yes | Integrate J1 against the verified extractor. |

## 1. Check the diff

### V0 · Freeze the baseline and reproduce the missed changes

**Files and ownership.** Create `E/protocol.md`, `E/development.json`, `E/coverage.json`, `E/baseline.md`, `scripts/verification_replay.py` and `scripts/test_verification_replay.py`. Reuse [edit replay](../../evals/replay/README.md) and [bug replay](../../evals/bug-replay/README.md) without editing their frozen data.

**Inputs and output.** Use the [reproduction cases](2026-12-21-verification-evaluation.md#development-cases) and released binaries. Produce replayable source identities, patch recipes, expectations, observed output, test results, coverage inventory and hashes. Freeze the unseen sets outside development inputs.

**Acceptance**

- [x] Run each fault and its valid counterpart against a fresh base. Record shape detection, advisory evidence, suggested tests, actual failures and Stop separately.
- [x] Inventory the 42 language IDs and fact families. Mark fact availability separately from verified consumer behavior. Include additions, unchanged signatures and annotation-only diffs in selection.
- [x] The script tests reject a missing baseline, changed patch, reused confirmation input and missing result. Run `python3 -B -m unittest discover -s scripts -p 'test_verification_replay.py'` and commit V0.

### V1 · Catch a lost marker and name the test

**Files and ownership.** Create `Core/src/edit_check/findings.rs` and `Core/tests/edit_findings_test.rs`. Modify `Core/src/edit_check.rs`, `Core/src/queries.rs`, `Core/src/ops.rs`, `Core/src/lib.rs`, `Core/src/formatters.rs`, `Cli/src/main.rs`, `Cli/src/mcp/server.rs`, `Cli/tests/cli_test.rs`, `Cli/tests/mcp_test.rs`, `docs/edit-check.md`, `docs/language-support.md`, `AGENTS.md` and `CLAUDE.md`.

**Inputs and output.** Use V0, paired symbols and `symbol_annotations`. Produce the shared report and `marker_removed` evidence. Start with the removed Blazor parameter. Limit generic marker loss alerts to a documented contract role or corroborating convention. Show argument changes only where their semantics are understood.

**Approach.** Compare marker identity and carrier on the same uniquely paired owner. Reuse existing `CallingTest`, `FoundTests` and `CommandFinder` selection, including direct test priority. Check both sides for parse gaps and failed refreshes before inferring a removal. Keep the legacy Stop path inexpensive.

**Acceptance**

- [x] A real C# fixture highlights the lost parameter and the test that sets it. Restore the marker and the finding disappears. Formatting, movement, ambiguous overloads and a parser losing the attribute cannot produce a false removal.
- [x] A finding alone survives the empty-`changes` returns in both formatters and counts in MCP results. Test CLI JSON, paging, mixed shape changes, cuts, unavailable evidence, nested runners and commands with spaces.
- [x] Preserve proven-site counts, exit codes, hook decisions and public Rust callers. Run `edit_findings_test`, `edit_check_test`, `cli_test` and `mcp_test` through the appropriate worker gates and commit V1.

### V2 · Cover additions and lost HTTP registrations

**Files and ownership.** Create `Core/src/edit_check/registrations.rs` and `Core/tests/edit_registrations_test.rs`. Extend V1's core detector, findings, formatter, tests and documentation. Also own `Core/src/reference_report/sections.rs`, `Core/tests/context_conventions_test.rs`, `Core/tests/language_conformance_test.rs` and `E/coverage.json`.

**Inputs and output.** Produce `missing_convention` and `registration_removed` findings using V1's report. Use `find_sibling_conventions` and the registry's actual keys. Compare registrations by scope, method and effective path across the whole changed set. Distinguish declared paths, effective prefixes and documentation such as OpenAPI. Label uncertainty when unchanged files could supply another registration.

**Approach.** Account for `BaseIndex::build` returning no base and `Detector::detect` skipping empty before-rows. Separate genuine new members from moves and overload reordering. Keep today's two-thirds and two-sibling context rule. For a missing marker on an addition, start conservatively with unanimous evidence from at least three comparable pre-existing peers. Keep the hint out of automatic feedback.

**Acceptance**

- [x] Cover an added method lacking `[Pure]`, a conforming sibling, mixed public/private peers, different annotation carriers, an all-new file, no commits, moved code and an untracked partial class. A new file alone cannot establish a historical convention.
- [x] Losing POST while keeping GET reports exactly the lost registration, even with unchanged function parameters. Check moved handlers, duplicate registrations, prefix and verb changes, unrelated apps, dynamic templates and malformed files. A declaration loss alone cannot prove an endpoint is gone.
- [x] Verify the pinned registry inventory against real extraction. In 3.14.0, 38 patterns across 24 language IDs declare both `verb` and `route_template`. Treat these as candidates and also check other registration forms. Use HTTP client facts only with evidence of the same service. Report missing Flask test-client evidence honestly until V3. Preserve the caller labels.
- [x] Run the affected tests, `language_conformance_test` and the explicit-check replay gate. Commit the verified batch with the matrix and limitations.

## 2. Deliver findings

### H1 · Try quiet automatic feedback in an isolated candidate

**Files and ownership.** Modify `Cli/src/hooks.rs`, `Cli/src/main.rs`, `Cli/src/mcp/server.rs`, `Cli/src/routing-block.md`, `hooks/code-kb-routing-block.md`, `hooks/claude-codex-hooks.json`, `skills/code-kb/SKILL.md`, `Cli/tests/edit_hook_test.rs`, `Cli/tests/cli_test.rs`, `Cli/tests/mcp_test.rs`, `tests/plugin/plugin-manifests.test.cjs`, `Core/src/edit_check.rs`, `Core/src/edit_check/findings.rs` and `Core/src/ops.rs`. Create `Cli/src/hooks/advisory.rs` and `E/host-support.md`.

**Inputs and output.** Use the V2 report. Keep agents free to choose their navigation tools. Replace navigation mandates consistently in startup guidance, tool descriptions, initialize instructions and the skill. Keep one explicit full-diff check for final review when coverage is needed. No blanket step on read-only tasks. Isolate the guidance and automatic hook in separate commits so either can be tested independently.

**Approach.** First prove `PostToolUse` with `hookSpecificOutput.additionalContext` in isolated, trusted host profiles. Both [Codex](https://developers.openai.com/codex/hooks/) and [Claude Code](https://code.claude.com/docs/en/hooks) document this channel. Their Stop feedback can cause another model turn. Preserve Stop and SubagentStop for the existing proven issues. Test actual host versions and event names before wiring defaults.

**Acceptance**

- [ ] On supported successful editor calls, check only attributable changed files using the recorded session base, a ready matching index and bounded work. Verify Claude Edit/Write and Codex apply_patch separately. No full scan, broad test walk, shell parsing or work on reads. A hook never starts a new agent turn for advice.
- [ ] A ready index may predate the edit. Match each affected file against the indexed content hash in the read snapshot using `compute_content_hash_matches`. Check absence on deletion and revalidate before emission. With a delayed watcher, a failed refresh or a second edit during the check, skip within budget, disclose the gap where supported and leave the fresh event eligible for retry.
- [ ] At most one concise, factual message per distinct actionable finding while it persists. Name the contract, location and strongest evidence. Omit commands from injected text. Keep the full report in `check_edit`. Clean and convention-only changes stay quiet.
- [ ] Isolate advisory deduplication from `checked_diff` and `blocked_diff`. Test simultaneous hooks, repeated edits, removal and reintroduction, separate sessions, changed roots, dirty starts, malformed payloads, untrusted paths, timeouts, and extractor mismatch. Never follow a path outside the project or echo arbitrary source as instructions.
- [ ] Verify startup pre-warm with zero navigation calls. Missing, stale or slow indexes fail open. Where possible give one bounded notice that verification was skipped. Unsupported hosts, edits through shell and missing events use the explicit check. Document coverage per host. Never infer success from silence.
- [ ] Run hook, routing, MCP and manifest tests and both live host probes. Hand the isolated candidate to the lead. Keep default wiring out of the retained branch until H3.

### H2 · Make the evaluation observe what the agent actually saw

**Files and ownership.** Create `scripts/verification_campaign.py`, `scripts/test_verification_campaign.py`, `E/schedule.json` and `E/profiles/`. Adapt `scripts/completed_edit_campaign.py`, `scripts/edit_sandbox.py` and their corresponding `scripts/test_completed_edit_campaign.py` and `scripts/test_edit_sandbox.py` only where required.

**Inputs and output.** Implement the [matched experiment](2026-12-21-verification-evaluation.md#agent-comparison) with isolated profiles, actual hook execution and independently graded patches. Preserve the old two-arm manifest format. Separate runs can reuse each native result once by reference.

**Acceptance**

- [ ] Prove isolation and hook trust with unscored controls. Record invocation, delivery, response and actual repair separately. A hook process exiting successfully is insufficient evidence of delivery.
- [ ] Recompute every metric from saved redacted records. Tests reject mismatched controls, accidental plugin duplication, absent traces, leaked grading inputs and attempts to replace an exposed result.
- [ ] Run the affected script unit tests and hand the harness and frozen schedule to the lead.

### H3 · Decide the default and align the product

**Files and ownership.** Own `E/results/`, `E/decision.md`, H1 integration, `README.md`, `docs/site/index.html`, `docs/edit-check.md`, `AGENTS.md`, `CLAUDE.md`, `.claude-plugin/plugin.json`, `.claude-plugin/marketplace.json`, `.codex-plugin/plugin.json`, `plugin.json`, `tests/plugin/plugin-manifests.test.cjs`, `scripts/release-dogfood-prompt.md` and `scripts/test_release_evidence.py`.

**Inputs and output.** Select the H1 variant by the [host gate](2026-12-21-verification-evaluation.md#host-delivery-gate) before any scored trial. Freeze the H1+H2 artifacts, run the protocol and record the decision on local defaults. Publication remains separate.

**Acceptance**

- [ ] Retain only the workflow that passed the frozen comparison. If the tested workflow loses, preserve independently verified explicit checks and prior routing. A failed automatic delivery probe before the study still allows testing the optional navigation guidance with explicit verification. Preserve every measured result.
- [ ] Lead with verified missed-change examples in the README, site and plugin descriptions. Keep response-size measurements clearly labeled. Update release exercises to cover an actual missed change and a legitimate edit. Do not rewrite historical findings.
- [ ] Confirm the selected runtime, all seven tools, routing mirrors, host limitations and the branch gate on the final tree. Commit results and the selected product behavior.

## 3. Follow framework bindings

### J1 · Emit the missing source facts in julie-extractors

**Files and ownership.** In Julie, use `J/crates/julie-extractors/src/` as the source prefix. Own `base/framework_structural_facts/{mod.rs,razor.rs,http_clients/python.rs}`, `base/structural_fact_registry/{framework/frontend.rs,http_client.rs}`, `tests/razor/component_reference.rs`, `tests/http_client/mod.rs` and `tests/structural_facts.rs`. Also own `J/fixtures/extraction/{razor/structural_facts,python/flask_routes}/`, `J/fixtures/extraction/capabilities.json` and `J/docs/contracts/extraction-output-changes.md`.

**Inputs and output.** V0 records the missing syntax. Add registered, versioned facts available at `references` level. Preserve existing rows and distinguish syntax from resolved relationships. J1 can proceed independently of the H3 outcome. It requires a separate Julie worktree and its own checks.

- [ ] Capture the tag location, attribute name and span, binding parameter, modifiers and explicit event where present. Include quoted, unquoted, qualified and generic tags, components inside templates, splatted attributes, ordinary HTML and malformed input. Retain `blazor.component_reference.v1` semantics.
- [ ] For test requests capture receiver, method, argument span, static path or parameter name and available literal parametrization evidence. Preserve unknown values. A method named `post` alone cannot identify a Flask client. Keep generic syntax distinct from verified outbound `http.client_request.v1` facts.
- [ ] Check corresponding constructs across applicable languages, inventory equivalent existing facts and record gaps. Prove golden rows, registry metadata, incremental updates and deletions. Use `cargo xtask test language razor`, `cargo xtask test language python` and applicable language tiers, then `cargo xtask test golden`, `cargo xtask test capability`, `cargo xtask test contract`, `cargo xtask test default` and `node scripts/language-data-quality-report.mjs --strict --check-applicability`. Commit in Julie with its compatibility classification.

### V3 · Resolve consumers and tests with the new facts

**Files and ownership.** Create `Core/src/edit_check/consumers.rs` and `Core/tests/edit_consumers_test.rs`. Own V1–V2 detector and coverage files, `Core/src/queries/import_scope.rs`, `Core/src/reference_report.rs`, `Core/src/reference_report/sections.rs`, `Core/src/test_commands.rs`, `Core/tests/reference_report_test.rs`, `Core/tests/blast_radius_test.rs`, `Core/tests/context_one_call_test.rs`, `Core/src/sync.rs`, `scripts/julie-pins.json` and `docs/site/index.html`.

**Inputs and output.** Use the same bounded consumer evidence in the edit report, context, references and impact. Preserve established caller counts and labels. Follow [the pin sequence](../RELEASING.md) in an isolated integration worktree. Set the candidate version in both `scripts/julie-pins.json` and `PINNED_JULIE_VERSION` and test the local release binary in `.tools/`. Run code-kb dogfood before any Julie tag. Keep this candidate out of production until matching published artifacts and checksums exist.

- [ ] Resolve Razor tags using lexical scope, `_Imports.razor`, project evidence and exact partial owners. Follow [Blazor's binding convention](https://learn.microsoft.com/en-us/aspnet/core/blazor/components/data-binding#binding-with-component-parameters) including explicit event overrides. Require the old owner and member for removals. Handle renamed members, components with the same name, linked sources, mismatched types, ambiguous imports, splats and parser errors.
- [ ] Link a route to a test through method, path, app/client fixture and scope. Trace bounded literal parameter sets, reject unrelated services and keep unknown prefixes or dynamic paths uncertain. Rank direct evidence first and record the reason for each suggestion.
- [ ] Reproduce the six Tabs consumers and the three Flask failures in the [integration gate](2026-12-21-verification-evaluation.md#framework-integration). No carousel or accordion decoys. Include ambiguity controls and retain broader test guidance when evidence runs out.
- [ ] Run the affected targets, integration gate, coverage matrix and memory checks. Resolve open dogfood defects before requesting release approval. Keep unsupported cases explicit on the old pin. After an authorized Julie release, verify checksums, restore official binaries, synchronize pin documentation and rerun the pin-dependent gates including corpus and reach. Gate new automatic finding families independently.

## 4. Expand selectively

Use the next replay failures to choose the next contract family. Each proposal must include a real missed edit, an unaffected control, the Julie fact needed, ownership proof, a test that exposes the mistake and a measurable false-alert rate.

1. **Configuration and serialization.** Follow a renamed configuration key or wire name to a loader, consumer or fixture. Start where indexed key paths and scoped access prove the same owner. Never print secret values.
2. **Related implementations.** Check a changed interface against its implementations or an edited variant against its exhaustive handlers. Use body hashes only to find candidates. Similar code cannot establish a required edit.
3. **Optional handoff experiment.** Given a Goldfish decision's revision and file or symbol references, let the agent request a fresh comparison of those anchors. Reselect identities after rebuilds. Keep decisions in Goldfish and avoid changing Razorback's evidence rules.

Defer a new MCP tool, editing surface, global routing dependency, embedding runtime or separate test runner. Revisit only with a measured workflow that the existing interfaces cannot serve.
