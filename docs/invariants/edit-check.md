# Edit check summary

Part of the core invariants in `AGENTS.md`.

- Edit check: `check_edit` (CLI `code-kb check [--base REV]`, `edit_check_op` in `ops.rs`) compares the
  working tree with a base revision (the given `base`, else the session base, else `HEAD`) and lists each
  symbol whose shape changed: removed or renamed, its parameters or signature, the fields of a class,
  struct, or record, or the variants of an enum. Each change lists the sites the diff reached, the
  `proven` and `likely` sites it did not reach, a count of the `unresolved` ones, and the tests to run:
  one test from each change in turn. A change lists its direct tests and then the tests reached
  through callers of `proven` and `likely` sites up to depth 5. For a removed field, its readers
  and tests reached through them precede the tests of the containing type. The check keeps 50 commands. A test that no
  runner the project configures runs alone keeps its place on its own line (`Tests with no run command`),
  and the check keeps 50 of those. A line after them gives the count and each reason the list can be
  incomplete (tests with no run command, the walk's ceiling, depth, or open ends) with the broader test
  command. The Stop hooks skip that walk, since their reason lists no tests.
  `code-kb check` exits 0 with or without such sites and 1 on an error; with `--fail-on-proven` it
  exits 3 after the report when a change has a `proven` site outside the diff. MCP `check_edit` has
  no such option.
  A Java, Kotlin, Scala, C#, C++, Swift, or VB.NET call outside the diff that binds another
  overload of the same owner by an exact match (julie's `arg_types` all known and equal to the
  parameter types they fill, Kotlin and Scala `arg_names` by name, Swift `arg_labels`, omitted
  parameters with defaults) is no site of a
  parameter or signature change. Custom type namespaces stay distinct; only explicit framework
  aliases such as `System.String` normalize to keywords. With typed overload evidence, an
  accepted argument count alone never drops an unbound call.
  Required named parameters are checked before accepting an argument count where the language
  reader can establish binding. Missing names keep the site outside the diff; ambiguous source
  or a spread that could supply them stays unresolved. Removed indexed members include reads
  tied to their owner. The `proven` and `likely` sites outside the diff of a removed or changed
  field, property, variable, or constant list writes first, then read-writes, reads, and sites
  with no access, each tagged `write`, `read-write`, or `read` after its caller; JSON adds
  `access`. A callback value is an advisory dependency when the callable contract
  changes, since its invocation is unknown; a removed callable value can be a proven dangling
  reference. Competing overloads and receivers retain their uncertainty.
  The base symbols come from a `julie-extract scan` of the base content of the changed files into
  `<root>/.code-kb/check/<pid>/`, removed after the call; the main index changes only by the refresh
  of the changed files. A check covers at most 200 files and 30 symbols and starts no step after 20 s, and the
  answer states each cut. A base symbol missing from the working rows whose name still stands in a
  line of a parse `error` that julie records for the working file is not removed, and a type does not
  lose such a field or variant; the answer counts them in a cut (`Not compared: N symbols of
  `path` …`), since the extractor lost them, not the edit (julie 3.12.0 parses a Razor file with a
  `@* *@` comment inside an `@if` block as one error). `code-kb hook SessionStart` reads the hook JSON on stdin and writes
  `<root>/.code-kb/sessions/<session_id>.json` with `{"base": "<HEAD sha>"}` when the root is a git
  repository with a commit, with or without an index; a file that has a base keeps it, and files
  older than 7 days are removed. `code-kb hook Stop` and `code-kb hook SubagentStop` run the check
  against that base and print `{"decision":"block","reason":…}` when a `proven` site is outside the
  diff, never for a `likely` site, a `signature changed` row, or a JavaScript parameter change,
  never when `stop_hook_active` is true, and nothing on any
  error or when another `julie-extract` wrote the index (the server or the CLI rebuilds it; a hook
  never does). The session file keeps the last checked and the last blocked diff hash
  (`checked_diff`, `blocked_diff`): a Stop on either runs no scan and prints nothing, and a
  `<session_id>.lock` file makes parallel hooks of one session wait up to 2 s, so they block once.
  `hooks/claude-codex-hooks.json` wires them. The text, every rule, and the known limits are in
  `docs/edit-check.md`; change that file with the code. `scripts/edit_replay.py` replays the check
  and the Stop hook offline on real commits and session events (`evals/replay/README.md`); the
  scores are in `docs/replay-baseline.md`, and the session cases stay outside the repository.
