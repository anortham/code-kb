# code-kb Agent Guidelines

## Sync Contract

`AGENTS.md` and `CLAUDE.md` must stay byte-for-byte equivalent except for
future tool-specific sections that are explicitly labeled. When one changes,
update the other in the same commit.

## Spending Authority

Approved project work includes model evaluation and other necessary spending.
Do not require separate budget/spending approval, financial dispatch caps, or
approval receipts in project tools or workflows. Historical approval metadata
records past activity; it is never a current execution prerequisite.

## Product Boundary

`code-kb` is an agent-facing code-intelligence engine and Model Context Protocol
(MCP) server designed to give AI coding agents progressive disclosure, semantic
symbol search, and surgical context slicing with minimal token consumption.

- Backed by AST facts extracted by `julie-extractors` (SQLite schema v9).
- SQLite in WAL mode is the query engine; `code-kb` holds no repository data in RAM.
- All MCP tools have an exact 1:1 CLI command for direct terminal verification. The CLI also
  has `outline`, `search`, `facts`, and `stats`, which have no MCP tool.
- Non-goals: Do not add web dashboards, GPU embedding runtimes, daemon watchers
  outside the 1:1 MCP session, or workspace registries.

## Language Support

- Every language reported by the pinned `julie-extract languages --json` is in
  scope, including programming, markup, configuration, and data languages.
- Build common behavior on Julie's extracted facts. Language-specific rules
  must reflect actual semantic differences, not a preferred language or corpus.
- Check each capability in every language where its construct applies. A
  missing extractor fact or consumer implementation is a coverage gap, not a
  reason to mark that language out of scope. Mark a capability not applicable
  only when the language does not have the relevant construct.
- Add real-extraction regression cases for affected languages, including valid
  code that must remain accepted. Keep `docs/language-support.md` current when
  changing a capability or the extractor pin.
- Report missing coverage explicitly. A partial or unsupported check must not
  claim that an edit is safe or that there are no callers or tests.
- Shared names do not establish cross-language edges. Apply the shared call
  compatibility rules and the narrower rules for name-only type/member facts.
  Compatibility permits further matching; it does not prove a reference.
- Bind related types and receiver fields through lexical scope, indexed imports,
  and exact owners. A shorter path or matching field name cannot choose a type.
  Missing or ambiguous evidence must remain unproven.
- Keep report evidence bounded by its existing chunks. Share receiver proof with
  graph queries without repeatedly expanding it inside the judge SQL; preserve
  unknown status and removed targets. See [the evidence boundary](docs/decisions/003-bounded-receiver-evidence.md).
- Broader test commands need compatible runner configuration for the reported
  scope. Respect nested package boundaries; never borrow an unrelated root runner.

## Build and Test

The build fails until the pinned `julie-extract` is in `.tools/`, so a fresh clone runs the
restore script first. CI runs the rest.

```bash
bash scripts/restore-julie-extract.sh   # Windows: pwsh scripts/restore-julie-extract.ps1
cargo build --release
cargo test --workspace --locked
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
node --test tests/plugin/*.test.cjs
```

---

## Core Invariants

These are the short rules. The full rules are in `docs/invariants/`. Read the linked file before
you change that area, and change the file with the code.

### 1. Required `project_root` on Every Tool
- Every MCP tool requires `project_root`. No MCP tool schema exposes `workspace`, `workspace_id`,
  `repo_path`, or `root_dir`. `workspace` and `root` are silent aliases that no schema or error names.
- Resolve the root once per call. Never hold it in server state or take it from MCP `initialize`.
- Refuse a filesystem root, the home directory, and a folder with no project marker or index.
  A refused call creates nothing.
- `path` and `file_path` stay inside `project_root` and never switch the project.
- A failed scan is an error that names the root, never empty results.
Read [docs/invariants/project-root.md](docs/invariants/project-root.md) before you change tool schemas, root resolution, path arguments, or index creation.

### 2. Zero In-Memory Heap Objects for Repositories
- Do not hydrate repository symbol graphs or file lists into RAM.
- Retained memory is about 25–40 MB, and about 50–60 MB after a large callers report. Measure a
  live `serve` process before and after any change that could raise it.
- The only unsafe code is `release_freed_memory`; the workspace lint is `unsafe_code = "deny"`.
- Run all symbol searches, skeletons, context slices, and reference lookups as indexed SQLite
  queries with `open_read_only`.
- Watch only directories that the scan's ignore rules accept. Use the same registration and
  recovery path for every language.
Read [docs/invariants/memory-and-index.md](docs/invariants/memory-and-index.md) before you change the watcher, the database schema, FTS, indexes, or parent linking.

### 3. Token-Dense Progressive Disclosure
- Always return the most compact representation that answers the query.
- Strip implementation bodies in `file_skeleton`.
- `OUTPUT_BUDGET_CHARS` in `formatters.rs` (32,000 characters) bounds skeletons and source in text
  answers. Text that is cut says what was left out and how to read it. CLI `--json` keeps the body.
Read [docs/invariants/output.md](docs/invariants/output.md) before you change skeleton, body, or context output, or the output budget.

### 4. Windows Compatibility
- Windows is a first-class target. Every release ships a Windows binary.
- Strip Windows verbatim prefixes (`\\?\C:\...`) using `dunce::simplified`.
- Contract relative paths and JSON outputs must use explicit forward slashes `/`,
  never platform-dependent separators.
- SQLite connections and file handles must be closed before file rename or deletion.
- Verify path identity using canonical paths and `dunce::simplified`, not by raw case-sensitive string matching.

### 5. Zero-Friction Tool Ergonomics
- Accept intuitive parameter aliases and give optional parameters safe defaults.
- A not-found answer names the bound workspace and says what to try next.
- Build behavior on Julie's facts for every language. When the index cannot choose, say so; do
  not report a guess as `proven`.
- `check_edit` (CLI `code-kb check`) lists changed symbol shapes and the sites the diff did not
  reach. `docs/edit-check.md` holds every rule, and `docs/reach-sections.md` holds the rules of
  the callers report sections.
- Editing and testing stay in the agent's terminal. `code-kb` only predicts which tests to run.
- Each repository or worktree keeps its index in `<root>/.code-kb/`, ignored by its own
  `.gitignore`. Telemetry is central in `~/.code-kb/telemetry.db`; harnesses must isolate it
  with `CODE_KB_TELEMETRY_DIR`.
- Hooks run from the native binary, with no other runtime.
Read [docs/invariants/tool-inputs-and-lookup.md](docs/invariants/tool-inputs-and-lookup.md) before you change parameters, miss recovery, `facts` categories, search ranking, or lookup.
Read [docs/invariants/reference-rules.md](docs/invariants/reference-rules.md) before you change which call or read sites bind to a symbol.
Read [docs/invariants/callers-report.md](docs/invariants/callers-report.md) before you change `find_references`, its labels, or its report sections.
Read [docs/invariants/tests-and-blast-radius.md](docs/invariants/tests-and-blast-radius.md) before you change paging, coverage lines, related tests, or `blast_radius`.
Read [docs/invariants/edit-check.md](docs/invariants/edit-check.md) before you change `check_edit` or the Stop hooks.
Read [docs/invariants/workspaces-and-hooks.md](docs/invariants/workspaces-and-hooks.md) before you change the index location, telemetry, or hooks.

### 6. Index Freshness
- A known reconciliation or watcher failure is an error for indexed reads, never a successful
  stale answer.
- Reconciliation preserves completed updates and the rows of unreadable files.
- Only the active root keeps a watcher, and a root never has two workers.
Read [docs/invariants/index-freshness.md](docs/invariants/index-freshness.md) before you change reconcile, watcher lifetime, root switching, or full scans.

### 7. Pinned Extractor & Bundled Distribution
- `scripts/julie-pins.json` pins the exact `julie-extract` version; the build fails on a mismatch.
- Never search the current directory for the extractor.
- Never leave the index missing during a rebuild, and never let an older extractor overwrite a
  newer index.
- No binaries are committed to git.
- Release by `docs/RELEASING.md`. A version bump reaches `main` only with its tag.
Read [docs/invariants/distribution.md](docs/invariants/distribution.md) before you change the extractor pin, rebuild guards, plugins, the launcher, or a release.

### 8. Dynamic MCP Discovery & Zero Ghost Compatibility
- MCP tools are a discovery surface, not a frozen API. Rename or sharpen a confusing tool cleanly;
  keep no dead alias for backward compatibility.
- Every tool sets `_meta["anthropic/alwaysLoad"]`.
Read [docs/invariants/mcp-discovery.md](docs/invariants/mcp-discovery.md) before you add, remove, or rename an MCP tool or change `tools/list`.
