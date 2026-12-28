# Workspaces, telemetry, and hooks

Part of the core invariants in `AGENTS.md`.

- Continuous testing and editing stay in native agent terminal commands. `code-kb` predicts the
  targeted test targets to run before or after a change; filesystem changes automatically refresh indexed files.
- Self-cleaning workspaces: Every repository and git worktree maintains its own isolated database at
  `<root>/.code-kb/artifact.db`, and `code-kb` writes a `.gitignore` with `*` inside that directory, so no project `.gitignore` edit is needed. Deleting a repository directory or running `git worktree remove`
  automatically cleans up the AST index database with no orphaned external state. Durable tool
  telemetry and token efficiency history are preserved centrally at `~/.code-kb/telemetry.db`.
  `tool_telemetry` records the MCP client (`clientInfo.name` of `initialize`), and `hook_telemetry`
  records each Stop check: the event, the session ID, the diff hash, the sites listed, whether it blocked, and
  `followed` (the next Stop of that session after a block changed a line of a listed site).
- Cross-platform agent hooks: `code-kb hook [SessionStart|SubagentStart|PreInvocation]` outputs agent routing instructions
  directly from the native binary without external runtime dependencies (Node.js, bash, python), formatting JSON
  natively for Claude Code/Cursor (`SessionStart`), Copilot, and Antigravity (`PreInvocation` injectSteps).
  Antigravity runs `PreInvocation` before every model call and keeps each injected step in the conversation, so
  the hook injects only when `invocationNum` is 0 (the first model call of a user message) or absent.
  `code-kb hook SessionStart` also records the session base, and `code-kb hook [Stop|SubagentStop]` runs the
  edit check from the hook JSON on stdin (Edit check bullet above).

