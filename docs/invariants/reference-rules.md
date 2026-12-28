# Reference rules

Part of the core invariants in `AGENTS.md`.

- Reference rules: a pending call whose receiver names an import binding in the caller's file matches
  a target whose path holds that module as a directory or file name (`flask.Flask(...)` matches
  `src/flask/app.py`). A relative import source (`../core/util.js`) names one file, resolved from
  the caller's folder with any script extension or an `index` file, and a receiver bound by such an
  import matches a class or namespace member only in that file. A bare pending call never matches a definition in another file when the
  caller's file defines that name at module level or inside the caller; an import or re-export
  there does not count. A `self`, `this`, or `cls`
  call matches a method of any ancestor class or interface, through same-file and cross-file
  `extends` and `implements` rows (a Java `default` method, a Kotlin interface method with a
  body), and a `self`, `this`, or `cls` call also matches a member of the caller's own class or
  object literal. A base that a pending `extends` or `implements` row names counts unless a type of
  that name is closer to the subclass's file.
  A member access whose receiver names a type-like target groups to one row per
  file with an `occurrences` count. An identifier row is dropped when a relationship row already
  covers the same site. An import alias satisfies a pending receiver unless the import source
  starts with `Qt`. An `extends` row never resolves to its own component. A `type_usage` or `member_access` identifier matches a selected target only in the same language, except among JavaScript, TypeScript, TSX, JSX, and Vue, between Razor and C#, and from QML to C++. A name-only `type_usage` does not match a type when a type with the same name is nearer to the use: nested in an enclosing scope, or at the top level of the same file. The grouped rows of a type-like receiver follow the same language rule and leave out a file that defines its own type with that name. A caller that julie names as a generated lambda shows as `<lambda> in <enclosing symbol>`, an anonymous class shows as `<anonymous Task in make>` (invariant 2), and a site with no caller shows as `(no enclosing symbol)`. A handler row is
  labelled `handler` when the receiver names the owner and `handler (candidate)` otherwise. Test
  paths include `/autotests/` directories and file names that start with `tst_`. A Qt C++
  header's `property` and `event` rows come from the extractor's macro pre-pass and render like
  any other member; a skeleton `event` row whose signature does not spell `signal` or `event`
  carries `// event` before its line range. Rows from one caller to one name at the same path and
  line merge into one row; of rows with one label, a call row wins over a type use. A method call on a local variable matches a method of the class
  that the call assigned to it builds (`runner = app.test_cli_runner()`), or of an ancestor. A
  call builds the class it names, or the class in its callee's return type. A method call on a
  parameter named for a pytest fixture in the test's file or in a `conftest.py` in its
  folder or a folder above it matches the same way, through any call in that fixture. A local
  variable with that name does not borrow the fixture's type. Builders and their returned classes
  respect the importing module, and inherited methods use the nearest definition. A `self`
  call to a class attribute (`should_ignore_error: None = None`) is a callee of the caller.
  The callers of a constructor include the calls that build its class (`Flask()` calls
  `Flask.__init__`), and the `blast_radius` walk follows the same step. Rows it reaches only
  through that step sort after the other rows. A symbol in a test file that julie does not flag
  as a test or fixture counts as a test to run only when it is a member of a test class or its
  name reads like one (`test_run`, `RoutesTest`); an app factory such as `create_app` is an
  impacted symbol.
  A Rust path call (`crate::util::f()`, `my_crate::module::f()`) matches a top-level function when
  a leading `crate`, `self`, or `super` names the caller's own package or a leading crate name names
  the package folder (`-` read as `_`), and every other segment is a file stem or folder below that
  package's `src/`; a call rooted at `std`, `core`, or `alloc` never matches.
  For a use whose path is only module names, `reference_report/rust_modules.rs` then follows the
  path the way Rust does: `crate`, `self`, `super`, the `use` rows of the file and its inline
  modules, child files, `#[path]` attributes, glob imports, and the crates of the project. A path
  that leads to the target's file, or to a re-export of it, is proven (`qualified path`); one that
  leads to another file is excluded: ``relationships::extract` is in `src/css/relationships.rs` ``.
  A `use` inside a function binds only there, and a file in `tests/` is a crate of its own, no child
  module of the file beside it, unless a `mod` row declares it.
  A sibling module with the same name is no proof. When the module does not show the name (a macro
  can hold the `pub use`), the only definition below the module is proven and rules out no other;
  with none or several the path decides nothing. A method with no owner is no item of a module, and
  a path that ends in a type (`types::Html::infer()`) never reaches a free function.
  The `blast_radius` walk drops a step when every such call of the caller leads to another file.
  A `super` call matches a method of an ancestor, and a `self`, `this`, `cls`, or `super` call
  matches only the nearest class in the chain that defines the name.
  A receiver chain (`a.b.f()`) starts at one of three roots: a typed value in the caller's scope;
  the caller's class for `self`, `this`, or `cls` when that name has no type fact and the caller is
  a method, constructor, or property of the class; or the type that the caller's scope names
  (`Outer.Inner.build()`, proven as `qualified path`). Each later name is a member with one type
  fact (a field, property, variable, attribute, or constant), or, when no member has the name, one
  nested type, or an enum constant without a body, which steps to its enum where enum constants are
  values of the enum. A chain whose first name binds neither a value nor a type (a package or
  module, `app.Outer.Inner.build()`) keeps the name-path rules, and a chain that stops at a member
  with no type fact stays unproven. A chain does not exclude a target in a companion object, an
  enum-constant body, a partial or reopened part, or an extension of its owner.
  A bare call matches a class
  or function defined inside the caller, and a definition in an enclosing function, namespace,
  or module scope, where the nearest scope that defines or imports the name wins. In Java, C#, Kotlin, Swift, C++, Scala, Dart, Ruby,
  and VB.NET a bare call also matches a method of the caller's class chain, where the nearest
  class that defines the name wins, a method of another part of the caller's class in the same
  file (a C# partial class), and a type nested in an enclosing class. A bare Java call reaches
  nothing else but a static import (`import static C.name;` or `import static C.*;`), so a call
  of a method whose class is none of the caller's classes, the classes enclosing it, their
  ancestors, or a class it imports statically is excluded with the basis
  ``a bare call reaches only the classes of `Caller` and its static imports``. Static-import
  owners are considered together; competing owners keep a target call unresolved rather than
  choosing by import order. An ancestor that
  is not indexed does not change this, since a library class cannot extend a project class. An
  annotation element (`alternate = {…}`) is not a call, and julie records no supertype for an
  anonymous class (it hangs the methods on the field or method that builds it), so the rule
  excludes neither. A member-access identifier never matches a function
  nested in another function, a private module-level name of JavaScript, TypeScript, TSX, JSX,
  or Vue in another file, or any target when its receiver is a capitalized name that no indexed type, module,
  import, field, or property has (`Assert.Contains`); a QML signal handler is exempt. Callee rows
  come in source order. `find_references` for callers ends with one line that counts the files
  that import the target; a relative JavaScript or TypeScript import counts only when it resolves
  to the target's file, so an import of a mirror copy (`deno/lib/`) does not.
  Ordinary member-access identifiers targeting callable class members use the same receiver
  evidence as pending calls. A proven different receiver is omitted, including an imported base
  instance used to query a subclass override. Supported rows retain `member_access`; unresolved
  or conflicting evidence shows `member_access (candidate)` in text and JSON. Supported identifier
  rows precede candidates, with filtering before the limit. Candidate-only identifiers add no
  impact edges. Fields, properties, type usages, and QML handler rules keep their own behavior.
  julie writes no receiver for `super().x` or for Bash, CSS, HTML, Vue, and XML names. Such a
  member access is a candidate for a class method, is dropped for every other target, and is
  dropped from a documentation language. A relative Python import of a package (`from . import
  Flask`) matches any file under that package when a receiver's class is checked, and an import
  that comes before a same-named class in the same file does not hide that class.
