# AgentToolsManager

`AgentToolsManager` manages a shared `~/.agent-tools` tool surface for Claude Code,
Codex, Gemini, and Pi.

It standardizes the workflow used in this workspace:

- initialize an Agent surface from a source tree
- create whole-directory symlinks into `~/.claude`, `~/.codex`, `~/.gemini/config`, and `~/.pi/agent`
- share one global Markdown rules file across Claude Code, Codex, Gemini, and Pi
- disable and enable tools without deleting them
- import and sync unsynced MCP servers from client configurations
- inspect the setup from a terminal UI

## Quick Start

```bash
cargo run -- status
cargo run -- unify-rules
cargo run -- tui
```

Use a custom surface path:

```bash
cargo run -- --surface ~/.agent-tools status
```

Set `AGENT_TOOLS_HOME` only when the managed client home must be overridden.

Initialize a surface on another device:

```bash
cargo run -- init --source ~/Tools/ecc --surface ~/.agent-tools
cargo run -- link
```

## Commands

```bash
AgentToolsManager status
AgentToolsManager init --source ~/Tools/ecc
AgentToolsManager link
AgentToolsManager unify-rules
AgentToolsManager disable skills old-skill
AgentToolsManager enable skills old-skill
AgentToolsManager tui
```

Most commands support `--json` for scripting.

## Unified Global Rules

The managed source file is `~/.agent-tools/AGENTS.md`. The `unify-rules` command
creates or repairs these file symlinks:

- Claude Code: `~/.claude/CLAUDE.md`
- Codex: `~/.codex/AGENTS.md`
- Gemini: `~/.gemini/GEMINI.md`
- Pi: `~/.pi/agent/AGENTS.md`

On first use, existing rule content is imported when the shared file is still
at its generated default. Distinct files are merged into labeled sections.
The originals are then moved to
`~/.agent-tools/disabled/link-backups/<timestamp>/` before the symlinks are
created. The regular `link` command also includes these global rule links.

The TUI includes a `Rules` tab. When Claude, Codex, Gemini, and Pi contain different
global rule content, the TUI opens this tab automatically. Select a readable
client with Up/Down and press Enter or Space to make it the shared source.

## MCP Synchronization

Active MCP servers are defined in `mcp-servers.json` in the surface. Unsynced servers detected in client configurations (such as `~/.claude.json` or `~/.pi/agent/mcp.json`) can be imported into the candidate list or synced into the active surface, which propagates updates to all supported downstream clients automatically.

Disabled MCP entries are moved into `disabled/mcp-servers.json`.
