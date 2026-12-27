# Language support and observed fixture coverage

`code-kb` accepts every language reported by its pinned `julie-extract`. The
language conformance test reads the installed `julie-extract languages --json`
report at runtime, then checks that both the fixture directory set and
`evals/languages/fixtures.json` match it. The current pinned report is Julie
3.17.2 with 42 language IDs.

Fixture sources live under `evals/languages/tests/<language>/` so they are
excluded from this repository's default searches. Paths in the table and
manifest's `file` field are copied to production-like paths inside a temporary
project before scanning.

Julie capability flags and code-kb behavior are separate evidence. The
capability column records only the booleans in Julie's `actual_capabilities`
report. The observed column lists operations the real-extractor fixture runs
through code-kb's shared core APIs. A listed operation proves the fixture case
works; it does not establish complete grammar or project-wide language support.

| ID | Fixture | Primary extracted symbol | Julie capability flags | Observed fixture behavior |
| --- | --- | --- | --- | --- |
| `rust` | `rust/sample.rs` | `anchor_rust` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `c` | `c/sample.c` | `anchor_c` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `cpp` | `cpp/sample.cpp` | `anchor_cpp` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `go` | `go/sample.go` | `AnchorGo` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `gomod` | `gomod/go.mod` | `example.com/conformance` (`module`) | `SPR` | `L/O/B/C/U`; caller and impact checks are N/A for this directive fixture |
| `gosum` | `gosum/go.sum` | No symbol is expected | `—` | `L∅/O/U`; symbol body, context, caller, and edit checks are N/A because a checksum file has no declarations |
| `zig` | `zig/sample.zig` | `anchor_zig` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `typescript` | `typescript/sample.ts` | `anchor_typescript` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `tsx` | `tsx/sample.tsx` | `anchor_tsx` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `javascript` | `javascript/sample.js` | `anchor_javascript` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `jsx` | `jsx/sample.jsx` | `anchor_jsx` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `html` | `html/sample.html` | `anchor_html` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `css` | `css/sample.css` | `.button` (`property`) | `SIPR` | `L/O/B/C/R/I/U/E`, plus custom-property navigation and ASCII, Unicode, and escaped custom-function calls in the same stylesheet and from another stylesheet |
| `vue` | `vue/sample.vue` | `anchor_vue` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `python` | `python/sample.py` | `anchor_python` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `java` | `java/Sample.java` | `anchor_java` (`method`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `csharp` | `csharp/Sample.cs` | `AnchorCsharp` (`method`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `vbnet` | `vbnet/Sample.vb` | `AnchorVbnet` (`method`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `php` | `php/sample.php` | `anchor_php` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `ruby` | `ruby/sample.rb` | `anchor_ruby` (`method`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `swift` | `swift/sample.swift` | `anchor_swift` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `kotlin` | `kotlin/sample.kt` | `anchor_kotlin` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `scala` | `scala/sample.scala` | `anchor_scala` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `dart` | `dart/sample.dart` | `anchor_dart` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `elixir` | `elixir/sample.ex` | `anchor_elixir` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `fsharp` | `fsharp/sample.fs` | `anchor_fsharp` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `erlang` | `erlang/sample.erl` | `anchor_erlang` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `lua` | `lua/sample.lua` | `anchor_lua` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `qml` | `qml/Sample.qml` | `anchor_qml` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `qmldir` | `qmldir/qmldir` | `Conformance` (`module`) | `S` | `L/O/B/C/U`; caller and impact checks are N/A for this module directive |
| `r` | `r/sample.R` | `anchor_r` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `bash` | `bash/sample.sh` | `anchor_bash` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `powershell` | `powershell/sample.ps1` | `AnchorPowershell` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `gdscript` | `gdscript/sample.gd` | `anchor_gdscript` (`method`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `razor` | `razor/Sample.razor` | `AnchorRazor` (`method`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `sql` | `sql/sample.sql` | `anchor_sql` (`function`) | `SIPRT` | `L/O/B/C/R/I/U/E` |
| `regex` | `regex/sample.regex` | `anchor_regex` (`function`) | `SIRT` | `L/O/B/C/U`; caller and impact checks are N/A for a named capture group |
| `markdown` | `markdown/sample.md` | `anchor_markdown` (`module`) | `SPR` | `L/O/B/C/U`; caller and impact checks are N/A for a heading |
| `json` | `json/sample.json` | `anchor_json` (`module`) | `SPR` | `L/O/B/C/U`; caller and impact checks are N/A for a data key |
| `toml` | `toml/sample.toml` | `anchor_toml` (`module`) | `SPR` | `L/O/B/C/U`; caller and impact checks are N/A for a table |
| `yaml` | `yaml/sample.yaml` | `anchor_yaml` (`module`) | `SIPR` | `L/O/B/C/U`; caller and impact checks are N/A for a data key |
| `xml` | `xml/Project.csproj` | `anchor_xml` (`function`) | `SIPR` | `L/O/B/C/R/I/U/E` |

The operation codes describe fixture assertions:

- `L`: exact name lookup through `lookup_symbols_op`; `L∅` is a path-scoped empty lookup for the intentional no-symbol case.
- `O`: `file_skeleton_op` includes the expected symbol or says that the file has no symbols.
- `B`: `get_symbol_body_op` returns a non-empty body and any configured body marker.
- `C`: `get_context_slice_op` returns the selected symbol and a non-empty target body. In a caller fixture, the context of the target also lists the fixture caller in its `### Callers` section, under the `Sites:` line; the CSS fixture checks this for a custom function.
- `R`: `reference_report` includes the fixture caller or reference source.
- `I`: `blast_radius_op` includes the fixture caller or reference source.
- `U`: `update_file` refreshes the changed fixture; every symbol name is replaced and the no-symbol fixture stays empty.
- `E`: `edit_check_op` reports the configured definition change and caller evidence. Separate-line callers must be proven or likely; a caller on the same physical line as the edit may be reported as `in_diff`. CSS separately checks custom-property and selector changes.

## Capability and fixture boundaries

- `S`, `I`, `P`, `R`, and `T` in the table mean Julie reported `symbols`, `identifiers`, `pending_relationships`, `relationships`, and `types`, respectively. `—` means all five flags were false. These report values are not inferred from the core behavior checks.
- Every symbol-bearing fixture checks exact lookup, skeleton visibility, body retrieval, context retrieval, and an incremental refresh. Caller fixtures additionally check caller references, the callers section of the target's context, impact, and edit detection. The context `Returns:` line and the return type on each callee line come from julie's `type_facts` row of a function, method, or constructor, so they appear in every language where julie records a return type and the signature does not spell it outside its parameter list (a Rust `-> Self`). The structural fixtures intentionally have no caller or cross-symbol reference to exercise; those specific checks are semantic N/A for the fixture, not claims that the language can never express references.
- The XML fixture uses a valid MSBuild project file so the extractor has script symbols and a same-file call to navigate. It does not stand in for every XML vocabulary.
- The XML edit fixture is one physical line, so the line-based diff reports its `caller_xml` site as `in_diff`; this is expected for a call on the changed line. Separate-line callers in the other fixtures must still be proven or likely.
- CSS uses a selector, a public custom property, a `var()` reference, and explicit `@function` custom functions. Julie writes each `@function --name(...)` as a `function` row named by its decoded name (`--escaped\ name_css` is `--escaped name_css`; the signature and the skeleton keep the written spelling), and each call as a `call` identifier with that decoded name and `arg_count`. ASCII, Unicode, and escaped declarations are checked through lookup, skeleton, body, and context, and their calls across references, context, and impact. [`result-call.css`](../evals/languages/tests/css/result-call.css) checks a `result:` call whose name extends a shorter function's name (`--foo名` and `--foo`), and [`other-stylesheet.css`](../evals/languages/tests/css/other-stylesheet.css) checks a call of a function that another stylesheet declares. The fixture reports CSS parse diagnostics while still extracting the selected symbols; this is limited syntax coverage. The fixture's ordinary declarations are not expanded into standalone symbols.
- Erlang's exported function name occurs in both the export attribute and declaration. Its refresh changes both declaration-bearing occurrences while leaving the caller's old call in place so edit-check evidence remains meaningful.
- `gosum` is an intentional no-symbol fixture. Its checksum is changed and rescanned; no symbol, body, or caller is expected.

## Experimental test selection for a diff

`blast-radius --tests-only` and `blast_radius(tests_only=true)` share the
ordinary impact walk across all 42 languages in the Julie 3.14.0 inventory.
The selector ranks direct uses, then callers and fixtures, then declaring types
and setup calls, then edits to tests. It spreads equivalent choices across
changes. A whole-file match or an untyped receiver can leave a location
without a command. The [runner rules](reach-sections.md) still apply.
A count of zero describes the evidence available in this index.

Additional lookups share a limit of five targets and three seconds.
Current indexed spans can supply missing functions and members. A verified
deletion can identify a surviving body or a declaration immediately after
removed annotations. A deleted declaration, a rename without changed lines,
stale files and ambiguous bindings can leave a gap. Each answer retains
at most 200 test identities. It lists cuts and broader commands separately.

- Python fixture parameters are scoped to their defining file or the subtree
  of a `conftest.py`. A potential override leaves the match unresolved.
- C# metadata enumeration and generic component renders can suggest a use
  of the declaring type when the namespace and owner agree. A matching
  Razor code-behind file may share a component name. An unbound Razor
  namespace, dynamic dispatch and the behavior of a rendered member remain gaps.
- Flask registration facts and C# mapping calls identify setup. No selection
  proves coverage of a specific HTTP method, route or application.
- Other languages use the common symbol and reference evidence where present.
  Configuration, markup and data edits without callable links can be unsupported.
  Runner support and actual execution coverage differ. See the
  [selection fixtures](../crates/code-kb-core/tests/test_selection_test.rs)
  and [CLI and MCP fixtures](../crates/code-kb-cli/tests/test_selection_test.rs).

## How test suggestions are ordered

The same ordering applies across languages. File impact puts direct uses before
indirect callers, groups tests by path and source line within a depth, and keeps
constructor-only groups last. An edit affecting multiple symbols takes one test
from each change in turn. For a removed field, direct readers and tests
reached through those readers take priority over tests that construct its owner. This keeps
a large set of callers for one symbol from crowding out the other changes.

Symbol context fills unused places in its ten-test display from the existing
two-step impact walk. These rows include the reason and a run command when
a compatible runner is configured. [Context fixtures](../crates/code-kb-core/tests/context_one_call_test.rs)
exercise Python, Rust, Go and JavaScript. The [file impact fixtures](../crates/code-kb-core/tests/blast_radius_test.rs)
include command objects used as values.

### Python framework tests

When the ordinary walk finds no test for an error or exception method, symbol
impact and context check for an open end at the same class’s WSGI entry point
(`__call__` with `environ` and `start_response`). Suggestions require an
indexed error-handler registration and a test-client request in the same test.
The test file must contain the class or import its name or a same-named module.
This can miss aliases, shared fixtures, custom client names and other frameworks.
These are heuristic suggestions. The index cannot confirm runtime dispatch, so
the caller counts stay unchanged and the answer still recommends the full suite.

### Python module initialization

At depth three, file impact can follow a call in a Python `__init__` method
through a module-level instance to a test that imports and reads that instance.
The constructor calls must be proven. A name-only match cannot add a test.
The [file impact regression](../crates/code-kb-core/tests/blast_radius_test.rs)
also checks a different module exporting the same name and the depth-two hint.

This check covers explicit imports from Python source modules. Package
re-exports, dynamically loaded modules and aliases can be missed. It uses up
to 500 ms of the time remaining after the file's direct reports. It checks up
to 12 constructors, 256 construction sites per owner and 24 module objects.
An early stop sets `module_tests_incomplete` and warns in the text answer.

## Julie 3.17 SQL scripts

[Julie 3.17.0](https://github.com/anortham/julie-extractors/releases/tag/v3.17.0)
keeps schema 9 and extraction contract 4. SQL scripts without semicolons parse, and so do
PL/pgSQL bodies, MySQL routines and events, and SQLite virtual tables. Queries on these files
return the tables, references and calls that parse errors hid before.
The first query refreshes an older index.

[Julie 3.17.1](https://github.com/anortham/julie-extractors/releases/tag/v3.17.1)
gives the same extraction output. Its Linux binaries start on glibc 2.34 or later.

[Julie 3.17.2](https://github.com/anortham/julie-extractors/releases/tag/v3.17.2)
speeds up large SQL scans and fixes procedure boundaries, aliases and column defaults.
JavaScript and TypeScript dispatch entries respect parameter shadowing and distinguish
types from values. Schema 9 and extraction contract 4 stay unchanged. The first query
refreshes the older index before incremental updates.

## Julie 3.16 test selection facts

[Julie 3.16.0](https://github.com/anortham/julie-extractors/releases/tag/v3.16.0)
keeps schema 9 and extraction contract 4. It adds facts for Python allocation,
literal dispatch keys in JavaScript, JSX, TypeScript and TSX, and CommonJS imports in TypeScript and TSX.
The first query refreshes an older index.

## Julie 3.15 grammar and scan updates

[Julie 3.15.0](https://github.com/anortham/julie-extractors/releases/tag/v3.15.0)
keeps schema 9 and extraction contract 4. It updates the C#, Razor and QML
grammars and speeds up fresh and incremental scans. The first query with
the new extractor refreshes an older index through the version guard.
C# file-scoped namespaces now span the rest of the file. Skeletons use the
namespace body span to distinguish braced blocks from semicolon declarations.

## Julie 3.14 schema v9

[Julie 3.14.0](https://github.com/anortham/julie-extractors/releases/tag/v3.14.0)
advances SQLite artifact schema 8 to schema 9 while keeping extraction contract
4, the 42 language IDs, capability flags, and extracted fact rows unchanged.
Writes against a schema 8 artifact return `schema_migration_required` (exit 3),
which triggers `code-kb`'s existing version guard and fresh-file rebuild path.

## Julie 3.13 .NET coverage

[Julie 3.13.0](https://github.com/anortham/julie-extractors/releases/tag/v3.13.0)
keeps schema 8 and the same language IDs and capability flags. The first query
with the new extractor rebuilds an older index through the existing version guard.

- The Razor regression in [reference_report_test.rs](../crates/code-kb-core/tests/reference_report_test.rs)
  checks that `@bind:after` calls its handler and that only the expression in
  a mixed URL attribute creates a variable read. The MSBuild fixture checks
  that explicit `Compile` and `RazorComponent` imports point to physical paths.
  These facts alone do not prove which project compiles a shared file.
- C# and VB.NET overload checks leave simple type bindings unproven when the
  nearest folder has multiple matching project files or its project cannot
  be read. [overload_binding_test.rs](../crates/code-kb-core/tests/overload_binding_test.rs)
  covers both languages.
- The F# regression checks typed tuple parameter signatures and the last
  source line of a unit of measure followed by blank lines.

## Julie 3.12 corrected facts

The [3.12.1 release](https://github.com/anortham/julie-extractors/releases/tag/v3.12.1)
is a patch on 3.12.0 with the same schema, contract, language IDs, and
capability flags. Its pinned `tree-sitter-razor` reads a `@* … *@` comment as
one token in every parser state, so a Razor file with a comment first in an
`@if`, `else`, or `@foreach` block, first in an element, or first in a `@code`
block parses whole; with 3.12.0 the file was one error from line 1 and kept
only its component class and directives, which `check_edit` read as every
`@code` member removed (code-kb 2.13.2 skips the symbols such an error loses;
with 3.12.1 the error is gone). An empty or comment-only block (`@if (x) { }`)
is still a local error. A Python `@property`, `@x.setter`, or
`@cached_property` method and a Dart getter or setter are now the containing
symbol of the identifiers, relationships, and type facts inside them, as a
method is; 3.12.0 gave them the class, so `find_references` named the class as
the caller of a write inside such a property and the `blast_radius` walk could
not step from the property to its readers. A property that holds a value keeps
the class as the container of a call in its initializer.

The [3.12.0 release](https://github.com/anortham/julie-extractors/releases/tag/v3.12.0)
keeps SQLite schema 8 and extracted-data contract v4. Code-kb rebuilds an index
written by an older extractor before serving it. That refresh brings corrected
declaration body ownership, parameter spans, syntax-aware body hashes, and
source-bound access, type, import, and annotation facts into the existing tools.
The 42 language IDs and five capability flags per language are unchanged from
3.11.0; the flags do not describe the depth of these corrections.

Code-kb keeps `references` extraction, including annotations. The new XML/XSLT
complexity metrics require `full` extraction and are outside the current tool
surface. Python calls through subscripted callables such as
`callbacks["key"]()` remain an upstream extraction gap; this upgrade does not
establish caller coverage for them. The existing conservative proof rules still
apply to indirect calls and ambiguous receivers. Bodyless TypeScript and TSX
abstract/interface ancestors keep their override's argument range unknown;
concrete ancestors still widen that range. The public 3.12 extractor still
marks a T-SQL `SELECT @variable = expression` assignment as `read`; code-kb
currently preserves that incorrect access tag. The new access regression covers
`SET` assignments and compound assignments, not `SELECT` assignment writes.

## Targeted semantic coverage beyond the matrix

The 42-language matrix checks one representative declaration and refresh path
per language. These dedicated real-extractor suites add deeper cases for
selected language families; they do not establish the same coverage for every
language or every grammar form.

| Area | Dedicated cases | Test file |
| --- | --- | --- |
| Corrected declaration body ownership | C typedef aliases, Go function-type parameters and interface methods, Swift function-type parameters, and HTML external versus inline scripts retain the correct body spans through body/context APIs and skeleton output. | [`extractor_312_body_test.rs`](../crates/code-kb-core/tests/extractor_312_body_test.rs) |
| Corrected grammar and fact consumers | Erlang macro catch recovery; parent-relative PowerShell imports and occurrence access; T-SQL routine signatures, bodies, `SET` access and the `NEXT VALUE FOR` non-reference; VB.NET adjacent parameter attributes and method conventions. Erlang local occurrences have no public symbol target. | [`extractor_312_facts_test.rs`](../crates/code-kb-core/tests/extractor_312_facts_test.rs) |
| PowerShell module exports | Default function exports, explicit comma lists, export-all, empty/dynamic/variable exports, and nested module re-exports. Each module import edge needs export evidence for the queried function; uncertain visibility stays unproven. | [`powershell_exports_test.rs`](../crates/code-kb-core/tests/powershell_exports_test.rs) |
| Syntax-aware rename matching | Rust nested block comments, F# and PowerShell block comments, and C# interpolation-code comments retain rename evidence. Lua long-bracket comments and formatting remain accepted controls; changed literal data cannot establish a rename. | [`extractor_312_rename_test.rs`](../crates/code-kb-core/tests/extractor_312_rename_test.rs) |
| Named arguments and accepted parameter ranges | Renamed named parameters, positional-only changes, required versus defaulted formals, optional and variadic ranges, external labels, language-specific name matching, and permissive calls. Examples: `kotlin_required_formal_after_a_default_reports_calls_that_leave_it_unbound`, `php_variadic_formals_do_not_narrow_extra_argument_acceptance`, and `swift_external_label_renames_report_the_old_call`. PHP extra positional arguments remain accepted; the variadic case does not imply a strict maximum. | [`edit_check_arguments_test.rs`](../crates/code-kb-core/tests/edit_check_arguments_test.rs) |
| Construction and field edits | Kotlin/Scala/C# primary constructors, Swift memberwise initialization, C/C++ aggregates, Zig structs, F# records, Elixir structs, and Ruby keyword structs; required/defaulted additions and named/positional removals; Python and Java reads of a removed field through a typed parameter or `self`, proven only when the receiver binds the owner. Examples: `a_kotlin_data_class_reports_only_a_missing_required_primary_property`, `a_cpp_designated_initializer_reports_removed_members_but_accepts_additions_and_custom_constructors`, `an_fsharp_typed_record_literal_needs_added_fields_but_a_copy_update_does_not`, and `a_removed_python_attribute_read_through_a_typed_parameter_is_proven`. | [`edit_check_fields_test.rs`](../crates/code-kb-core/tests/edit_check_fields_test.rs) |
| Moved symbols | A Go function, a Kotlin top-level function, a C# class, a Java class, and a Swift function moved to another file of their package, namespace, or SwiftPM target pair with the new symbol; a moved Go function or Java method that also changed lists its calls; a Kotlin function moved to another package stays removed. A Python function and a CommonJS function moved to a helper that the old file imports leave no proven site, a Python caller that imports the old module is still listed, and an unrelated definition of the name in an unimported module or another Go package does not hide a real removal. Examples: `a_go_function_moved_to_another_file_of_its_package_is_no_change`, `a_javascript_function_moved_to_a_commonjs_helper_that_its_old_file_requires_has_no_site`, and `a_python_function_moved_to_another_module_still_lists_a_caller_that_imports_the_old_one`. | [`edit_check_test.rs`](../crates/code-kb-core/tests/edit_check_test.rs) |
| Member reads and callable values | Python and JavaScript member reads, inherited/same-name owner negatives, CSS custom properties and selector composition, embedded HTML calls, C# constants, and callback-value dependencies. Examples: `removing_an_fsharp_record_field_reports_only_its_typed_literal`, `removing_a_css_custom_property_reports_its_reference`, `a_resolved_call_inside_html_is_a_reference_site`, and `a_changed_callable_reports_a_value_dependency_without_proving_a_broken_call`. | [`edit_check_members_test.rs`](../crates/code-kb-core/tests/edit_check_members_test.rs) |
| File-path imports | julie 3.10.0 writes `source` (the path or module as written) and `form` (the directive) on the import rows of C, C++, CSS, Bash, PowerShell, R, Ruby, F#, Dart, PHP (a new row for `require`, `include`, and their `_once` forms; `relative_to: "file"` for `__DIR__ . '/x.php'`), GDScript (a new row for a `preload` or `load` constant), and Java (`wildcard: true` on a star import), as it already did for Zig, Lua, and QML. code-kb resolves each path as the language does. From the importing file: a C or C++ quoted `#include` (then at any folder that holds the path, as an include folder would; an angle `#include` only there), a CSS `@import`, a Ruby `require_relative`, a PHP path with `relative_to: "file"`, a Dart relative URI, an F# `#load`, a bats `load` (with `.bash`), and a PowerShell `$PSScriptRoot/…`. From the working directory, read as the importer's folder or the project root: a Bash `source` or `.`, a PowerShell `./x.ps1` or `Import-Module ./x.psm1`, an R `source()`, a Ruby `load`, and a PHP plain `include`. A Ruby `require` searches each folder above the importer and its `lib`. Dart `package:name/x.dart` is `lib/x.dart` of the package whose `pubspec.yaml` has that name, and GDScript `res://` starts at the folder of the nearest `project.godot`. When two candidate files exist, the path is not resolved. A path built from runtime state (`$DIR/env.sh`, `require $base . '/x.php'`), a PowerShell module name (`Import-Module Common`), and an R `box::use()` are unknown and prove nothing. Outside imports: an import source that names an indexed file or folder by its path reaches the project before a runtime library with the same first name does, so a receiver bound by it is never excluded as an outside import: Zig `@import("widget.zig")`, `@import("core/math.zig")`, and `@import("root")` (the root source file), Lua `require("core.utils")` (`core/utils.lua` or `core/utils/init.lua`), QML `import "core" as Core` (a file or a folder), Dart `import '…' as s`, and GDScript `preload("res://…")`. Inner `.` and `name/..` segments are removed before the match. A source written from the importer's folder (`../lib/widget.zig`, QML `"../core"`) never counts as outside. A source that names no project file still is: `std`, Lua `cjson`, Dart `dart:` and the `package:` of a package that no project `pubspec.yaml` names, a C++ namespace alias or `using` of `std` or of a namespace that no project file declares (`namespace fs = std::filesystem`), and an R package that no project `DESCRIPTION` names (`dplyr::filter()`). A row that only loads a file or opens its names binds no receiver: a C or C++ `#include`, a CSS `@import`, a Bash `source`, a PowerShell dot-source or `Import-Module`, an R `source()`, a Ruby `require`, `require_relative`, or `load`, a PHP `require` or `include`, an F# `open` or `#load`, and a Java star import. So a receiver with that name (`json.dig()` after `require "json"`, `util.run()` after `import java.util.*;`) is never outside. Receivers: a Dart import prefix reaches only the top-level declarations of the libraries that the file (or the library of a `part of` file) imports with that prefix, through their `export` and `part` directives (4 steps, 64 files) and the `show` and `hide` lists; another definition is excluded with ``receiver `u` is imported from `package:blog/util.dart` ``. A GDScript `preload` or `load` constant reaches the class of its file, and through `extends` (a `res://` path or a `class_name`) the nearest base class that defines the name; another definition is excluded with ``receiver `Helper` is loaded from `res://scripts/helper.gd` ``. An R `pkg::f()` reaches only the `R` folder of the project package whose `DESCRIPTION` names `pkg` (proven as `qualified path`); any other package is outside. A Dart prefix whose imports or exports do not all resolve, or that a conditional import (`import 'a.dart' if (dart.library.io) 'b.dart'`) names, proves nothing. Bare calls: these languages put the top-level functions of a loaded file in one scope with the caller. A bare Bash, PowerShell, R, PHP, or Ruby call of a top-level function that one of the files the caller's file loads defines (directly or through the files they load, 4 steps and 64 files) is proven with the basis `import`; another top-level definition of the name is excluded with ``the file loads `greet` from `sh/lib/common.sh` ``. A site outside any function sees only the files loaded above it. In these languages a later load replaces a function, so the rule holds only when every load on the way resolves and nothing else can load the caller's file into a scope with other files: no project file loads it (or loads a path that the index cannot resolve and that holds its stem), and no framework loads it with other files (the `R` folder of a package, `tests/testthat`, a Ruby `.rake` file or `Rakefile`, a PHP project whose `composer.json` autoloads `files`). A PHP file with a namespace, and a Ruby name that a class also defines as a method, decide nothing. A bare Dart call of a top-level function sees the files of its own library (the library and its `part` files) first, then the libraries that its imports without a prefix bring the name from (with `show`, `hide`, and their `export` directives). One such definition is proven with `same library` or `import`; another top-level definition is excluded with ``the file imports `shout` from `dart/lib/util.dart` ``, ``the library defines `shout` in `dart/lib/part.dart` ``, or ``no import of the file reaches `dart/lib/util.dart` ``. A conditional import, an import or part that the index cannot resolve, and a Dart method of that name in any class (a call inside a class can reach it through the implicit `this`) decide nothing. C and C++: linking, not the include, picks the definition. A declaration in a header that the caller's file includes (4 steps, 64 files) is proven with `import`, and so is a definition in an included file (a `static inline` one). A definition in a source file whose stem matches an included header that declares the name is likely with ``the included `c/util.h` declares it``. A `static` definition in a file that the caller's file does not include is excluded with `` `add` is static in `c/other.c` `` when every include resolves. A call whose argument count fits no definition keeps the argument-count rule. Any other definition stays as before. Include reach (`reference_report/include_reach.rs`): a C or C++ site of any kind sees only its own file, the headers it includes directly or through other headers (an include that several include folders could resolve brings in each candidate), and every file that includes the site's file, directly or through other files, up to the source files that no file includes, with what those files include, because the file compiles inside each of them. A source file that another file includes (a template `.cpp` that its header includes, or a `.c` or `.cpp` file of a unity build) is no root: it sees what its includers see. C and C++ count as one language for the rule, since julie reads a `.h` file as C or C++ by its content. A definition in a header outside those files is never proven (not by a `qualified path`, a receiver, or julie's link), is never the definition that a site `resolves to`, and is no other definition of the site. When every definition of the target is outside them, the site is excluded with ``this file includes `binary_reader` from `include/nlohmann/detail/input/binary_reader.hpp`, not from `tests/abi/include/nlohmann/json_v3_10_5.hpp` `` (a definition of the name in reach), ``this file defines `input_adapter`, and its includes do not reach `…` ``, or ``this file does not include `…` ``. The rule decides nothing when an include in the walk does not resolve, a header on the way has no indexed includer, an include matches more than 8 indexed files (`#include <config.h>` in a project with nine `config.h` files), the walk passes 16 steps, 2048 files, or 512 includers, or runs out of its time limit (the time limit of the report's checks, or 3 s for a `blast_radius` walk), or the source of a file in reach has an `#include`, `#include_next`, or `#import` that julie did not record and that names a project file or a macro (`#include CONFIG_H`; julie records no `#import`); an unrecorded include of a header that no indexed file matches (`<algorithm>`) is outside the project. It also leaves alone a function, method, or variable in a source file (`.c`, `.cc`, `.cpp`, `.cxx`, `.m`, `.mm`, `.cu`), which linking can reach; a definition that a declaration without a body of the same kind and name in reach can complete (a method declared in its class, `int f();`); a type that a file in reach names after `class`, `struct`, `union`, or `enum` without a body (`struct S;`, `friend class S;`, `void f(struct S *p)`); and a namespace. The rule reads include rows from the index and reads the source of the files in reach only when it would exclude. The `blast_radius` walk drops a step from a caller to a definition that the rule rules out, and, since julie records no namespace that a macro opens (`NLOHMANN_JSON_NAMESPACE_BEGIN`) and keeps the functions and types in it top-level, a C or C++ call qualified only by project namespaces (`detail::input_adapter()`) steps to a top-level function or type of that name, unless every call of that name in the caller is qualified by a namespace that holds a definition of the name in a file the caller's file sees (`util::helper()` in a file that includes `util.h` never steps to a global `helper`). Examples: `a_copy_header_that_no_include_reaches_never_owns_a_qualified_site`, `a_definition_in_a_copy_header_does_not_take_a_site_from_the_included_one`, `the_walk_leaves_a_copy_header_out_of_the_tests_it_lists`, `a_header_sees_what_its_includers_include_and_an_orphan_header_decides_nothing`, `a_template_source_file_that_its_header_includes_sees_what_the_header_includes`, `a_source_file_of_a_unity_build_sees_the_files_included_before_it`, `an_import_or_include_next_that_julie_did_not_record_decides_nothing`, `an_include_that_more_than_eight_files_match_decides_nothing`, `a_call_qualified_by_a_namespace_in_reach_does_not_step_to_a_global_of_its_name`, and the valid cases in `crates/code-kb-core/tests/cpp_include_reach_test.rs`. CSS has no receiver or call that these rules decide, and an F# `#load` adds nothing to the module path (`Util.twice` is a `qualified path`). Examples: `a_receiver_imported_from_a_project_file_by_its_path_is_not_outside` (Zig, QML, and Lua), `a_lua_receiver_required_from_a_module_that_no_project_file_holds_is_outside`, `a_zig_receiver_imported_from_a_project_file_reaches_its_type`, `a_bare_call_reaches_the_top_level_function_of_a_file_its_file_loads` (Bash, bats, PowerShell, R, PHP, and Ruby), `a_load_that_the_index_cannot_follow_or_a_caller_that_another_file_loads_decides_nothing`, `a_bash_call_above_the_source_line_does_not_see_the_loaded_file`, `a_c_include_proves_the_header_declaration_and_leaves_linking_to_pick_the_definition`, `a_cpp_angle_include_of_a_project_header_proves_its_declaration_and_a_static_inline_one`, `a_dart_import_prefix_reaches_only_the_library_it_names_and_the_files_that_library_exports`, `a_gdscript_preload_constant_reaches_the_class_of_its_file_and_that_class_s_bases`, `a_cpp_namespace_alias_of_the_standard_library_is_outside_and_one_of_the_project_is_not`, `an_r_package_namespace_reaches_its_own_r_folder_and_any_other_package_is_outside`, `a_ruby_require_binds_no_receiver_of_its_name`, `a_java_star_import_binds_no_receiver_of_its_last_name`, `a_bare_dart_call_reaches_its_own_library_first_and_then_only_what_its_imports_bring_in`, and `a_bare_dart_call_that_a_class_method_of_its_name_could_take_decides_nothing`. | [`reference_report_test.rs`](../crates/code-kb-core/tests/reference_report_test.rs), [`file_import_test.rs`](../crates/code-kb-core/tests/file_import_test.rs) |
| Rust module paths | A use whose path is only module names (`relationships::extract()`) is read the way Rust reads it: from the module of the site, through `crate`, `self`, `super`, `use` rows (also renamed ones and those of an inline module), child files, `#[path]` attributes, glob imports, re-exports, and the crates of the project. It proves the definition it reaches, and another definition is excluded. A `use` inside a function binds only in that function. A file directly in `tests`, `benches`, `examples`, or `src/bin` is a crate of its own, so it is a child module only where a `mod` row declares it. An imported module wins over a file of that name that no `mod` row declares. A sibling module with the same name is no proof. When a macro hides the `pub use`, the only definition below the module is proven and excludes nothing; with several, or with a re-export from a dependency, the path decides nothing. A path that ends in a type (`Parser::new`) keeps the member rules and never reaches a free function. The `blast_radius` walk and `check_edit` follow the same rule. Known limit: a module that a build script or a macro writes is not seen. Examples: `a_child_module_path_proves_only_the_function_of_that_child`, `a_platform_reexport_never_excludes_the_function_of_either_platform`, and `a_hidden_reexport_with_two_definitions_below_the_module_decides_nothing`. | [`rust_module_path_test.rs`](../crates/code-kb-core/tests/rust_module_path_test.rs) |
| Functions and types local to a function | A function defined inside a Python, Rust, Kotlin, C#, Swift, Dart, F#, or Scala function, method, or constructor, a class, struct, enum, interface, trait, union, or type alias defined inside a Python, Rust, Kotlin, Swift, Scala, Java, C++, C, Go, or Zig function, method, or constructor (julie writes a C `typedef`, a C++ `using` alias, and every other alias as kind `type`, and a Java local record as a `class`), and a TypeScript, TSX, or Vue interface or type alias defined inside a function, is local to it: a site outside that function is excluded with `` `X` is local to `outer` ``, and the local symbol is no other definition of such a site. A function that julie hangs on a property, field, variable, or constant is local to it the same way: julie 3.10.0 writes a Scala `def` in the block of a `val` or `var` initializer that way, and names the class around the value as the caller of a call in that block, which still binds to the local function. The constructor of a local class is local to the same function. A site inside the function still binds to the local symbol. These are not local: a JavaScript-family function, class, or enum, a Lua `local function`, and an R `f <- function()`, because the outer function can return an object that holds it (`return { withdraw = withdraw }`), and julie records `acc.withdraw()` and `acc$withdraw()` as calls of that name; a PowerShell function, which the functions that the outer function calls can also call; a Ruby `def`, which defines a method of the class; a Bash or PHP function and a Lua `function f()`, which are global once the outer function runs; and a member of an anonymous class (below), which a caller reaches through the object that the function returns or passes. C#, Dart, VB.NET, F#, and Ruby have no local types, VB.NET has no local functions, Elixir, Erlang, and GDScript have only anonymous functions there, and a PHP class declared in a function is global once the function runs. Examples: `a_python_function_defined_inside_a_test_is_out_of_reach_of_other_files`, `a_function_defined_inside_a_function_is_local_to_it` (Rust, Kotlin, Scala, C#, Swift, Dart, and F#), `a_function_defined_in_the_initializer_of_a_value_is_local_to_it` (Scala), `a_python_class_defined_inside_a_test_is_no_other_definition_of_sites_outside_it`, `the_constructor_of_a_python_class_defined_inside_a_test_is_out_of_reach_of_other_files`, `a_type_defined_inside_a_function_is_local_to_it` (Java, Kotlin, Swift, Scala, Rust, C++, C, Go, Zig, TypeScript, TSX, and Vue), and `a_function_that_code_outside_its_function_can_reach_is_not_local` (Ruby, Bash, PHP, Lua, R, PowerShell, Kotlin, Scala, and JavaScript). | [`reference_report_test.rs`](../crates/code-kb-core/tests/reference_report_test.rs), [`anonymous_class_test.rs`](../crates/code-kb-core/tests/anonymous_class_test.rs) |
| Sibling conventions | `get_symbol_context` lists, under `### Conventions`, the markers that at least two thirds of the target's siblings carry: the other symbols of the kind the output shows for it with its parent, or with no parent in its file. A Python `self.` attribute is no sibling of a `@property` method. A marker that siblings write with different arguments shows by its name alone. It reads julie 3.11.0 `symbol_annotations`. julie writes them for C# and Razor attributes, VB.NET attributes, Java, Kotlin, Scala, Dart, and PHP annotations or attributes, Swift attributes, Python, TypeScript, TSX, JavaScript, JSX, and Vue decorators, Rust attributes (a `derive` carrier per trait), C++ `[[…]]` and C `__attribute__`, Go `//go:` directives, Zig `export`, F# attributes, Elixir module attributes, Erlang `-spec`, Lua `---@` tags, GDScript `@export` and `@onready`, and PowerShell attributes. Gaps: julie writes no rows for Ruby (`private def`, YARD tags) or R (roxygen `#' @export`). Bash, QML, and the data and markup languages have no annotation construct. Examples: `csharp_target_without_the_pure_attribute_that_every_sibling_carries_lacks_it`, `java_override_on_most_sibling_methods_is_a_convention`, `python_decorators_on_sibling_methods_list_the_lacking_one_first`, `rust_derive_on_top_level_structs_shows_its_carrier`, `rust_test_attribute_on_sibling_test_functions_is_a_convention`, `typescript_decorators_on_class_members_are_conventions`, `a_marker_on_one_third_of_the_siblings_is_no_convention_and_two_thirds_is`, `python_instance_attributes_are_no_siblings_of_a_property`, `a_marker_written_with_different_arguments_shows_its_name_alone`. | [`context_conventions_test.rs`](../crates/code-kb-core/tests/context_conventions_test.rs) |
| Anonymous classes | julie 3.10.0 writes a `class` row named `anonymous_class_L<line>` (metadata `type: anonymous_class`) for a Java `new T() { … }`, a Kotlin `object : T { … }` expression, a Scala `new T { … }`, a JavaScript, TypeScript, TSX, JSX, or Vue class expression with no name, an F# object expression `{ new T with … }`, a Ruby `Class.new`, `Struct.new`, or `Data.define` block that no constant holds, and a PHP `new class { … }`. Its members hang under it, and its parent is the function, method, property, field, or variable that creates it. Code-kb renames it after each scan and update to the type it creates and that parent (`<anonymous Task in make>`; `<anonymous in make>` with no named type; `<anonymous Task>` with no parent), read from the creation head (`new Task()`, `object : Task`, `class extends Base implements Task`, `Class.new(Base)`, `Struct.new(:a)`), so lookup, skeletons, callers reports, `blast_radius`, and `check_edit` show that name, a member shows as `<anonymous Task in make>.run`, and the other tools accept that name. Lookup lists the class only by its whole name, and ranked search leaves it out; its members stay. Its members are overrides of the base members in `Overrides` and `Overrides of` like the members of a named class. A `this` or `self` call inside it reaches its own members and its ancestors as in a named class, and a bare or `this` call in either one reaches a method with a body in an interface it implements (a Java `default` method, a Kotlin interface method with a body) through the class chain. A call outside the creator that names a member is never local to the creator: it reaches the member through the object, so it stays `likely`, or `unresolved` when the base member and other overrides can also reach it, or `excluded` when the receiver's type ties it to another definition, which the `Overrides` section then lists. `blast_radius` walks from a member to the symbol that creates the object (`creates `<anonymous Task in make>``), or to the function around a local variable that holds it, and on to that symbol's callers and tests. A test that holds the object, also in a local variable, encloses a call in it, in `blast_radius` and in the `Tests that call or use it` section; a member of an anonymous class is never a test of its own, even when julie flags one (`testHelper` in a Kotlin object expression inside a test), so no run command names the anonymous class. In Java, Kotlin, Scala, F#, and PHP an anonymous class that extends a class builds an object of it, so that line is a construction of the class; a JavaScript or TypeScript class expression and a Ruby `Class.new(Base)` make a class, not an object. `check_edit` pairs the members across a line shift and never reports the class itself. Example: every test of [`anonymous_class_test.rs`](../crates/code-kb-core/tests/anonymous_class_test.rs) (Java, Kotlin, Scala, TypeScript, TSX, JavaScript, JSX, Vue, F#, Ruby, and PHP), and `a_call_in_a_class_or_anonymous_object_reaches_a_default_method_of_its_interface` (Java and Kotlin). | [`anonymous_class_test.rs`](../crates/code-kb-core/tests/anonymous_class_test.rs) |
| F# `open` | julie writes an F# `open Make` as an import row with the form `open` and the source `Make`, and parents a module function to its module, so no name rule ties a bare call `make ()` in another file to `Make.make`. The open binds no receiver of its own (File-path imports above); it brings the members of the module into the scope of the file. A bare call in a file that opens the module that holds the function is `proven` with the basis `import`, another definition of that name in a module the file does not open is excluded, and the `blast_radius` walk follows the call (the walk from an object expression member reaches the test of its creator). A source with a namespace (`open App.Make`) matches the module by its last segment. Examples: `a_bare_fsharp_call_in_a_file_that_opens_the_module_is_proven_by_that_open` and the F# case of `blast_radius_walks_from_an_anonymous_class_member_to_the_symbol_that_creates_it`. | [`reference_report_test.rs`](../crates/code-kb-core/tests/reference_report_test.rs), [`anonymous_class_test.rs`](../crates/code-kb-core/tests/anonymous_class_test.rs) |
| R superassignment | Julie 3.10.0 writes `name <<- value` and `value ->> name` in a function as a `variable_ref` identifier with `assignment` metadata, a write site. When no enclosing function binds the name, it also writes a top-level row for the global that the function creates (`assignment: "<<-"` or `"->>"`, and `"assign"` for `assign("x", v, envir = .GlobalEnv)`). Such a row is the global's definition only when no top-level R row of that name lacks this metadata (`counter <- 0`) and no such row comes earlier by path and line; otherwise it is a write to that global, not a definition: lookup, search, skeletons, and the name lookup of the other tools leave it out, the callers report counts its line as a site of the definition, a same-file definition never hides the definition behind it, and a call that julie ties to it is not excluded. A superassignment to a local of an enclosing function is a site of that local. Examples: `an_r_superassignment_to_a_global_defined_at_the_top_level_is_a_site_not_a_definition`, `the_first_r_superassignment_of_a_global_defines_it_and_later_ones_write_it`, and `an_r_superassignment_to_a_local_of_an_enclosing_function_is_a_site_of_that_local`. | [`reference_report_test.rs`](../crates/code-kb-core/tests/reference_report_test.rs) |
| Method values in `blast_radius` | A method read as a value without a call in another file (`return [app.handle_error]`, `return a.Handle`, `AddressOf app.Handle`, `App::handle`, `&App::handle`) is an impacted symbol of a file target, and the walk goes on from that reader to its tests; a caller of a method read that the walk listed deeper moves to depth 1 and leads the walk to its test. Julie 3.10.0 writes the read as a `member_access` identifier in Python, TypeScript, JavaScript, C#, Go, Swift, Dart, Scala, Lua, VB.NET, F#, and GDScript, as a `type_usage` identifier in Rust, and as a `variable_ref` identifier in C++. It writes the reference as a call in Java (`app::handle`), Kotlin (`app::handle`), PHP (`$app->handle(...)`), and Ruby (`app.method(:handle)`), so the walk follows it as a call there. Examples: `a_file_target_lists_a_reader_of_its_method_in_another_file_and_the_test_of_that_reader` (Python, TypeScript, and C# forms), `a_file_target_lists_the_reader_of_its_method_value_in_every_language_with_one`, and `a_caller_the_report_moves_up_to_depth_one_leads_the_walk_to_its_test` (Python, TypeScript, and C# forms). | [`blast_radius_test.rs`](../crates/code-kb-core/tests/blast_radius_test.rs) |
| Overloads | julie writes a call of an overloaded function, method, or constructor as a pending call by name, with no tie to one overload. code-kb ties it from the facts of its call identifier ([argument counts](argument-counts.md#overloads)): the count, the argument types, Kotlin and Scala argument names, and Swift labels, in Java, Kotlin, Scala, C#, C++, Swift, and VB.NET. julie 3.10.0 writes a Java and Scala `new T(…)`, a C++ `Box b(1)`, `Box d{2}`, and `new Box(…)`, and a VB.NET `New T(…)` as a `call` with these facts, so a construction binds a constructor; a C++ construction line is a call site of its class and counts in `Constructions`. A call that binds only other overloads is `excluded` in the callers report, adds no caller to the overload in the `blast_radius` walk, and binds another overload in `check_edit`. A call that the facts cannot decide (a null type, a subclass or `Object` argument, a generic parameter, a conversion such as a C++ `short` to `int`, a Kotlin, C#, or Swift value that can be null or optional where julie writes its type without the marker, a C# `dynamic` argument, which binds at run time, a VB.NET `Object` argument when no overload takes `Object` there, a VB.NET named argument, a qualified and a simple type name, a simple name of two project types, a type parameter that has the name of a project type, a simple name that a nested type can take through an enclosing or base type or an import, a C# or VB.NET name that two lookup levels can hold, a Scala name in a file with a wildcard import inside a body, or a simple name of a project and a library type that the imports, package, or namespaces in the index do not tell apart) keeps every overload it fits, so the walk lists it for each of them; when the walk found callers of a target with overloads, the report adds no call row. A value that can be a hidden nullable binds the exact overload or one that takes the nullable value, and every other overload stays excluded; a literal, a C# `new` object, a Swift construction of a project type that no failable initializer of its own, of a superclass, or of a conformed protocol can build, and a name declared with a plain type are no hidden nullable. A Scala exact overload that needs a default loses to an overload that applies without one. A call on the line of its caller's definition gets the same check. A Swift argument with no label and no type can be a trailing closure and keeps the labeled closure parameters. Examples: `a_java_call_whose_argument_types_bind_another_overload_is_excluded`, `a_kotlin_call_binds_by_types_and_named_arguments_and_keeps_overloads_that_take_a_null`, `a_scala_call_binds_by_exact_types_and_names_and_keeps_conversions_undecided`, `a_csharp_call_binds_only_by_exact_types`, `a_csharp_nullable_value_that_julie_writes_without_its_marker_keeps_the_overloads_that_take_it`, `a_csharp_call_keeps_overloads_that_annotations_nulls_subtypes_params_dynamic_or_twins_leave_open`, `a_csharp_call_whose_argument_count_only_another_overload_takes_stays_excluded`, `a_swift_optional_that_julie_writes_without_its_marker_keeps_the_overload_that_takes_it`, `a_vbnet_object_argument_binds_the_object_overload_and_binds_late_only_without_one`, `a_csharp_overload_that_cannot_take_the_hidden_nullable_value_stays_excluded`, `a_qualified_and_a_simple_name_of_one_type_never_bind_the_overload_with_a_default`, `a_simple_name_of_two_project_types_binds_only_the_type_its_imports_name`, `a_simple_name_that_two_project_types_share_keeps_the_overloads_in_cpp_and_swift`, `a_call_on_the_line_of_its_callers_definition_gets_the_overload_check`, `a_java_varargs_call_keeps_the_widening_overload_and_excludes_what_no_conversion_reaches`, `a_simple_name_that_reaches_a_library_type_never_names_the_project_type_or_another_one`, `a_scala_exact_overload_that_needs_a_default_loses_to_one_that_applies_without_it`, `a_scala_name_that_a_wildcard_import_and_the_package_both_reach_stays_unknown`, `a_literal_a_new_object_or_a_plain_declared_value_is_no_hidden_nullable`, `a_kotlin_basis_names_a_nullable_overload_with_its_marker`, `a_type_parameter_with_the_name_of_a_project_type_never_names_that_type`, `a_csharp_using_inside_a_namespace_block_is_a_lookup_level_of_its_own`, `a_vbnet_file_import_is_looked_up_before_the_project_imports`, `a_scala_name_is_looked_up_through_chained_package_clauses_innermost_first`, `a_scala_wildcard_import_inside_a_body_leaves_an_opened_name_unknown`, `a_swift_construction_is_optional_through_an_inherited_or_protocol_failable_init`, `a_nested_type_leaves_a_simple_name_unknown_only_where_a_simple_name_reaches_it`, `a_cpp_call_binds_by_exact_types_and_keeps_promotions_and_unknown_types`, `a_cpp_construction_binds_the_constructor_its_argument_types_select`, `a_swift_call_binds_by_labels_first_then_types_and_keeps_a_trailing_closure`, `a_vbnet_call_binds_by_types_and_keeps_named_arguments_and_unknown_types`, `an_overload_lists_only_the_callers_whose_arguments_can_bind_it` (walk, all seven), `a_cpp_swift_or_vbnet_call_bound_to_another_overload_is_no_site_of_a_changed_overload` (`check_edit`), `an_override_keeps_a_call_through_its_base_that_uses_the_base_default`, `java_and_scala_new_expressions_stay_constructions_and_constructor_sites`. | [`overload_binding_test.rs`](../crates/code-kb-core/tests/overload_binding_test.rs) |

These rows describe the cases with dedicated assertions. An unlisted
language/construct pairing is untested here, not semantically N/A. The base
matrix's N/A labels apply only to the selected fixture when its format has no
declaration or caller to exercise.

Julie reports an F# curried function such as `let add x y = x + y` with the
body text as its signature and `x`/`y` as parameter-role children. A partially
applied use such as `let addOne = add 1` has no extracted `arg_count`. The
argument suite covers tupled methods and constructors, but these curried calls
do not support a strict invalid-arity claim; edit-check advice remains likely
and advisory. Callback
invocation contracts are also untested: indexed callable-value dependencies
remain advisory and do not prove that a changed invocation is invalid.

### CSS custom functions

Custom functions are global across the stylesheets that a page loads. Julie
writes a `calls` relationship for a call whose file declares the function, and a
pending call for one whose file does not. code-kb reads these facts as they are:

- A call of a function in its own file is `proven` (`same file`).
- A call of a function that another stylesheet declares is `likely` (`name
  only`) when one stylesheet declares it, and `unresolved` when two or more do,
  because the order in which the page loads them decides. A CSS custom function
  is the one CSS row that counts as another definition of a site.
- Names compare after julie decodes their escapes, and a name with U+2000 (EN
  QUAD) is kept whole. The text scan of the callers report looks for the decoded
  name, so it does not count a line that writes the name with an escape.
- A call shows its `arg_count`, but no count excludes a site: julie writes no
  parameter rows for a custom function.
- Julie limits: an `@function` with a `returns` clause has no symbol, and a call
  outside every rule has no caller, so it is no site.

Examples: `a_css_call_reaches_a_function_declared_in_another_stylesheet`,
`a_css_call_that_two_other_stylesheets_can_satisfy_is_unresolved`,
`a_result_call_with_a_longer_unicode_name_reaches_only_that_function`, and
`an_updated_stylesheet_moves_a_call_to_the_renamed_function` in
[`css_custom_function_test.rs`](../crates/code-kb-core/tests/css_custom_function_test.rs),
and `css_custom_function_calls_reach_their_functions_in_this_and_other_stylesheets`
in [`language_conformance_test.rs`](../crates/code-kb-core/tests/language_conformance_test.rs).

## Consumer gaps recorded from the initial fixture run

These are baseline reproductions from the same source files used by the
conformance test. The test asserts the expected behavior and reports every
consumer gap it reaches; it does not preserve the broken response as an
expected result.

| Fixture | Expected API result | Initial observed result |
| --- | --- | --- |
| `erlang/sample.erl` | Skeleton includes `anchor_erlang/1(Value)` at line 3 and `caller_erlang/0()` at line 4. | Skeleton contained only `-module(conformance);` although both functions were extracted, lookupable, and body-readable. |
| `gdscript/sample.gd` | Skeleton includes `func anchor_gdscript(value: int) -> int:` at line 2 and `func caller_gdscript() -> int:` at line 4. | Skeleton contained only `extends Node` although both methods were extracted, lookupable, and body-readable. |
| `html/sample.html` | Caller report for `anchor_html` includes `caller_html` from the resolved `calls` relationship on line 3. | The relationship exists, but the caller report returned zero sites and counted the source occurrences as text only. |
| `html/sample.html` | Edit check for renaming `anchor_html` reports the unchanged `caller_html` call as proven or likely. | The extracted `ShapeChange` had no proven or likely sites for `caller_html`. |
| `css/sample.css` | Caller report and impact for `--accent-color` include `.button` from the `references` relationship on line 2, columns 21–35. The skeleton includes the nested custom-property row. | Julie emitted the property and relationship, but the callers report returned zero sites; the skeleton omitted the property row. |
| `css/sample.css` | Lookup shows `--anchor_css` and `--caller_css` as functions; caller context, references, and impact connect `--caller_css` to `--anchor_css`. | Julie's rows were named `@function --anchor_css()` and `@function --caller_css()`, both `namespace`; the call identifier `--anchor_css` had no relationship. |
| `css/sample.css` | Edit check for renaming public custom property `--accent-color` includes its `.button` use; edit check for renaming selector `.button` reports the changed named definition. | The initial selector rename returned no `ShapeChange` for `.button`; the conformance test keeps this as an applicable named-definition check. |
| `css/sample.css` | Calls from `--caller_unicode_css` and `--caller_escaped_css` resolve to their respective custom functions. | Julie 3.9.1 emitted call identifier names `--` and `name_css`, not the declared names, so it produced no matching relationships. Julie 3.10.0 writes the decoded declared names and the `calls` relationships, and the calls resolve. |

The CSS custom-function source is:

```css
@function --anchor_css() { result: 41; }
@function --caller_css() { result: --anchor_css(); }
@function --名_css() { result: 42; }
@function --escaped\ name_css() { result: 43; }
@function --caller_unicode_css() { result: --名_css(); }
@function --caller_escaped_css() { result: --escaped\ name_css(); }
```

Julie 3.10.0 names these declarations and calls by their decoded names, so
code-kb reads them as they are. Earlier code-kb versions repaired the Julie
3.9.1 rows with an adapter; the version guard rebuilds every index that another
Julie version wrote, so the adapter is gone.

The baseline rows remain here as regression history. Current status is
determined by the conformance test and the implementation at the pinned
revision; a recorded baseline is not evidence that the gap remains open.

Assertions are in `crates/code-kb-core/tests/language_conformance_test.rs`:
`real_extractor_fixtures_cover_navigation_slices_references_impact_and_refresh`
covers all 42 IDs and refreshes, while
`css_custom_function_calls_reach_their_functions_in_this_and_other_stylesheets`
checks same-file, `result:`, and cross-stylesheet calls across reference,
context, and impact.

## Calls with no static callee

A call through a subscript (`environ["werkzeug.debug.preserve_context"](ctx)`,
`handlers[key](x)`) or through a call result (`environ.get("x")(ctx)`) has no
callee name. The index cannot know the target, so `find_references` callees and
`get_symbol_context` list no row for it, also with `include_external`. The
facts that julie 3.10.0 writes for such a call:

| Language | Facts for `handlers[key](x)` |
| --- | --- |
| Python, JavaScript, TypeScript, Lua, PHP, C#, Kotlin, Swift, Dart, Elixir | No call identifier and no call relationship. The read of `handlers` stays a variable reference where the language records reads. |
| Rust | A call identifier named with the whole callee text (`handlers[key]`), which matches no symbol. No call relationship. |
| Ruby | `handlers[key].call(x)` is a call of the method `call`; `handlers[key].(x)` writes nothing. |
| Go | A call of `handlers`. The grammar reads `m[k](x)` and an explicit instantiation `F[T](x)` the same way. When `handlers` is a parameter or a local, the callers report excludes the site, and the callee row has no definition. |
| C, C++ | No call relationship and no pending call (contract marker `c-cpp-subscript-callee-v1`). julie 3.9.1 wrote a call of `handlers`, so in C a function with the container's name became a false callee and `blast_radius` listed the caller as impacted. |

## Module names in search ranking

Search credits 0.5 to a query word that names the row's module and that no
other field of the row holds (`path` in `--explain`). The module is the name
that code uses for the row. `module_names` in `queries.rs` takes it from a
julie fact where julie writes one, and from the language's file
convention otherwise. A namespace or package that wraps whole files credits
nothing, because code names the type in it and a broad folder credit made the
search evaluations worse. The regressions are in
[`search_corpus_test.rs`](../crates/code-kb-core/tests/search_corpus_test.rs).

| Language | Module name | Source | Regression |
| --- | --- | --- | --- |
| Rust | `src/lib.rs`, `src/main.rs`: the `name` of `[lib]` (lib only) or `[package]` in the `Cargo.toml` beside `src`, else the package folder. Another `lib.rs` or `main.rs` takes its folder (`src/bin/tool/main.rs` is `tool`). `mod.rs` takes its folder. A row in an inline `mod` (not a test module) also takes that `mod`. | Fact: the TOML `name` row under the `package` or `lib` table, and the `namespace` row of a `mod`. | `a_rust_crate_root_takes_the_name_of_its_crate` |
| Go | The package clause, and the file stem. `package main` takes the folder, the command's name. | Fact: the top-level `module` row with the signature `package blogsvc`. | `a_go_file_takes_the_name_of_its_package_clause` |
| Lua | `init.lua` takes its folder (`require("blog")`). | Convention. | `a_lua_init_file_takes_the_name_of_its_folder` |
| Python | `__init__.py`, `__init__.pyi`, and `__main__.py` take their folder. | Convention. | `python_swift_zig_and_scala_entry_files_take_the_name_of_their_package` |
| JavaScript, TypeScript, JSX, TSX, Vue | `index.*` and a Deno `mod.ts` take their folder. A row in a TypeScript or TSX `namespace` also takes the namespace. | Convention, and the `namespace` row. | `a_member_of_a_module_takes_the_name_of_that_module` |
| Swift | A file in the folder of a SwiftPM target takes the target's name and keeps its stem; `main.swift` takes only the target. The deepest target folder wins. A target without `path:` lives in `Sources/<name>`, or in the first of `Source`, `src`, and `srcs` that holds an indexed file (`Tests` comes first for a test target), as SwiftPM picks it. Without a manifest, `main.swift` takes its folder and other files keep their stem. | Fact: `swiftpm.target.v1` (`name`, `effective_path`, `path_origin`) of `Package.swift` or `Package@swift-<version>.swift`. Convention without one. | `a_swift_file_takes_the_name_of_the_package_target_that_holds_it`, `python_swift_zig_and_scala_entry_files_take_the_name_of_their_package` |
| Zig | The root source file of a `build.zig` module takes the module's name (`b.addModule("blogz", …)`); with no module, the root file of an artifact other than a test takes the artifact's name (`b.addExecutable(.{ .name = "tool", … })`). The path is relative to the folder of `build.zig`. Only the root file takes it: code reaches the other files through `@import("file.zig")`, so they keep their stem. Without a fact, `src/root.zig` and `src/main.zig` take the package folder; elsewhere their folder. | Fact: `zig.build_module.v1` and `zig.build_artifact.v1` (`module_name`, `artifact_name`, `artifact_kind`, `root_source_file`). Convention without one. | `a_zig_root_source_file_takes_the_name_that_build_zig_gives_it`, `python_swift_zig_and_scala_entry_files_take_the_name_of_their_package` |
| Scala | `package.scala` takes its folder, and a row of a package object takes the object. A `package a.b` clause credits nothing. | Convention, and the `namespace` row with the signature `package object feed`. | `python_swift_zig_and_scala_entry_files_take_the_name_of_their_package` |
| Elixir, Ruby, F#, Erlang | The file stem, and the last segment of the module that the row is a direct member of (`Post` for `MyApp.Blog.Post`, `Inner` for an F# `module Inner =`). | Fact: the `module` row. An Erlang `-module` equals the stem. | `a_member_of_a_module_takes_the_name_of_that_module` |
| QML `qmldir` | The last segment of the `module` line. | Fact: the `module` row. | `a_qmldir_row_takes_the_name_of_its_module_line` |
| C#, VB.NET, F# namespaces, PHP, Java, Kotlin, C++ | The file stem (the type name by convention). The namespace or package credits nothing. A VB.NET `Module` is a `class` row, so its members take the owner credit instead. | Not applicable: the construct wraps whole files. | `a_namespace_or_package_that_wraps_whole_files_credits_nothing` |
| Dart | The file stem (`lib/<name>.dart` is the package's library by convention), and the last segment of the file's library name: `library blog.posts;` gives `posts`, and a part with `part of blog.posts;` takes the same. An unnamed `library;` and a `part of 'posts.dart';` add nothing. | Fact: the top-level `namespace` row of type `library`, and the import row of type `part_of`. | `a_dart_library_directive_names_the_module_of_its_file_and_its_parts` |
| C, Bash, PowerShell, R, GDScript, QML files, SQL, and the data, markup, and document languages | The file stem; an `index.*` page takes its folder. | Convention. | Unit test `each_language_names_the_module_of_its_entry_files` |

Gaps: julie writes no `build.zig` fact for a computed name or path or for a
module passed through a variable, and no SwiftPM folder for a computed `path:`;
such a file keeps the convention. code-kb does not read a Cargo `[[bin]]` name
or a Rust `#[path]` attribute; such a file keeps its stem or folder. A test path, a path
through a `fixtures`, `vendor`, `vendored`, or `third_party` folder, and a row
of a Rust test module earn no module credit.

## Public surface (`public_only`)

`file_skeleton` with `public_only` (CLI `skeleton --public-only`) reads julie's
`symbols.visibility`. It hides a row whose visibility is `private`, `protected`,
or `fileprivate`, and every row below it, and says how many rows of the full
skeleton it hid (`// Public surface: N private rows hidden.`). It keeps `public`,
`open`, `internal`, and a row with no visibility fact. A folder outline names
only the top-level definitions it keeps and counts the others per file
(`[function open, 2 private]`).

`internal` stays because code outside the file can name it: Rust `pub(crate)`,
`pub(super)`, and `pub(in path)`, a Java member with no modifier (package
private), and C#, VB.NET (`Friend`), Kotlin, F#, and Swift `internal`. The rule
for each language is julie's:

| Languages | Hidden rows |
| --- | --- |
| Rust | No `pub` modifier, or `pub(self)`. Trait members take the trait's visibility, trait-impl members are public, enum variants take the enum's. |
| Python | A name that starts with `_` and is not a dunder name. |
| JavaScript, TypeScript, TSX, JSX, Vue | A top-level name that an ES module does not export; a JavaScript class member named `#x` or `_x`; a TypeScript member with a `private` or `protected` modifier. A member with no modifier is public. |
| Go | A name that starts with a lower-case letter. |
| Java, C#, VB.NET, Kotlin, Scala, Swift, F#, PHP, C++, Razor | A `private`, `protected`, or Swift `fileprivate` modifier, or the language's default for a member with no modifier (C# and Razor members are private). |
| Dart, GDScript, Lua, R | Dart, GDScript, and Lua names that start with `_`, a Lua `local`, and an R name that starts with `.` or a roxygen `@keywords internal`. |
| C | A `static` declaration. |
| Ruby, Elixir, Erlang, Zig, Bash, PowerShell | Ruby `private` and `protected` sections, Elixir `defp`, an Erlang function no `-export` names, a Zig declaration without `pub` or `export`, a nested Bash function or a Bash variable without `export`, and a PowerShell `private:` function, a variable without `global:` scope, a `hidden` class member, or a function that a module manifest does not export. |
| JSON, YAML, TOML, Markdown, and other data and document languages | None: julie records no visibility, so every row stays. |

`data_fills_test.rs` checks Rust, Python, TypeScript, and a Rust folder outline
with real extraction.

## Routes and configuration keys in `lookup_symbol`

A `lookup_symbol` query that holds `/`, `.`, `{`, or `:` (and is not a member
listing that ends in `.` or `::`) also reads `structural_facts` of the `route`
and `config` families of `CATEGORY_ALIASES`:

- A route matches when its `effective_route_template`, `route_template`, or
  `normalized_route_template` has the query's shape (`{id}`, `<int:id>`, `:id`,
  and `*` are one parameter each, case and a trailing `/` do not count) or ends
  with it. A verb before the path (`GET /users/{id}`) must equal the route's verb
  when the route has one. A row prints as
  ``route `GET /users/<int:user_id>` (app.py:6) -> show_user``: the template as
  the source spells it, and the handler from `view_target`, `handler`,
  `handler_name`, or `controller_action`, or the decorated function of a
  decorator, annotation, or attribute route.
- A configuration key matches when its dotted path is the query or ends with
  `.` and the query, case-insensitively. YAML and TOML give `key_path`; JSON gives
  the object `path` and the `key`. A row prints as
  ``config `mcp_servers.code-kb.command` (config.toml:2)``, and the name row of
  the same key at the same line is left out.

Exact matches come first. The rows follow the `path` filter, hide test paths
unless `is_test` is true, and follow a `kind` of `route` or `config`; any other
`kind` hides them. CLI `lookup --json` adds them as `facts`, and `facts_found` when
`limit` cut them. A qualified query that names several definitions and a route or
key lists those definitions as name rows instead of the `Ambiguous symbol` error.
A plain word adds no
row, so the ranked search does not change.

## Read and write sites

julie 3.11.0 writes `access` (`write`, `read_write`, or `read`) on variable-reference and
member-access identifiers; calls and type uses carry none. The callers report of a field,
property, variable, constant, attribute, or enum member lists writes first in each label and
counts them on the `Sites:` line; `get_symbol_context` and `check_edit` use the same order
(CLAUDE.md, Callers report; `docs/edit-check.md`, Read and write sites).

| Capability | Languages | Not applicable | Known gaps |
| --- | --- | --- | --- |
| Read and write sites | Rust, C, C++, Go, Zig, TypeScript, TSX, JavaScript, JSX, HTML, Vue, Python, Java, C#, VB.NET, PHP, Ruby, Swift, Kotlin, Scala, Dart, Elixir, F#, Lua, QML, R, Bash, PowerShell, GDScript, Razor, SQL (julie `identifier_metadata`: `identifiers.access`) | CSS, XML, `go.mod`, `go.sum`, `qmldir`, regex, Markdown, JSON, TOML, YAML | A plain assignment that julie records as a declaration has no identifier, so it is no write site: a Python `global` assignment (`LIMIT = LIMIT + 1` shows only the read), a Bash or PowerShell top-level assignment, and a first Ruby `@ivar =`. A Razor `total = total + 1;` in an `@{ }` block shows only the read. A Java `total++` is a `write`, not a `read_write`. julie writes no variable-reference identifier for Erlang, so an Erlang variable has no site and no access. |

Real-extraction regressions: `crates/code-kb-core/tests/access_split_test.rs` (a field with a
write, a compound write, a line that writes and reads, and a read in another file, in Python,
TypeScript, Java, C#, Go, and Rust; a method target keeps its old report; paging and
`get_symbol_context`), `edit_check_fields_test.rs` (a removed Go field lists its writes first),
and `cli_test.rs` (`refs --json`). A probe of Kotlin, Ruby, PHP, Swift, C, C++, Scala, Dart, Lua,
JavaScript, Zig, GDScript, VB.NET, Bash, PowerShell, R, Elixir, F#, HTML, Vue, QML, Razor, and SQL
found the fact on member and variable writes and reads, with the gaps above; an Erlang and an XML
sample have no such identifier.

## Languages with no reference sites

julie's `language_capability_gaps` table records an `exception` for
`identifiers` or `pending_relationships` in JSON, TOML, Markdown, `go.mod`,
`go.sum`, `qmldir`, and regex. When the target of `find_references` (callers) or
`blast_radius` is in such a language, or a file, folder, or diff target holds
files of one, the answer prints one line under its header:
`Coverage: the index records no reference sites in json files (julie: identifiers exception), so this answer lists no site inside them.`
JSON adds `coverage_gap` with the languages and capabilities. An index with no
capability table prints no line.

## SQL argument contracts

SQL navigation and caller fixtures pass, but strict argument checks remain an
applicable gap. Julie 3.10.0 marks function parameter variables with
`isParameter=true`, while procedure parsing can emit error-recovery rows. It
does not identify the database dialect. A reusable dialect and parameter
contract is needed before code-kb can apply a database's defaults, modes, and
overload rules without guessing. CSS custom functions have no parameter rows, so a call's `arg_count` supports no
argument check.

## Cross-language consumers and test scope

The controlled pilot exposed consumer errors that the language inventory alone did not catch. Same-named Go/C#/TypeScript/Java/Rust methods could contaminate impact and context output. The shared call policy now retains same-language candidates for every indexed ID and preserves the existing JS, JVM, .NET, and C-family interoperation groups. Name-only identifiers and pending type uses keep their narrower rules, including directional QML-to-C++ matching. Compatibility permits a candidate; owner, receiver, import, or scope evidence must still establish the edge.

`cross_language_graph_test.rs` uses real extraction for the reported collisions, file-seeded impact, context dependencies/tests, and fallback behavior. Some JVM/.NET/C-family policy controls remap an existing extracted call row inside a rolled-back transaction because the fixture call was absent from extraction. These consumer controls do not establish end-to-end extractor interoperation coverage.

Broader runner discovery currently recognizes compatible Cargo, Go module, npm test-script (not the `npm init` placeholder that prints `no test specified` and exits 1), Maven/Gradle (a Gradle build runs through the nearest `gradlew`, or `gradlew.bat` on Windows, at or above its folder: `cd app && ../gradlew test`; a project of a multi-project build runs its own task from the settings folder, `./gradlew :app:test`, and has no command when the settings file cannot name it with certainty; a module of a Maven multi-module build runs from its reactor root, `mvn package -pl app -am`, through `./mvnw` when that folder has one, and has no command when the `<modules>` chain cannot be read with certainty), pytest, and .NET test configurations. It supports the relevant script/JVM/.NET file variants, requires Rust package evidence for scoped files, and stops at an unconfigured nearer package. Simultaneous runner families or build tools, missing configuration, unknown extensions, and conflicting reported scopes use the manual-suite fallback. sbt (`sbt test`, or `sbt core/test` from the build root for a project that `build.sbt` defines in a folder) joins the JVM family; other runner ecosystems have no broader command yet, so their answers say `Run the full test suite.`

Targeted test commands (`test_commands.rs`, rules in [`reach-sections.md`](reach-sections.md)) cover Python, Rust, Go, JavaScript, TypeScript, TSX, JSX, Java, Kotlin (JUnit methods, and Kotest labels through Gradle), Scala (JUnit, ScalaTest, and MUnit through sbt), with a Gradle project of a multi-project build run by its own task (`./gradlew :app:test --tests 'Class.name'`; Groovy and Kotlin settings files; Groovy test files have no extractor), a module of a Maven multi-module build run from its reactor root (`mvn package -pl app -am -Dtest=pkg.Class#name -Dsurefire.failIfNoSpecifiedTests=false`), and an sbt project in a folder run from its build root by its id (`sbt 'core/testOnly *Class'`), C#, F#, VB.NET, Ruby (RSpec, Rails, Rake `TestTask`, test-unit), Swift, Dart (`dart test`, `flutter test`), C++ (GoogleTest through a configured CTest build), C (Unity through Ceedling; CMocka, Check, and other C tests through the CTest test of their executable), Zig (`zig test`, or `zig build test` with a `test-filter` option), QML (Qt Quick Test through `qmltestrunner`), PHP (PHPUnit), Elixir (`mix test`), Erlang (rebar3 EUnit and Common Test), Lua (busted), R (testthat), PowerShell (Pester), Bash (bats), and GDScript (GUT, and gdUnit4 by suite). Each needs the runner's marker file, and the nearest marker of a language bounds the search. The real-extraction regressions are in [`test_command_languages_test.rs`](../crates/code-kb-core/tests/test_command_languages_test.rs). At the pinned extractor, julie flags the test symbols of all of these languages (`is_test`), including Zig `test "name"`, doctest, and unnamed blocks, Qt Quick Test `test_*` functions of a `TestCase`, gdUnit4 `test_*` methods, Kotest, MUnit, and test-unit labels, and C tests in a file that includes `unity.h`, a function that `RUN_TEST`, `cmocka_unit_test*`, or `tcase_add_*` registers, and a Check `START_TEST` block; Unity `setUp` and `tearDown` and Check checked and unchecked fixtures get the setup and teardown roles. `blast_radius` and `get_symbol_context` list such tests (`a_c_test_that_a_framework_registers_outside_a_test_path_reaches_the_function_it_calls` in [`blast_radius_test.rs`](../crates/code-kb-core/tests/blast_radius_test.rs)), and a `test_mode` function with no framework include or registration stays an impacted symbol. It names a GoogleTest `TEST(Suite, Name)` as `Suite.Name`, names a ScalaTest, MUnit, Kotest, test-unit, RSpec, Dart, busted, testthat, Pester, ExUnit, and bats test by its label, flags a Kotest `context` or `describe` as a test container that holds its tests, gives an F# test its module as parent, and writes an F# name with spaces between double backticks. Two extractor gaps remain: julie records no container for a test-unit `sub_test_case` (its tests hang on the outer class, which `--name` does not need), and it names a Scala label with an escaped quote (`test("adds \"three\"")`) by the escapes alone (`\"\"`), so such an MUnit test runs its whole class. A gdUnit4 command runs the whole suite, because gdUnit4's command line selects suites, not test cases. A QML test whose `TestCase` has no literal `name` has no command, because Qt Quick Test then runs no selected function. `check_edit` lists a test without a command by its place and says why the list may be incomplete.

The [pilot report](reviews/2026-10-26-agent-comparison.md) separates source correctness, strict grading, tool adoption, and cost. Its eight used cases are regression data, not all-language agent-performance evidence. Related-type binding has separate real-extractor regressions for lexical owners, relative and aliased imports, Java namespaces, and qualified Go imports tied to the nearest indexed module. Python imports bind the class of the module they name (`.ctx`, `..ctx`, and `pkg.sub.ctx` at any folder that holds `pkg/sub/ctx.py`), Rust `use` paths bind the type of the module that `crate::`, `self::`, `super::`, a package's crate name (`my_core::`, the folder `my-core/src`), or a sibling module names, and both follow a file that imports the name again (`from .ctx import X` in `__init__.py`, `pub use models::Symbol;`), up to four steps. C and C++ bind the types of the headers that the includes reach, up to four steps and 64 files: a quoted include from the includer's folder, else at any folder that holds its path, and an angle-bracket include only at such a folder. A type inside an `extern "C"` block counts as top-level. C# sees its own namespace, then each namespace around it, then the namespaces of the file's usings and of every `global using`; Razor sees the `@using` lines of the file and of each `_Imports.razor` in its folder and the folders above it. The parts of one C# partial class are one owner. A unique owner is required; unsupported module provenance (`std`, external crates and packages, an alias `using`, an MSBuild `<Using>` item, the implicit namespace of a Razor file) and ambiguous names remain unresolved. Context examines at most 4096 type facts and deduplicates by owner ID. Typed receiver chains now walk exact indexed field/property owners and inheritance through the shared proof. A chain starts at one of three roots: a typed value in the caller's scope; the caller's class for `self`, `this`, or `cls` (Python `self.service.send()`); or the type that the caller's scope names (`Outer.Inner.build()` in Python, Java, and C#, proven as `qualified path`). Each later name steps through a typed field, property, or constant (`Holder.INSTANCE`, C# `static readonly Registry Default`), a unique nested type, or an enum constant without a body to its enum (`Color.RED` in Java, Kotlin, Python, Swift, Scala, Dart, Rust, C#, VB.NET, and PHP). A chain does not exclude a target in a part of its owner that the index does not link: a Kotlin companion object, a Java enum-constant body, a C# or VB.NET partial part, a reopened Ruby class, a Scala companion, a Swift or Kotlin extension, or a C# extension method. Such a site stays unresolved. A chain whose first name binds neither a value nor a type (`app.Outer.Inner.build()`) keeps the name-path rules. A chain that stops at an untyped member stays unproven. The 25 real-extractor regressions cover Go, Java, C#, imported JavaScript/TypeScript bases, decoys, ambiguity, generic declarations, removed targets, and impact agreement. Report evidence is bounded by chunk, owner, edge, and depth limits; incomplete ancestry stays uncertain. Full integration verification is recorded in the pilot report.

Go block-local shadowing exposes a remaining extractor-fact gap. A receiver parameter and an inner-block local can share the same enclosing-method ID; use identifiers do not name the chosen declaration or block extent. Source-line recency cannot establish visibility after the block ends. Receiver-chain analysis must leave that candidate set unproven until binding or scope facts distinguish it. This is missing coverage, not a language exclusion.

A Go composite-literal result call such as `(&Handler{}).Handle()` can also lack a bound receiver and relationship edge. A nearby type-usage identifier does not establish the called method. The chain regression retains that site as unresolved beside a competing owner; an explicitly typed variable supplies the positive test-reach control.

The final Linux gate at `5f998c4` passes all 42 language IDs and 1,889 workspace tests. Receiver/impact regression fixtures include plain→typed→plain transitions across graph depths. Shape probes preserve legacy qualified/import matching; malformed or uncertain facts retain full proof. Related-type owner queries reuse one local statement within the bounded context operation. The pilot report records query costs separately from the original agent outcomes and records Windows verification.

The Windows NTFS gate at `f355247` also passes all 42 language IDs and 1,865 Rust tests. Platform counts and declared plugin skips are retained in the verification record. These fixture results establish tested cases, not complete grammar or agent-task performance for every language.

### Test selection evidence on Julie 3.16

The 42-language inventory includes Python as the only consumer of sibling
`.pyi` declarations. For a top-level function, a directly imported runtime
definition can account for its matching stub. A package alias also needs a
single wildcard re-export and a literal `__all__` that includes the function.
A same-name function in a sibling module does not override that package export.
A second export, a write to the list or an ambiguous binding prevents this proof. Nested declarations,
nonstandard import roots and stub-only modules have no new proof.

For inline calls, the report checks Python calls on directly imported classes
and Go composite literals with an indexed owner. A qualified Go literal needs
a unique import in the same module. Nested expressions, indirect factories
and equivalent constructs in other languages have no new coverage.
A local Go value can use a qualified composite literal when its type fact matches the import.
An indexed write to a Python or Go local before the call can make the receiver uncertain.
Julie 3.16.0 marks a Python `__new__` that returns the same allocated local on every return.
It accepts a direct allocation through `object` or `super`. This is a source check.
It cannot predict a runtime replacement of a base allocator or a metaclass.
Go package functions use the same module and import checks as qualified literals. Calls across module boundaries get no new proof.

Python field calls can use one same-file base, a class field with a declared
type and a factory with the same return type and a matching construction.
The caller must construct the imported root. Multiple bases, custom initializers,
field overrides and more complex factory bodies get no new proof.

For a Python attribute change, removal or rename, the selector checks the previous
declaration and the same getter read in both revisions. It follows a direct
`self` read on a top-level class. Writes and unused additions give no proof.

For JavaScript, JSX, TypeScript and TSX the research extractor records a
direct table lookup by parameter and simple literal arguments. The selector
compares a changed property with its previous value. It needs a proven
dispatch call and the matching argument. Julie 3.15 releases lack these facts.
Julie 3.16.0 checks top-level constant objects with unique plain keys.
It compares identifier and function values, including arrow functions.
The table must fit in 16 KiB and have at most 200 entries.
TypeScript and TSX recognize direct destructured imports from a literal CommonJS module.
For JavaScript and TypeScript, an indexed import of `test` from `node:test` can supply the focused runner.
The nearest package must be valid and have no conflicting runner or test script.
A plain Node command cannot run JSX or TSX tests. Use a configured runner that supports them.
Dynamic keys, indirect tables and equivalent constructs in other languages
have no new proof. Runner configuration remains a separate requirement.
