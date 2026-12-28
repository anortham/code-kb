# Callers report

Part of the core invariants in `AGENTS.md`.

- Callers report: `find_references` for callers (CLI `refs`) comes from `reference_report` in
  `reference_report.rs`. It lists every indexed site of the name (pending calls, relationships,
  and identifiers; never an import row or a definition line, and a definition line includes its
  decorators, while a member read on the line that defines another symbol of the name, `cli =
  app.cli`, stays a site) and gives each site one label and a basis: `proven` (index evidence ties the site to
  the target: same file, qualified path, receiver type, class chain, import, enclosing scope, same
  package, builds the class), `likely` (only the name ties them, and no other definition can reach
  the site), `unresolved` (another definition can reach the site, and the index cannot choose), or
  `excluded` (evidence ties the site to another definition, to an unindexed import, to another
  type, or to another language). A site counts only the other definitions it can reach, and the
  target's own overloads never count. A row of a document language is no definition, except a CSS
  custom function, which every loaded stylesheet can call. A site never reaches a definition in a
  language that the shared call rule keeps apart from its own (a Java call counts a Kotlin method,
  never a TypeScript or C# one). A call never reaches a Go, Java, or Rust field, property,
  variable, or constant, except a Java record component, a Go field or variable with no written
  type, a qualified type, or a func type (written, or a project `type X func`, alias, or generic
  form), and a Rust static, constant, or variable of a function type (written, or a project type
  alias of one). A Java field, variable, or parameter never hides a method from a call, so it
  never excludes the call. A member access never reaches a JavaScript function, variable, or constant that
  is not exported, not in a class, not a local, and not used as a member or placed in an object
  literal (`{ render }`) in its own file. An `unresolved` basis `N definitions` counts the target
  and the definitions that can reach the site. The other definitions of the name
  are checked nearest first, at most 12; the answer counts the ones it did not check. The checks
  of one report stop after 3 s, and the target's own checks stop after half of that, nearest
  sites first. A site left unchecked is `likely` when no other definition can reach it and
  `unresolved` otherwise, with the basis `not checked within the time limit`, and the answer
  counts those sites. A whole-word text scan with a 3 s budget sorts every line of the name into a site, a
  definition, an import, or text only. A definition runs from its first decorator line to the line
  before its body in Python, Ruby, Lua, F#, and VB.NET, where julie starts a body at its first
  statement, and to the first line of its body elsewhere. When no line before the body holds the
  name (`@route` then `def index(): return 1`), the span keeps the first body line. An import row that julie names by its
  full path (Kotlin `import a.b.boxIfPrimitive`) counts for its last segment. Counts are always
  complete, `limit` caps only the listed rows, and CLI `--json` prints the whole report. Callees
  keep the plain list.
  Read and write sites: julie 3.11.0 writes `access` (`write`, `read_write`, or `read`) on
  variable-reference and member-access identifiers; pending calls, relationships, and other
  identifiers carry none. A site takes the access of its identifier rows, and a merged row that
  holds a write and a read is `read_write`; an `excluded` row of the line, which another
  definition holds (`a.x = b.x` for `A.x`), adds its access only to an `excluded` site. When the target is a field, property, variable,
  constant, attribute, or enum member and a site has an access, each label lists writes, then
  read-writes, then reads, then sites with no access (`split_by_access` in `reference_report.rs`,
  before paging); a site shows `; write`, `; read-write`, or `; read` after its basis and argument
  count; the `Sites:` line ends with ` · writes N, read-writes M, reads K, unclassified U`; and CLI
  `--json` adds `access` on each such site and `access_counts`. Labels, bases, and counts do not
  change, and any other target, or one with no access fact, prints no access. A declaration that
  julie records as a symbol (a Python `global` assignment, a Bash or PowerShell top-level
  assignment, a first Ruby `@ivar =`) has no identifier, so it is no write site;
  `docs/language-support.md` (Read and write sites) lists the languages.
  Proof rules: a package import proves a site only when it reaches no other top-level definition
  of the name (`import * as z from "zod"` reaches every `boolean` in the package, so `z.boolean()`
  is unresolved). A module receiver never proves a class member, and a Python receiver chain that
  names a module of the project (`flask.json` after `import flask`, or `json` after `from flask
  import json`) reaches none, so a method of that name is no other definition of the site. A
  C# type or constructor is no other definition of a bare C# use unless its namespace is the
  global one, holds the use, or is opened by a `using` of the use's file or by a `global using`,
  and a bare C# use of a top-level type is excluded on the same terms when no `using Name = …;`
  alias names it: ``namespace `App.Utilities` is not open here``. A bare C# use of a target that
  julie kept from an `#if !X` branch (`preprocessorIf`) is `unresolved` when the use's file always
  opens a namespace that another file opens under `#if X`, since the file builds against the
  namespace that defines the name where `X` holds: ``ConcurrentDictionary` is defined only without
  `HAVE_CONCURRENT`, and this file always opens `System.Collections.Concurrent`, which other files
  open with it``. A file that opens it under `#if X` keeps the use, which a build without `X`
  needs. `check_edit` reads the condition of a removed target from its base scan. A `.csproj`, `.props`, or
  `.targets` file with an MSBuild `<Using …/>` item opens every namespace, since the index does
  not see it. In C#, Java, Kotlin, Scala, Swift, Dart, Rust, Go, C++, C, and VB.NET a place that names a
  type (a base type, `new X()`, a written type, or the type of a C# member) never names a field,
  constant, variable, property, parameter, or enum member, so none of them is its other
  definition or excludes it. A
  Python absolute import proves
  only a file whose top package (the outermost folder with `__init__.py`), or a plain folder
  above it, is the first segment of the import (`import json` does not reach `src/flask/json/`),
  so a receiver bound by an absolute import that reaches no project file (`_json.dumps()` after
  `import json as _json`) is excluded: ``receiver `_json` is imported from `json` ``. An import
  source that names a project file or folder by its path is no outside import, even when its
  first name is `std`, `core`, or `alloc`: Zig `@import("core/math.zig")` and `@import("root")`,
  Lua `require("core.utils")` (`core/utils.lua` or `core/utils/init.lua`), QML `import
  "core" as Core`, Dart `import '…' as s`, and GDScript `preload("res://…")`; a source written
  from the importer's folder (`../lib/widget.zig`) never is. `reference_report/loaded_files.rs`
  resolves the `source` and `form` that julie writes for C, C++, CSS, Bash, PowerShell, R, Ruby,
  F#, Dart, PHP, and GDScript as each language reads the path, and a path built from runtime state
  (`$DIR/env.sh`, a PowerShell module name) proves nothing. A row that only loads a file or opens
  its names (`#include`, Bash `source`, Ruby `require`, PHP `require`, F# `open`, a Java star
  import) binds no receiver. An F# `open Make` still brings the members of module `Make` into the
  file's scope: a bare call there of a function of that module is proven (`import`), and the walk
  follows it. A Dart import prefix reaches only the libraries it names and what
  they export; a GDScript `preload` constant reaches its file's class and that class's bases; an
  R `pkg::f()` reaches only the `R` folder of the project package `pkg`, else it is outside. A bare
  Bash, PowerShell, R, PHP, or Ruby call of a top-level function that a file the caller's file
  loads defines is proven (`import`), and another top-level definition is excluded (``the file
  loads `greet` from `sh/lib/common.sh` ``), only when every load resolves and nothing else loads
  the caller's file. A bare Dart call sees its own library and its parts first, then what its
  imports without a prefix bring in; a conditional import or a Dart method of that name decides
  nothing. In C and C++ an included header's declaration is proven, the definition in
  the source file with that header's stem is likely, and a `static` definition in a file that is
  not included is excluded. A C or C++ site sees only its own file, the headers it includes
  (directly or through other headers), and the files that include its file and what they include
  (`reference_report/include_reach.rs`); a source file that no file includes is a root, and one
  that a file includes (a template `.cpp`, a unity build) is not. A definition in a header
  outside those files is never proven, never the definition a site `resolves to`, and no other
  definition of the site; when every definition of the target is outside them, the site is
  excluded: ``this file includes `binary_reader` from `include/nlohmann/detail/input/binary_reader.hpp`,
  not from `tests/abi/include/nlohmann/json_v3_10_5.hpp` `` or ``this file does not include `x.hpp` ``.
  The rule leaves a site alone when an include does not resolve or matches more than 8 indexed
  files, a header on the way has no indexed includer, the walk passes 16 steps, 2048 files, or
  512 includers, or runs out of its time limit, or a file holds an include that julie did not
  record (`#include CONFIG_H`, `#import`, `#include_next`); and it leaves alone a function or
  variable in a source file (linking), a definition that a bodiless declaration of the same kind
  and name in reach can complete, and a type that a file in reach names by its tag (`struct S;`,
  `class S *p`). The `blast_radius` walk drops a step that the rule rules out, and a C or C++ call
  qualified only by project namespaces (`detail::input_adapter()`) steps to a top-level function
  or type, since julie records no namespace that a macro opens, unless every such call of the
  caller names a namespace that defines the name in a file the caller sees (`util::helper()`).
  `docs/language-support.md` (File-path imports)
  has every rule. A Java
  receiver imported from a package that no project folder holds (`Assert.assertEquals()` after
  `import org.junit.Assert;`) is excluded the same way; julie's `source` names only the package,
  so the package is the segments of the line before the first capitalized one.
  A JavaScript or TypeScript read of the name that only scope ties to the target is likely,
  because julie does not record callback parameters. A bare name never reaches a JavaScript
  method assigned to a property (`req.accepts = function`) or an object-literal method, which
  julie records with no owner, and an import never reaches either one, so `z.array()` does not
  reach `{ array() {…} }` beside `export function array`. A call that julie links to its own
  caller is not proof, because julie links a call inside a method to that method by name alone. A
  call through `super`, `base`, or Kotlin `super<X>` reaches an ancestor of the caller's class,
  never that class. Java and Kotlin link `super.f()` in an override to the override; when the
  call's identifier has such a receiver, the report drops a link into the caller's class or an
  enclosing class and judges the call by its receiver, so the nearest ancestor that defines the
  name proves it (`class chain`). A target whose owners are no ancestor of the caller's class is
  excluded: ``receiver `super` reaches only the ancestors of `Sub` ``. A subclass write to an
  inherited attribute (`self.debug = …`) is a site, not a definition, and does not hide the base
  class's definition in a class chain. An ordinary Python class-body annotation without a value
  is not a runtime binding, so it cannot exclude another provider; without receiver proof, the
  site stays likely or unresolved. Dataclass and TypedDict annotated fields retain their existing
  member semantics. A C# extension method counts the type of its `this`
  parameter as an owner, so a receiver of that type does not exclude a call. A Go receiver type is read
  without its pointer and type parameters, and through a project alias (`type Local = geom.Point`,
  up to four hops) to the type it names. A package name (`geom.Point`) is dropped when it can name
  an owner's package: an import of the site's file with that name whose path ends in the owner's
  folder or package name, or, with no such import, that folder or package name itself. So a
  receiver of the owner, of an alias of it, or of a type that embeds it does not exclude a call,
  and `bytes.Buffer` still excludes a project `Buffer`. In every other language a qualified receiver
  type (`app: flask.Flask`, C# `P.Sub`, C++ `p::Sub`) is read by its last name, so a subclass of the
  owner does not exclude a call of an inherited method, unless an import binds the first name to a
  module outside the project (`requests.Sub`). A receiver declared
  with a type that can hold a value of any type never excludes a site (the basis ``receiver `k`
  has type `any` `` is not given): TypeScript `any`, `unknown`, and `object` (a check narrows the
  variable before the call), Python `Any` and `object`, and C# `dynamic`. A Python `Any` counts
  when written through its module (`typing.Any`, `typing_extensions.Any`, `t.Any` after `import
  typing as t`) or imported under another name (`from typing import Any as AnyT`); a project
  TypeScript alias of `any`, `unknown`, or `object` (`type Anything = any`, followed through four
  aliases) counts as that type. A C# `object`, a Java `Object`, and a Kotlin `Any` keep excluding.
  A receiver declared with a type parameter never excludes a site either, since the parameter
  stands for any type that fits its bound: a type parameter of the caller, of a function that
  encloses it, or of a class or interface that encloses it (Java `<T extends Greeter>`, C#
  `ViaT<T>(T x) where T : IGreeter`, TypeScript `<T extends …>` on a function, method, class, or
  interface, Kotlin and Rust `<T>`, C++ `template<typename T>`, VB.NET `(Of T)`), and a Python `TypeVar`. The lists are read from the
  signatures, from julie's `typeParameters` of a TypeScript function, and, for a TypeScript class
  or interface, from the first 600 bytes of its source.
  julie names a test call after its label (`test("strictObject", …)`); such a label is not a
  definition, and when the target is a label every site is excluded: ``res` is a test label,
  which code never names``. A function defined inside a Python, Rust, Kotlin, C#, Swift, Dart,
  F#, or Scala function, or in the initializer of a property, field, or variable, a class, struct, enum,
  interface, trait, union, or type alias defined inside a Python, Rust, Kotlin, Swift, Scala,
  Java, C++, C, Go, or Zig function, method, or constructor, and a TypeScript, TSX, or Vue
  interface or type alias defined inside a function, is local to it, so a site outside that
  function is excluded:
  ``read` is local to `test_session_cookie_setting``; such a function or type is no other
  definition of a site outside that function either. A member of an anonymous class is never
  local to the function that creates the object, since a caller reaches it through that object.
  julie names the class around a value as the caller of a call in its initializer; the call
  still binds to a function that the initializer defines (`enclosing scope`). A Java member
  access, written without
  parentheses, never reaches a method, because julie writes a method reference (`parser::next`)
  as a call: ``a member access reads a field, not the method `length` ``. A bare Java
  call is excluded with the basis ``name` is imported from `java.lang.Math`` when its file has
  `import static C.name`, no definition of the name is in the caller's file, and C and the
  caller's class chain own none. When C names the target's class file (`p.util.Checks` for
  `p/util/Checks.java`) and the caller's file defines no method of that name, the import proves
  the call, also for a removed target in `check_edit`. A bare site that a
  nearer definition shadows cites the definition nearest above it in its scope, because julie
  does not record block scopes, or in JavaScript and TypeScript the callback, loop, or catch
  parameter that binds the name when it is nearer: `line N binds the name as a callback
  parameter, loop variable, or catch parameter`. A pending call takes the line of a call
  identifier only inside its caller. A receiver that names an object (`z.coerce.boolean()`) ties the call to a member of
  that object only when the qualifier's import (`z`) reaches the object's file. julie records no
  receiver for a call or a member access on a call result (`single().getAsInt()`,
  `load_app().cli`) or on a string literal, so a call or a member access whose name follows a `.`
  after a call result, an index result, or a closing quote, one on a line that starts with `.`
  (`    .readonly()`), and one that starts the line below such a `.` are never bare: scope, class
  chain, and julie's same-file link neither prove nor exclude them, so a module-level variable of
  the name in the file (`cli = FlaskGroup()`) does not exclude `load_app().cli`. When such a receiver is a call result, an index result, or a string literal (on the line,
  or at the end of the line above a line that starts with `.`), or a `const` of the caller's scope
  or file whose nearest declaration above the call holds a call or a `new` object (`const schema =
  z.object({…})`), and it loads no module (`require(…)`, `import(…)`), the call never reaches a top-level JavaScript or TypeScript function, variable, or
  constant that no object holds: one never written as `object.name` in its file and never placed
  in an object literal there or in a file that imports the name. Such a target excludes the site
  (``a call on a call result never reaches the top-level `refine` ``, or `a member access on a call
  result …` for a member read such as `safeParse(x).error`), and such a definition is no
  other definition of it. A JavaScript call whose receiver names the top-level object that the target is assigned
  on in its file (`res.redirect()` for `res.redirect = function`) is `likely` with the basis
  ``receiver `res` names the object `redirect` is assigned on`` when no other definition is
  assigned on an object of that name. A member of a variable or constant that a function,
  method, or constructor holds, or of a property of its object literal (`var res = { send() {…} }`
  or `var ctx = { res: { send() {…} } }` in a test), has an owner that only that callable names:
  a receiver or qualifier outside it that names the owner never proves the site for that member
  (`qualified path`), so the member excludes no site there. It still counts as another
  definition of a site it can reach by name, since a local object can be returned or passed on.
  JavaScript and TypeScript imports go through the resolver in `reference_report/js_modules.rs`. It
  follows `export … from`, `export * from`, and namespace re-exports to a relative file (any
  script extension or an `index` file; a JavaScript importer tries the JavaScript extensions
  first, so it takes the compiled `.js` twin of a `.ts` file) or to a workspace package by its `package.json`
  `exports`, `module`, `main`, and `types`, scripts before declaration files, and it takes the
  next candidate when a walk reaches nothing. `require()` follows the `require` condition and
  `main`, never `module`; an ES import follows the `import` condition, `module`, and `main`. A
  package with no entry for the importer falls back to its `index` file. `types` comes after the
  scripts and never counts as a second script; a package that still names two scripts proves
  nothing. `exports.name = …` and `module.exports.name = …` count as exports. A destructured
  dynamic import (`const { f } = await import('./m')`), which julie stores as a local variable,
  is a binding, not a definition: the resolver follows its module like an ES import, and its
  line counts as an import. The nearest
  `tsconfig.json` or `jsconfig.json` (`paths`, `baseUrl`, and relative `extends`, one or a list;
  `${configDir}` is the folder of that config) decides before the workspace packages. A `paths`
  key whose targets do not exist on disk falls through, as in TypeScript; a target on disk that
  is not indexed leaves the module unknown, and so does a workspace package when the config
  cannot be read. A declaration file
  and the script with its stem in the same folder are one module. The resolver proves a site when
  every definition it reaches is the target, gives `unresolved` when it reaches the target and
  others, and excludes the site when it reaches only others. An import it cannot follow (an
  alias, an unindexed file) takes the import rules above. A `node:` source, a bare Node builtin
  (`fs/promises`), and a package whose last segment names no project folder or file are outside
  the project: the site is excluded, and no import claim proves a project definition. A test
  label (`describe('mix', …)`) never hides an import. A bare JavaScript or TypeScript type use (`output<T>`) is hidden by a type, interface,
  or enum of that name in an enclosing function, and never by a value of that name (the `const`
  half of an interface and a `const` with one name). A Rust read of a value never names a module
  (`mod git;`): such a module is no shadow and no other definition of the site, and as the target
  it excludes the site with ``git` is a module, which a read of a value never names`. julie records no symbol for a callback
  parameter, a `for … of` or `for … in` variable, or a `catch` parameter, so
  `reference_report/js_bindings.rs` reads them from the source: when one of them between the
  start of the caller and the site has the name, an `import`, `same file`, `enclosing scope`, or
  `qualified path` proof becomes `likely` and names that line. When that binding's body is a
  block that holds a bare site (`catch (e) { … }`, `(e) => { … }`, `function (e) { … }`,
  `for (const e of list) { … }`), the site reads the binding and is excluded with the basis
  `line N binds the name as a callback parameter, loop variable, or catch parameter`; an
  expression body (`(e) => e()`) and a loop body without braces keep the rule above.
  julie 3.11.0 writes a catch parameter as a `write` identifier; that row is the binding
  itself and is excluded with the same basis.
  A JavaScript or TypeScript object shorthand (`{ name }`) can read a local parameter or
  variable and write a member at the same token. In supported return, initializer, and
  constructor expressions, a selected field, property, or interface method stays unresolved
  when only the local binding would exclude it. Its owner must be an indexed code type; a
  concrete class method keeps the ordinary rules. Stronger exclusions still apply, the local
  value keeps its own reference, and the candidate adds no impact edge.
  Reach sections: `reach_sections` in `reference_report/sections.rs` adds up to six sections
  after the sites are labeled: `Overrides`, `Overrides of`, `Constructions`, `Variant uses`,
  `Registrations`, and `Tests that call or use it`, where each test has a run command from
  `test_commands.rs` or no command when no runner can run it alone. They print after the site
  groups and before the text-only lines, each only when it has rows. They never change a site's
  label or basis or a count, so the reach gate scores the same labels. `limit` caps the listed
  rows of a section. CLI `--json` adds the arrays `overrides`, `overridden`, `constructions`,
  `variant_uses`, `registrations`, and `tests`, and leaves out an empty one. A section reads
  indexed rows and opens source only for the files it needs. Every rule of each section, its
  known limits, and the run-command forms are in `docs/reach-sections.md`; change that file
  with the code.
  Argument counts: julie 3.8.0 writes `arg_count` on call identifiers (and `arg_spread` for a
  spread or splat). A site shows `; N args` after its basis, and `--json` adds `arg_count`.
  `reference_report/arity.rs` excludes a `likely` or `unresolved` call only when the language
  has a supported strict argument rule and its count fits no definition of the target
  (never JavaScript, never a spread): ``3 args; `render` takes 1-2``. A `proven` site never
  changes. The range comes from the parameter rows checked against the signature, counts a
  method's receiver where a call can pass it, and joins the ranges of the same-named methods of
  every base type, so a call through a base reaches an override. Every rule and every shape with
  no range are in `docs/argument-counts.md`; change that file with the code.
  Overloads: `reference_report/overloads.rs` ties a call of a target with overloads (same name,
  owner, kind, and file) to the overloads its call identifier's facts allow, in Java, Kotlin,
  Scala, C#, C++, Swift, and VB.NET: each overload's own count range (a method's widened by the
  methods of its name in the base types), Kotlin and Scala `arg_names`, Swift `arg_labels`, and
  `arg_types`. A type rules an overload out only by a certain Java, Kotlin, or Scala rule (`int`
  never fills `String`); an overload whose parameter types name the argument types binds alone,
  except that a Scala one that needs a default loses to an overload that applies without one.
  Two written types are compared by the type they name (`type_names.rs`): `App.Box` and `Box`
  can name one type, and in Java, Kotlin, Scala, C#, and VB.NET a simple name is read by the
  scope rules of the language through the imports, package, namespaces, and build project that
  the index records, as a project type, a library type (`library_types.rs`), or unknown. Where
  julie writes a Kotlin, C#, or Swift nullable value without its marker, the call binds the
  exact overload or one that takes that value, unless the argument's source shows a value that
  cannot be null (`plain_values.rs`: a literal, a C# `new` object, a name declared with a plain
  type). A C# `dynamic` argument binds at run time; a VB.NET `Object` argument binds an
  `Object` overload. A Swift argument
  with no label and no type can be a trailing closure, so it can fill a labeled parameter that
  can take a closure. A site of any label whose call binds only other overloads is `excluded`:
  ``arguments `(String)` bind only `run(String)` ``, and that basis wins over another exclusion
  of the same line. A call that fits no overload, or that the facts cannot decide, keeps every
  overload it fits. The rules are in `docs/argument-counts.md` ("Overloads").
