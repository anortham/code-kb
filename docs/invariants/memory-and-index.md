# Memory, watcher, and index

Part of the core invariants in `AGENTS.md`.

### 2. Zero In-Memory Heap Objects for Repositories
- Do not hydrate repository symbol graphs or file lists into RAM.
- Retained memory is about 25–40 MB, and about 50–60 MB after a callers report of a common name in a large
  project. glibc keeps the pages it frees, so `release_freed_memory` in `mcp/server.rs` calls `malloc_trim(0)`
  after each tool call on Linux glibc. It is the only unsafe code; the workspace lint is `unsafe_code = "deny"`.
  Measure a live `serve` process before and after any change that could raise it.
- File watches cover only directories accepted by the scan's ignore rules. Prune excluded
  trees before registering nonrecursive watches. Windows and macOS are the exception: one
  recursive root watch (one `ReadDirectoryChangesW` handle and buffer, or one FSEvents stream
  path), and the debouncer callback drops each event whose folder the ignore rules exclude
  before it counts the batch. FSEvents watches each stream path recursively anyway, and notify 9
  refuses a stream with more paths than a twelfth of `RLIMIT_NOFILE`. No platform keeps a file
  ID cache. The watcher asks notify for `EventKindMask::CORE`, so a file read (inotify `OPEN`,
  `CLOSE_NOWRITE`) is no event and never fills a batch. notify is pinned to `=9.0.0-rc.7`;
  `crates/code-kb-core/src/debouncer/README.md` names the upstream source of the debouncer copy
  and its changes.
  One worker owns registration and index updates; its callback queue is bounded, and retained
  registration state contains directory paths and their file IDs only. A removal or a move
  away of a folder forgets its registration and the ones below it, and a registered path
  whose file ID changed is watched again. After lost events (a queue overflow, a rescan, or a
  watcher error), the next registration pass watches every registered folder again, or the
  recursive root again, because ext4 and XFS often give a folder made again the inode number of
  the old one, and notify drops a `ReadDirectoryChangesW` watch that it cannot rearm. So a folder
  deleted and made again is watched. A watcher error is also a failure that the next tool call
  reconciles. notify drops a `ReadDirectoryChangesW` watch after an unknown completion error with
  no event, so the worker checks each second that the backend still lists a recursive root watch;
  a missing watch is a failure, and the root is watched again. Reconciles after lost events
  start at least 1 s apart, and at least as far apart as the last one took, because a build in
  an ignored folder can overflow the `ReadDirectoryChangesW` buffer again and again.
  A removal does not register the other folders again. Reconcile after installing startup
  watches, directory moves, and changes to
  `.gitignore`, `.ignore`, `.julieignore`, `.code-kb-ignore`, or `.codekbignore`.
  Ordinary file changes and file renames stay incremental. A failed physical registration
  stays unhealthy until registration recovers; a database scan cannot acknowledge it.
  Use the same registration and recovery path for every supported language.
- All symbol searches, skeleton rendering, context slices, and reference lookups
  are executed as direct, indexed SQLite queries with `open_read_only`.
- The search index is two FTS5 tables over `symbols`: `symbols_fts` for words and `symbol_names_tri`
  for name substrings. `ensure_fts_index` migrates both in one transaction, guarded by the `fts_rule`
  marker; a failed migration is reported by the first tool call and retried on the next start. Their
  triggers find the locals of a changed symbol through `parent_symbol_id`, not through all
  variables of the file. An index with the older triggers gets the new ones on the next start,
  without a rebuild of the tables.
- Startup also creates `idx_type_facts_resolved_symbol` over `type_facts(resolved_type, symbol_id)`,
  `idx_pending_name_site` over `pending_relationships(target_terminal_name, path, start_line)`,
  `idx_symbols_import_path_name` over `symbols(path, name)` for rows with `kind = 'import'`, and
  `idx_identifiers_member_receiver` over the receiver of each `member_access` identifier.
  These bound receiver-type, duplicate-reference, import-binding, and member-read lookups. Existing indexes
  gain them without rebuilding FTS; SQLite maintains them during file updates.
- julie leaves `parent_symbol_id` empty on a Rust method whose `impl` block is in another file
  than its type, and names the type as `impl_type_name` in `metadata_json`. `link_impl_owners`
  in `db.rs` sets that parent to the type with that name nearest to the method's folder, and
  leaves it empty when two types are equally near. julie also leaves it empty on a Go method with a
  receiver and names the type as `receiver_type`; `link_impl_owners` sets that parent to the one type with
  that name in the method's folder (its package), without a pointer or type parameters. When the
  folder has two, it keeps the ones whose file has the method's `package` clause (an external
  `_test` package shares the folder), then the one in the method's own file, and leaves the parent
  empty when none or two remain (build-tag variants). It runs in `ensure_fts_index` and
  after every incremental `update` or `delete`, and reads the rows through the partial indexes
  `idx_symbols_unlinked_impl` and `idx_symbols_unlinked_go_method`. julie's `ON DELETE SET NULL`
  clears a link when it rewrites the type's file, and the next run links it again. A skeleton
  shows a method whose parent is in another file as a top-level row.

- julie names an anonymous class `anonymous_class_L<line>` (kind `class`, metadata
  `type: anonymous_class`): a Java `new T() { … }`, a Kotlin `object : T { … }`, a Scala
  `new T { … }`, a JavaScript-family class expression with no name, an F# object expression, a
  Ruby `Class.new`, `Struct.new`, or `Data.define` block, and a PHP `new class`.
  `normalize_extractor_facts` in `db.rs` runs `name_anonymous_classes` before `link_impl_owners`
  at the same points, and it renames such a class to the type it creates and the symbol that
  creates it, its parent (`<anonymous Task in make>`, `<anonymous in make>`, `<anonymous Task>`),
  read from the creation head that julie writes as its signature, so every answer shows that name,
  a member shows as `<anonymous Task in make>.run`, and a line shift does not rename it. Lookup
  lists such a class only by its whole name, ranked search leaves it out, `check_edit` counts
  only its members, and a member is never a test of its own: the test that holds the object is.

