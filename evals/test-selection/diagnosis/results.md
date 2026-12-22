# Why useful test names lose their commands

**Keep the current recommendations unchanged.** For eight of the eleven faults with a failing name but no command, code-kb built a correct command and then withheld it. The selector lacked evidence that the test exercised the changed operation. The other three had direct links to the edit but no recognized Node runner. A fourth Node fault had both problems.

The [closed trial](../results.md) remains at five hits on 24 faults. The [investigation](../../../docs/plans/2026-12-22-test-command-diagnosis.md) uncovered a second problem in the offline harness. A displayed Node command could exit successfully after running zero tests. The [next experiment](#one-experiment-worth-running) would test runner recognition and argument handling together on fresh projects.

## Can the same test run and justify the recommendation?

Every row in this table joins a test at its actual source location to the method and parameter cases that failed in the independently collected suite. The link column is the evidence available **before** seeing the failures. Each counted method reproduced its own failure in a fresh copy. Each fault appears once.

| Runner | Link to edit | Faults | Failing method rows | Existing command ran exactly | Independent filter ran exactly |
|---|---|---:|---:|---:|---:|
| pytest | Name only | 2 | 6 | 6 | 0 |
| pytest | Location only | 2 | 27 | 27 | 0 |
| Go | Name only | 2 | 2 | 2 | 0 |
| Go | Location only | 1 | 1 | 1 | 0 |
| Node | Direct | 3 | 9 | 0 | 9 |
| Node | Location only | 1 | 3 | 0 | 3 |
| .NET | No commandless fault | 0 | 0 | 0 | 0 |
| **Total** | | **11** | **48** | **36** | **12** |

For all 11 faults, source inspection and an exact failing run confirmed the **same method**. No execution outcome was unknown. Only three faults had a direct link before running the tests. Even a direct call to a factory can leave the affected field untested.

## Where the evidence stopped

The [impact walk](../../../crates/code-kb-core/src/ops.rs#L1539) can find a test location through a pending call. The [evidence map](../../../crates/code-kb-core/src/test_selection.rs#L166) separately checks whether a reference report ties that test to a changed declaration. [Selection](../../../crates/code-kb-core/src/test_selection.rs#L383) clears a command when the best link is only a name or no link exists. The final reason can hide another blocker.

| Faults | Failing rows | Trace and independent evidence |
|---|---:|---|
| 1 pytest | 23 | Tests use an alias of a package with wildcard re-exports. The two changed functions each have a runtime definition and matching stub declarations. Import resolution reported two or three definitions across 16 sites. Neither direct report identified a test. Seven affected tests call the changed functions and sixteen reach them through other helpers. |
| 1 pytest | 3 | One test calls a configuration method directly. Two reach it by loading files. The loader-to-method call is proven. The application field holding the configuration object is unresolved at the test calls. |
| 1 pytest | 3 | Two direct method calls and one summary method use a constructed instance. Julie retains the constructor expression. The outer calls have only name evidence. |
| 2 Go | 2 | Julie records the struct literal on the left of each call. No resolved method edge identifies the receiver. The failure is in the correct package despite same-named tests elsewhere. |
| 1 Go | 1 | The wrapper's pending call carries its import path. The reference check still classifies it by name alone. The caller expansion skips that weak edge. A test of the wrapper is left without a link. |
| 1 pytest and 1 Node | 7 | A renamed class attribute and a dispatch table are both indexed as variables. Neither yielded a changed target report. The [supplemental lookup](../../../crates/code-kb-core/src/test_selection/subjects.rs#L260) does not select variables. Four tests read a property that needs the removed attribute. Three tests use the changed dispatch key. The latter also lack a runner. |
| 3 Node | 9 | Direct tests exercise two numerical changes and an object factory. Two tasks check rounding or boundary behavior. The factory tests read the affected property or pass its result to code that does. The runner lookup fails before the link check. |

The trace joined 292 fresh locations to 292 retained test identities over all 96 snapshots. No final candidate lost an existing link to change-scope filtering. No stale location, ambiguous start, command collision, unsafe argument or elapsed-time cutoff explains the 11 misses. One import case used all five extra lookups. The trace provides no evidence that a sixth would prove a link. The original depth, row and time limits remained in force.

### All commandless rows, including controls

| Runner | Locations | Built and withheld | Independent controls | Exact method attempts | Outside registered scope |
|---|---:|---:|---:|---:|---:|
| pytest | 132 | 132 | 0 | 98 | 34 |
| Go | 9 | 9 | 0 | 9 | 0 |
| Node | 82 | 0 | 82 | 82 | 0 |
| .NET | 1 | 1 | 0 | 1 | 0 |
| **Total** | **224** | **142** | **82** | **190** | **34** |

The 190 exact attempts selected 196 cases, including parameters. There were 48 failures and 148 passes. All 108 eligible withheld commands worked. All 82 Node attempts were independent controls. The other 34 rows fell outside a registered pytest module, split evenly between one fault and its passing edit. They were left unexecuted. No eligible method had an unsupported filter, broader membership, unavailable runner, skipped case or execution error. This result is limited to these four inventories.

A passing method can exercise a change without detecting it. On meaningful passing edits the exact commandless probes included five registered relevant pytest methods and four Node methods. On restraint edits they included one Go and two Node methods. Conversely, adding an unused property to an object factory gave ten Node tests a proven direct call even though none checked the new option. Direct use of a factory establishes less than use of a particular result field.

## How the lists overlap

Each row below is a disjoint group of faults. “Early” means a failing name among the first three impact locations or the first three specific commands, depending on the column. “Late” means lower in that same list. “Location” means a failing name appeared only on the separate commandless list, at any rank. “Absent” concerns the failing method, even when other tests appeared.

| Faults | Released impact | S1 commands | S2 ranking | S3 discovery |
|---:|---|---|---|---|
| 3 | Early | Early | Early | Early |
| 11 | Early | Location | Location | Location |
| 1 | Late | Late | Early | Early |
| 1 | Absent | Absent | Absent | Early |
| 8 | Absent | Absent | Absent | Absent |

All 11 commandless misses were already visible near the top of ordinary impact. Ranking moved one Go hit into view. Additional discovery found one .NET hit. Neither change converted any of the 11.

The [original name check](../../../scripts/selection_replay.py#L466) could match an unqualified pytest method to another class in the same file. Source ownership at the indexed line ruled out two such rows in each of S1–S3. Both belong to passing methods. The 50 nominal S3 matches on the commandless list became 48 confirmed matches across the same 11 faults. In total, those faults had 52 registered failing cases. Four failures had no matching row, one in a multi-function edit and three direct reads of a removed attribute.

## Where discovery stopped on the eight other faults

| Faults | What the index or source established |
|---:|---|
| 1 pytest | Calls to an iterator method had six candidate definitions. Other calls were resolved to a different class. Neither the method nor the one proven caller yielded a test. |
| 1 pytest | A private buffered helper reached the public function. Its report had 11 unresolved and 14 excluded sites and no tests. Impact alone surfaced a passing test of a different mode. |
| 1 pytest | Framework dispatch reached the depth limit and unresolved runtime calls. No specific test was found. |
| 2 pytest | A formatting helper feeds an instance method, then an untyped wrapper, then the test. The wrapper call was unresolved. The full path also exceeds depth two. |
| 1 Go | Two callers survived, with 187 further test locations reported beyond depth two and a 200-row cut. None of the twelve failing cases appeared. The trace cannot establish what extra work would find. |
| 1 .NET | Two deleted properties had no verified surviving declaration. A test checked the removed property via reflection. There was no filter to evaluate. |
| 1 .NET | One direct test survived. The failing assertion reaches two policy calls through a page and a composer, one hop beyond the budget. |

## What the controls rule out

The five successful faults had direct evidence and an exact command for the same method. One pytest hit scoped a method to its class, two Go hits scoped names to their packages, and both .NET hits matched the intended project and qualified method. The additional .NET hit came from a constant with four qualified references. Both .NET misses occurred during discovery.

- **Wrong scope.** Of 48 S3 default attempts across all snapshots, 47 were exact. One pytest command on a cosmetic edit actually ran a method outside the registered module. The same out-of-scope command on a fault sat below the cutoff. Earlier S1 and S2 each had the same cosmetic mismatch in 41 attempts. The two historical checks each had six rejected .NET attempts in twelve. They used a different command path.
- **Wrong behavior.** On three versions of a Go change, the static caller chain reached a conditional helper. A suggested test configured a different argument handler and bypassed that branch. Its exact runner identity did nothing to validate the claim.
- **Unlinked edit.** S3 recommended a .NET reflection test after a different property of the same type changed. It ran exactly and inspected a different member. The selector labeled the relationship as type-level, yet still offered the command. This was the one specific recommendation on twelve unlinked controls.
- **Fallbacks.** The same two tasks received broader suggestions on fault, meaningful edit and restraint. No clean base received a command. Broad suggestions, withheld locations, displayed commands and diagnostic probes remain separate.

## What goes wrong if we trust a name alone

These independent examples use a clean base, change only the first return value from 60 to 61, and compare actual test outcomes to the unmodified S3 output. Each base passes three tests.

- **Python.** A package re-exports `limit` from its speed module using a wildcard import. A sibling rail module defines a different `limit` returning 70. Test a direct import from the speed module, a call through an alias of the package, and a call through the rail module. The first two fail. Only the direct import gets a command. Both qualified calls are locations without evidence. The pending calls retain distinct receiver names, which by themselves do not resolve the re-export.
- **Go.** Give `Road` and `Rail` separate `Limit` methods returning 60 and 70. Call them in separate tests on `(Road{})`, `(Rail{})` and `var r Road`. Both road tests fail. Only the typed variable gets a command. Julie preserves both literal receiver expressions in pending calls, but neither has a resolved call edge to the method. With two same-named definitions, neither literal call becomes a selected test. A rule based only on the method name would include the rail test.

Neither example justifies promoting a weak link. Binding would require independent checks of owner identity, alias resolution and shadowing. These are controls for interpreting the losses, outside the [closed trial](../protocol.md).

## Why the Node commands disappeared

All four original Node faults had an indexed CommonJS import to `node:test` and lacked both a test script and a recognized competing dependency in the nearest package. [Runner selection](../../../crates/code-kb-core/src/test_commands.rs#L736) checks that package. The offline harness already knows the runner from the private case record. That label is unavailable to an agent.

The [independent controls](../../../scripts/test_selection_node_diagnosis.py) pair CommonJS and ES modules with and without `"test": "node --test"` in the committed manifest. The source and edit are identical within each pair. Both versions have the same test symbols, direct link and full runner membership. The configured copy supplies a command. Its scriptless twin has the same location without a command.

- Julie records the built-in module as the source of the import in both module formats. A comment supplied no test. A local function named `test` was indexed, but lacked that import and registered no test with the apparent title. Checking the file name, test flag or text alone would accept false signals. A file import alone cannot rule out shadowing at the registration site.
- A child package with its own script received a command scoped to that directory. A competing runner declaration selected a different tool. No package executor or installer was invoked. These boundaries matter even with a genuine built-in import in the file.
- For a simple top-level test, the configured command split into arguments ran **zero tests and exited 0** on both copies of both module formats. The literal argument control selected only the failing target on all four. The passing sibling ran separately.
- Additional method controls in both module formats selected each duplicate title in its own file, the punctuation-heavy title, and the passing sibling exactly. Across all four projects, 20 top-level method controls ran exactly. The four child-only filters passed the evaluator's membership prediction but ran zero cases. The harness refused control characters in method filters.

### A second Node failure appears after recognition

[The formatter](../../../crates/code-kb-core/src/test_commands.rs#L1651) escapes a terminal dollar sign for a double-quoted shell word. The offline [parser](../../../scripts/precision_runner.py#L143) uses `shlex.split` and retains the escape before `$`. The [anchored-pattern check](../../../scripts/precision_runner.py#L360) correctly refuses that argument as a method selector. This is a mismatch between displayed shell text and the evaluator's argument parser. No archived S3 Node command reached that parser.

A fresh CommonJS example makes the consequence visible. Use a configured package, a separate function `readWidth()` returning 1 and three tests named `size`, `size$` and `size$ bonus`. The first asserts equality with 1. The others require a positive value. Change the return to 2. S3 emits three commands. The frozen evaluator refuses all three before execution.

| Title | Argument parsed from the displayed command | Intended regex argument | Actual case with intended argument |
|---|---|---|---|
| `size` | `^size\$` | `^size$` | First test alone, failed |
| `size$` | `^size\\$\$` | `^size\$$` | Second test alone, passed |
| `size$ bonus` | `^size\\$ bonus\$` | `^size\$ bonus$` | Third test alone, passed |

Evaluating the first parsed argument with Node's `RegExp` against the three strings matched **both passing titles and missed the failing title**. The other two parsed arguments matched nothing. Only independently constructed, validated filters were used to run these three method controls. Preserving a literal dollar and preserving an end anchor are different requirements. A blanket removal of backslashes is unsafe. The first version of the fixture gave the function and the first test the same name, which yielded name-only evidence and no commands. Giving the function its own name isolated argument handling.

## One experiment worth running

**Try a shell-free Node selector for a single top-level test in a fresh offline trial.** Start from a proven call to the changed operation and a registration bound to an unshadowed built-in `node:test` import in that file. Carry the working directory, file and anchored literal pattern as separate arguments all the way to the runner. Render shell text only for display. Require the nearest package to be compatible, reject competing configurations and keep unknowns explicit.

| What changes | Owner | Upper bound on additional distinct faults in this archive |
|---|---|---:|
| Detect the built-in runner but reparse the current display string | Package detection | 0 with the frozen parser |
| Pass the correct arguments but leave detection unchanged | Offline command consumer | 0 because there is no command to consume |
| Check both together while keeping the evidence requirement | Offline Node experiment | At most 3, all synthetic. Both fixes are needed for the same three faults |

The four Node tasks share the package condition. Only three have strong links. One of those is the factory case. If the experiment cannot separate use of the changed property from a sibling property, abstain there too. The remaining two numerical changes are the cleanest positives. The dispatch case would also need a key-specific link. The optimistic ceiling of eight hits overall remains below the old minimum of twelve.

Use bounded lookups for the existing package and import facts in the same snapshot, with no test process during selection. A missing binding or shadowing fact calls for abstention. Preserve literal dollars and punctuation, reject multiple registrations in a file, and exclude nested or dynamic titles. An isolated passing sibling, unrelated factory option, local lookalike and incompatible child package must stay unselected. Verify actual case membership and exits on independent real projects, including the cost of selection, process startup and full-suite fallback. A zero-case success is a miss. No changes to ranking, default tools or agent routing follow from these results.

## Verification

On 22 December 2026 UTC the offline run used Linux x86-64, Git 2.56.1, Python 3.13.14, pytest 9.2.0, Node 26.15.0, Go 1.27.5, .NET SDK 10.0.115, Julie 3.14.0 at `references`, Rust 1.100.1 and Ruff 0.17.7. The [archive record](../results.md#verification) at `d1fcef8` identifies the seven sealed stages. Both review files matched the digests in their reconciliation file, which itself sits outside those locks. The judgment checks also used source, runner output and registered expectations.

The combined pass ran from 14:30:24 to 14:30:55 UTC. All 24 bases, 24 faults and 48 passing edits matched both the original S3 binary (`19e76b518484`) and the [test-only probe](README.md) exported from `7de5cd6`. Checks covered order, commands, evidence, limits, fallback suggestions and default visibility. The [reader](../../../scripts/selection_diagnosis.py) reconciled 1,111 rows across four lists with the sealed inputs. The input hashes, stage contents, evaluator, runner, binary hashes and tool versions agreed before and after. The private ledger retains every trace, case and attempt. The pinned probe executable had SHA-256 prefix `59578a84480b`.

Follow the [replay instructions](README.md#replay-the-archived-diagnosis-locally) to reproduce the controls. The original 96 full inventories were reused. The four Node fixtures and the independent receiver, import and dollar-sign examples were created separately. These timings describe the investigation only. The production workspace, Windows, macOS and runner families beyond these four were outside this offline check. A later product change would require [language and platform coverage](../../../AGENTS.md).

At 14:35 UTC, 44 tests passed with no skips. The four files contained 15 reader checks, four paired Node checks, 13 replay checks and 12 runner checks. The two focused Rust smoke examples covered a direct positive and a withheld name-only method. No production binary was rebuilt.

```bash
for test in test_selection_diagnosis.py test_selection_node_diagnosis.py test_selection_replay.py test_precision_runner.py; do
  python3 -B -m unittest discover -s scripts -p "$test"
done
ruff format --check scripts/{selection_diagnosis,test_selection_diagnosis,test_selection_node_diagnosis}.py
ruff check scripts/{selection_diagnosis,test_selection_diagnosis,test_selection_node_diagnosis}.py
git diff --check
```
