# Required `project_root`

Part of the core invariants in `AGENTS.md`.

### 1. Required `project_root` on Every Tool
**Every MCP tool requires `project_root`. No MCP tool
schema exposes `workspace`, `workspace_id`, `repo_path`, or `root_dir`.**

- `project_root` is the absolute path of the project or git worktree the agent works
  in. The schema description is: "Absolute path of the project or git worktree you work
  in. Change it when you move to another."
- **Why:**
  - The agent always knows where it works. In fresh sessions, the first code-kb call
    after the worktree step already passed an absolute worktree path.
  - MCP roots cannot carry the answer. Codex and Grok send no roots, Antigravity sends
    `[]`, and `grok -w` starts the server in the main checkout. MCP `2026-07-28`
    deprecates roots and says to pass directories in tool parameters.
  - A root held in server state goes stale (issue #3). A root in every call cannot go
    stale inside the server.
- **Resolution, once per call:**
  - A plain path or a `file://` URI is accepted. A relative value is an error.
  - A subfolder or a file inside the project resolves to the enclosing project. The walk
    up returns the nearest folder with `.git` or an existing `.code-kb/artifact.db`. When
    there is no such folder, the walk returns the nearest folder with a language marker
    (`Cargo.toml`, `package.json`, `go.mod`, `pyproject.toml`). When the folder it finds is
    the home directory or a filesystem root, the walk returns the nearest folder below it
    with a project marker. The walk stops at a folder with an excluded name, such as
    `target`, `node_modules`, or `.claude`, and does not look above it. So a path under such
    a folder resolves to the nearest folder with a marker up to that folder, or the server
    refuses the call.
  - The server refuses a filesystem root (`/`, `C:\`), the home directory, and a folder
    with no project marker (`.git`, `Cargo.toml`, `package.json`, `go.mod`,
    `pyproject.toml`) and no code-kb index. The error names the path and the reason.
    A refused call creates nothing.
  - `workspace` and `root` are silent aliases of `project_root`. They never appear in a
    schema or in an error message.
  - The server never takes the root from the MCP `initialize` request.
- **Path arguments:** `path` and `file_path` are relative to `project_root`, or absolute
  inside it. An absolute `path` or `file_path` outside `project_root` is an error that
  names both paths. A relative or absolute path inside a nested git worktree or submodule
  counts as outside `project_root`. The error names that nested root. Path arguments never switch
  the project.
- **Active index:** The server keeps one active index. A call for another root switches
  to that root's `<root>/.code-kb/artifact.db`. Each call names its own root, so a switch
  never changes the answer to a later call.
- **Startup pre-warm:** `code-kb serve --root <path>`, or the process directory when
  `--root` is absent, is the startup pre-warm root. The server prepares that project's
  index at start. `--root` is optional for every client, including GUI apps.
  Codex and Antigravity start the server in the plugin folder, so the launcher passes the
  filesystem root there, which the server refuses to index: an index in the plugin folder
  changes the plugin contents, and Codex then blocks the plugin's hooks.
  `--db <file>` pins the index file of the launch root only.
- **Automatic index creation:** A root with no `.code-kb/artifact.db` gets an index at
  startup or on the first call for it (`create_index`: a git worktree copies and
  reconciles its parent repository's index, anything else runs a full scan). Files
  changed while no server ran are reconciled at startup. A failed scan is an error that
  names the root, never empty results. CLI commands reconcile before answering.
- **Telemetry:** `workspace_root` records the call's resolved root. A refused call
  records the launch root.
- **CLI 1:1:** `project_root` maps to the global `--root` flag, which defaults to the
  current directory. The CLI refuses a home directory or a filesystem root the same way the
  tools do, and creates a missing index only for a root the tools accept. `code-kb scan`
  runs on any root you give it.
- **Enforcement:** The `tools/list` tests in `crates/code-kb-cli/tests/mcp_test.rs` and
  the invariant tests in `crates/code-kb-cli/tests/adversarial_m2_server_test.rs` and
  `crates/code-kb-cli/tests/adversarial_m3_server_test.rs` check every tool schema. A PR
  that adds a banned name to a schema, or drops `project_root` from `required`, fails CI.

