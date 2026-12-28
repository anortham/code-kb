# Token-dense output

Part of the core invariants in `AGENTS.md`.

### 3. Token-Dense Progressive Disclosure
- Always return the most compact representation that answers the query.
- Strip implementation bodies in `file_skeleton`.
- A skeleton that would show no row (a script of top-level statements, a file of re-exports)
  prints `Nothing to outline.` with its top-level rows by kind, at most three names with lines
  each, and a pointer to `get_symbol_body`. A file with no symbols, a file of a language with no
  extractor, and a path the scan skips each get one line that says so.
- `get_symbol_context` answers an edit of one symbol in one call (`get_context_slice_selected_op`
  in `ops.rs`, `format_context_slice` in `formatters.rs`), in this order: the target, its
  signature and `Returns: <type>` when julie's `type_facts` row of a function, method, or
  constructor names a type that the signature does not spell outside its first parameter list
  (`fn new() -> Self`), the body, `### Callers`, `### Tests to run`, `### Conventions`, `### Dependencies`
  (immediate callee signatures, each with `; Returns: <type>` by the same rule), `### Types`,
  and `### Open Ends`. `### Callers` comes from `reference_report_for_impact` (the labels and the
  3 s limit of `find_references`, without the text scan): the `Sites:` line, then the first 8
  `proven` and 8 `likely` sites grouped by label as `find_references` prints them (writes first,
  with the access counts, for a field, property, variable, or constant), a fold line
  for the rest of each label, the count of sites not checked within the time limit, the
  `Not visible to this index:` line of `find_references`, and a line that names
  `find_references(symbol_id="…")` and `blast_radius(symbol_id="…")`. The overloads of one answer
  share the 3 s: each report takes an equal part of what the reports before it left. A target with
  no site gets the one line ``No indexed code calls or uses `name`.`` and that `Not visible` line,
  and a failed report a line that names `find_references`. `### Tests to run` lists the report's `Tests that call or use it`
  with their run commands, then up to 5 related tests (below) with an indexed use that it does not
  list, first those that the index ties to the target, then those with an untied read of the name
  (`uses the name, not tied to the target`), with a command where `test_commands.rs` names one. If
  fewer than 10 tests are listed, the existing depth-2 walk fills remaining places with distinct
  tests and labels how it reached each one (`reason` in JSON). Places that stay free go to more related tests with an indexed use, then to
  the tests that only hold the name, with the reason `name or text match only`. A test whose every
  site in the report is `excluded` is no related test. The line `… N more indirect test rows` counts
  the walk's tests that have no place (`tests_left_out` in JSON, `at least N` and
  `tests_left_out_cut` when the walk stopped at its ceiling), and `… more tests use` says
  that related tests have no place (`more_related_tests`). The display folds after 10. `### Open Ends` lists the
  first three open ends of the depth-2 `blast_radius` walk from the target, which reuses the same
  report, and leaves out a target with no site. `### Conventions` (`find_sibling_conventions` in
  `queries.rs`) lists the markers that the target's siblings share, from julie's `symbol_annotations`.
  The siblings are the other symbols of the kind the output shows for the target with its parent,
  or, with no parent, in its file with no parent, so a `self.` attribute is no sibling of a
  `@property` method; the target's overloads count. A marker is an annotation key and its
  carrier, so `derive(Debug)` and a bare `Debug` differ. It is a convention when at least two thirds
  of the siblings carry it, with 2 or more siblings. Each row shows the marker as written, or only
  its name when the siblings write it with different arguments (`serde`), then `N of M
  siblings`, and whether the target has it. The ones the target lacks come first; the section shows
  8 and folds the rest, and prints nothing when no marker is shared. The section counts toward the
  context budget, and only the caller rows yield to the body. Every query reads the one index snapshot of the answer. CLI `context --json` adds
  `return_type`, `callers` (`counts`, `sites`, `unchecked`, `cannot_see`, and `access_counts` when the split applies), `tests`, `open_ends`, and
  `conventions` (`annotation`, `carrier`, `text`, `siblings_with`, `siblings`, `target_has`; left
  out when empty).
- `file_skeleton` with `public_only` (CLI `skeleton --public-only`) hides each row whose julie
  `visibility` is `private`, `protected`, or `fileprivate` (`HIDDEN_VISIBILITIES` in `queries.rs`),
  with the rows below it, and keeps `public`, `open`, `internal` (Rust `pub(crate)`, Java package
  private), and a row with no visibility fact. A file says `// Public surface: N private rows
  hidden.` under its header, or `// No public rows: N private rows hidden.`; a folder outline names
  only the definitions it keeps and counts the others per file (`[function open, 2 private]`).
  `docs/language-support.md` (Public surface) gives the rule per language.
- `OUTPUT_BUDGET_CHARS` in `formatters.rs` (32,000 characters, about 8K tokens, below the 10K tokens
  at which Claude Code warns about a large MCP answer) bounds a file skeleton and the source in a
  `get_symbol_body` or `get_symbol_context` text answer. A skeleton over it prints its rows in
  breadth-first order until the next row would pass it: a container with no row left shows
  `{ /* N rows hidden: Lx-Ly */ }`, the rows left out of a group fold into `/* N more rows: Lx-Ly */`,
  and a line under the file header says so. A fold or a collapsed row names the lines of the rows
  below it too, which can lie outside its own span (a Rust method in another `impl` block). The
  bodies of one answer share what its location comments, overload header, and context sections
  leave (`fit_bodies_to_budget`, `fit_context_slices_to_budget` in `ops.rs`). A context body yields
  first; when the other sections leave a body less than 160 characters, the shown caller sites go,
  last first, and the `Sites:` line, the fold lines, and the drill-down line stay. A body over its share
  shows the skeleton of a container's members under a line that names the lines to read, or the
  lines of other source that fit and `// Cut to about 8K tokens: Read lines A-B for the rest.` CLI
  `--json` keeps the whole body. An outline with one unsupported file names its path when it fits in 240 bytes. A folder outline over it names 3, 2, 1, then no definitions per file (`[N
  definitions]`), then shows one level, and last lists the lines that fit and counts the others,
  under `[Shortened to about 8K tokens: …]`.

