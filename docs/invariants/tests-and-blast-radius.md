# Report recovery, coverage, related tests, and blast radius

Part of the core invariants in `AGENTS.md`.

- Report recovery: `find_references`, `blast_radius`, and `check_edit` accept `offset` and
  `limit`, with equivalent CLI `--offset` and `--limit` flags. Each displayed section uses its
  own page window; counts describe the complete report subject to stated discovery/check cuts.
  The first callers page lists up to `limit` rows of each label and of the text-only lines in
  report order, so `offset` = `limit` continues every section and no row shows twice.
  A file with more than 20 text-only lines in a window shows three line numbers, a count,
  and the offset to resume with a limit of 20. JSON retains all lines.
  Page sizes are at most 200. Restart at offset 0 after editing or rebuilding the index.
  `blast_radius` can show discovered low-signal rows with `include_low_signal` /
  `--include-low-signal`; its graph discovery ceiling remains 200. Incomplete test coverage
  names a broader command only when repository configuration identifies a runner, otherwise
  it names the broader scope to verify. Candidate-only references still add no impact edge.
- Coverage line: when the target of `find_references` (callers) or `blast_radius`, or a file of a
  file, folder, or diff target, is in a language for which julie's `language_capability_gaps`
  records an `exception` for `identifiers` or `pending_relationships` (JSON, TOML, Markdown,
  `go.mod`, `go.sum`, `qmldir`, regex), one line under the header says `Coverage: the index records
  no reference sites in json files (julie: identifiers exception), so this answer lists no site
  inside them.` JSON adds `coverage_gap`. An index with no capability table prints no line.
- Related tests (`get_symbol_context`, after the report's tests in `### Tests to run`): callers from relationships, pending calls, and references
  that are tests, test classes, or functions and methods in test files that are members of a test
  class or have a name that reads like a test (`names_a_test`), so a module-level app factory such
  as `create_app` is not a related test. A helper function defined inside such a test counts as
  that test (`enclosing_test`) unless that test is setup; never the target itself, never setup, teardown, or
  fixture members, and none for a target in a document language. A constructor gets the related
  tests of its class. The name and full-text stages run only when the target's name has one
  definition in the index and is not a dunder name. `member_access (candidate)` rows do not enter
  through the reference stage; independent name and full-text test suggestions still apply.
- Language-agnostic callee filtering: `find_references(direction="callees")` and `get_symbol_context`
  filter unresolved AST tokens against workspace symbols, eliminating external stdlib/runtime noise
  across supported languages by default (`include_external: true` / `--include-external` restores them).
  A callee row names the definition the call reaches (``→ `AppContext.push` (src/flask/ctx.py:416)``),
  or up to three candidates, or says that more than three definitions have that name.
  The line `Not listed: N more uses` counts the calls, type uses, and base types that the index ties
  to no definition.
- Blast radius & test prediction: `blast_radius` (alias: `impact`, CLI: `code-kb blast-radius` / `impact`)
  computes multi-hop reverse reachability and predicts targeted tests to run. The walk goes level by level: one
  SQLite query per level finds the callers of the symbols that the level before added, so a symbol that
  several paths reach is expanded once, and the depth-5 count and the open-end check below reuse the same walk.
  A JavaScript call that julie stores only as an identifier (`res.send()`) is a caller step when its receiver
  names the object the target is assigned on (`res.send = function`), or is `this` in a function assigned on
  that object, and no other definition is assigned on an object of that name.
  The experimental `tests_only=true` view (CLI `blast-radius --tests-only`) accepts a diff
  only. It ranks specific commands and commandless tests independently, three per page
  by default. Keep the same read snapshot for discovery, evidence and command resolution.
  Preserve the ordinary impact pool and its 200-row limit. Share five supplemental targets
  and three seconds across all extra lookups. Keep earlier results and disclose cuts.
  Attach only verified changed lines or HEAD deletion spans. Whole-file reach cannot
  identify an edited member. An owner, fixture or factory link describes only that use.
  Keep broader runner advice separate. The tool never executes a proposed command.
  Auto-discovers uncommitted git changes when no target is passed and walks from the innermost symbol
  that holds each changed line, or from every symbol of the file when a hunk touches no function, method,
  or type (a changed import or module-level constant); outside a git repository that
  call is the `check_edit` error `not a git repository: <root>` (MCP `isError`, CLI exit 1). A caller at depth 1 is a
  `direct caller`, a deeper one an `indirect caller [depth N]`. A caller defined inside a test
  (a view function in a pytest test), also as a method of a class defined inside it or of an
  anonymous class that a local variable holds, is replaced by that test, ``encloses `index` (direct caller)``, unless the test is setup or a fixture. A member of an anonymous class steps to the symbol that creates the object, or to the function around a local variable that holds it, with the reason ``creates `<anonymous Task in make>` ``, and the walk goes on to that symbol's callers. A caller that julie flags as a
  pytest fixture is replaced by the tests that take it as a parameter, by the name in its
  `@pytest.fixture(name=...)` when it has one: in its file, or under the directory of the
  `conftest.py` that defines it. A fixture that takes that fixture is replaced by the tests that
  take it in turn. A setup member in another test framework, such as an xUnit test-class
  constructor or a Python `setUp` or `tearDown` method, is replaced by the tests of its class. A
  fixture or setup member with no such tests stays, labelled `fixture` or `setup`. A test, fixture, or setup member among the seeds counts the same way: the target (`the target is a test`), every one in a target file (`in the target file`), and, with no target, the ones whose lines the uncommitted diff touched (`changed in the diff`; a hunk that only removes lines touches the line before them). A seed is a test only when julie flags it as a test, a test container, a fixture, or setup, or when it is a function or method whose name reads like a test in a test path; another member of a test class, such as a helper method or a data class, is walked like other code. A test in a seed file that the walk reaches from another seed is listed like any reached test. The diff comes from `git diff HEAD` and the untracked files, with paths relative to the root. Ordinary walk rows follow the call graph: a caller, a fixture user, a test of a setup member's class, a test that encloses a caller, or a test that reaches the target through a constructor. When the walk finds no test for one symbol, the rows are the `Tests that call or use it` of its callers report, with the reason `uses it (find_references)`, or `uses it by name only (find_references)` when only `likely` sites with the basis `name only` reach the test; a test container the walk does not start from (a Rust `mod tests`) is then its own row, `the target is a test`. When the walk lists tests, the report's tests that the walk did not list follow the walk's direct tests, before its indirect ones, with the same reasons; a test that calls the target replaces its indirect row, and a test that only its name ties follows every test of the walk. When the walk found a caller, it does not go on from a caller that only its name ties. The lists are joined first and cut to `limit` last. For a diff, the tests in the callers report of each function, method, or constructor outside tests that holds a changed line follow the walk's tests the same way, when at most 5 hold one, and such a function whose report has a `proven` or `likely` site is no open end; the callers of its report that hold no changed line join the impacted symbols as for one symbol. For a file or folder target, the callers report (without the text scan) of each function, method, constructor, and type of it outside tests and test files, and of each variable or constant at module level, runs in line order until 3 s from the start of the call pass; the symbols stream from one query one at a time, and each report checks its sites only for the time that is left. So a test that reads a decorated command (`run_command.make_context()`), passes a module-level object (`runner.invoke(cli)`), or names a class as a value (`cls=FlaskGroup`) is listed with the reason ``uses `run_command` (find_references)``, with the other direct uses before indirect callers and never in a constructor fold; a test that only `name only` sites tie is left out, a symbol whose report has a `proven` or `likely` site is no open end, and the answer counts the symbols left unchecked, which the query counts without loading them (`find_references did not check N symbols of the target within the time limit`, `report_symbols_unchecked` in JSON). The callers of those reports' `proven` and `likely` sites outside the file or folder join the impacted symbols as for one symbol below (a method read as a value in another file, `return [app.handle_error]`), and the walk goes on from them; a call of an overload keeps its caller, since every overload of a group is in one file and so is a seed. A file or diff target also counts the symbols whose report failed (`find_references failed for N symbols of the target`, `report_symbols_failed`), and a file, diff, or symbol target counts the sites that a report did not check within its time limit (`find_references did not check N sites within the time limit`, `report_sites_unchecked`); each of these counts adds the broader test scope. The walk follows calls, never a read of a member (`cls.handle_user_exception` without a call). So for one symbol its callers report (its labels without the text scan) runs when the walk finds no test or no impacted symbol, or when a site of the target's name (a member read, a type use, a base type, or a call that julie did not resolve) lies outside the symbols the walk listed (`has_unlisted_site`): each caller of a `proven` or `likely` site that is not a test and that the walk did not list is a depth-1 row after the walk's depth-1 rows (a caller that the walk listed deeper moves to depth 1, and the walk goes on from it again; when the walk found impacted symbols, a `likely` member access of a function, method, or constructor with the basis `receiver not typed` or `name only` is a candidate and adds no row, and for a target with overloads a call adds no row, since the walk drops a step from a caller whose every call of the name binds only other overloads (`OverloadSteps` in `overloads.rs`) and keeps the others for each overload they fit) with the reason `direct caller (find_references)`, or `direct caller (find_references, name only)` when only `name only` sites tie it, and the answer says how many `unresolved` sites the index could not tie to the target. The walk then goes on from those callers with one level less depth, and its tests, impacted symbols, open ends, and deeper-test count join the answer one level deeper (`direct caller` becomes `indirect caller [depth 2]`); a symbol that both walks list keeps the smaller depth, and the rows stay in depth order. `No downstream callers found within depth.` stays only when the report has no site, and for a file or git-discovered seed when neither the walk nor its reports find a caller; JSON adds `reason` to such rows, and `callers_report` with the site counts when the walk found no impacted symbol. A shared word, file stem, or error handler alone never selects a test, and it adds no `possible` row for a call that the runtime makes. When a caller lies past the depth (the walk looks one level further, up to the largest depth, 5), a second walk to depth 5 counts the tests it adds (`tests_past_depth` in JSON). A list then ends with ``The walk stopped at depth N. A `depth` of 5 lists M more tests.`` when M is above 0, and a walk that finds no test says ``The index found no test path within depth N. A `depth` of 5 lists M tests.``, or `The index found no test path within depth 5. Run the full test suite.` when M is 0; the count is `at least M`, and JSON adds `tests_past_depth_cut`, when that walk reached the 200-row ceiling. A walk with no caller past the depth that finds no test says `No test reaches it through the index. Run the full test suite.`; a list that `limit` or the 200-row discovery ceiling cut says neither. An open end is a function, method, or constructor that the walk reached and that is not a test (the target, a symbol on a line the diff touched, a symbol of a target file, or an impacted symbol) when no caller step of the walk leaves it except a call to itself, such as `App.__call__`, which the runtime calls. When the depth-5 walk runs, the open ends come from it, so an open end past the depth warns even when that walk lists no more tests. The answer lists up to three under `### Open Ends` with their kind and location, warns that tests reaching the target through them may be missing, and ends with `N more; pass offset 3 to list them.` when there are more; a page at another `offset` lists the open ends of its window like the other sections. JSON adds `open_ends` with every one. The target is no open end when its callers report has a `proven` or `likely` site. `scripts/bug_replay.py` measures these warnings against the tests that planted bugs break (`evals/bug-replay/README.md`). For a file target, tests are grouped by file and source line within each depth, before pagination. The tests in one test file that reach the target only through a constructor fold into one row for that file, `N tests reach it through a constructor`; a file with one such test lists it. When `limit` cuts a list,
  the answer says how many rows it shows of how many it found.
  When the walk and callers report find no test for a Python error or exception method,
  a WSGI `__call__` open end on its own class can trigger suggestions. A test must
  register an error handler and make a test-client request in a file that imports the
  class or a same-named module, or in the defining file. These rows say `heuristic`,
  keep the full-suite warning and add no caller edges.
  A Python file impact walk also checks tests using explicitly imported module objects
  constructed through a proven `__init__` path at depth 3. The supplemental search
  uses at most 500 ms of the existing file budget, flags an early stop with
  `module_tests_incomplete` and contributes to the count beyond a shallower depth.
