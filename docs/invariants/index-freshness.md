# Index freshness

Part of the core invariants in `AGENTS.md`.

### 6. Index Freshness
- A debounced watcher refreshes filesystem changes, startup reconciles changes made while no server ran,
  and body and skeleton reads refresh their target file before answering.
- A known reconciliation or watcher failure is an error for indexed reads, never a successful stale
  answer. Reconciliation preserves completed updates and unreadable files' existing rows, but reports
  bounded failure details with the project root and a recovery action. A detail is cut at a space,
  so a path in it is whole or left out. A subdirectory that the walk may not read
  (`PermissionDenied`) is no failure: reconciliation and watch registration skip it with a warning,
  keep the index rows of its files, and watch it after its permission returns. A denied project
  root stays an error. MCP retries failed preparation
  or reconciliation on subsequent calls; a watcher failure clears only after successful reconciliation
  with no newer failure. A failed watcher start is also reported. The unreadable-index rebuild guard
  retains its no-automatic-retry rule below.
- Only the active root keeps a watcher; a root the server switched away from loses its watcher by
  the next call. When a call switches roots, the watcher and the offline
  reconcile restart for the new root. Dropping a watcher does not wait for its worker: the worker
  stops at its next check. A new watcher of the same root, an index rebuild, and `create_index`
  wait for it, so a root never has two workers and a rebuild never replaces an index that a
  stopped worker still scans or holds open.
- A full scan passes `HARD_EXCLUDED_DIRS` and `HARD_EXCLUDED_SUFFIXES` (`workspace.rs`) to julie
  as a temporary `--ignore-file`, so a reconcile never deletes what a scan wrote. julie's own list
  lacks `.miller`, `.agents`, and `.razorback`.
- A call waits up to 5 s for its root's index. If the index is not ready, the answer is
  `Indexing <root> started; call again in a few seconds.` The next call for that root checks again.
- Until upstream header updates preserve C++ language detection, a batch of changed `.h` files triggers a
  content-aware workspace scan that only re-extracts changed files.

