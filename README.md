# AgentToolsManager

`AgentToolsManager` manages a shared `~/.agent-tools` tool surface for Claude Code,
Codex, and Gemini.

It standardizes the workflow used in this workspace:

- initialize an Agent surface from an ECC-style source tree
- create whole-directory symlinks into `~/.claude`, `~/.codex`, and `~/.gemini/settings.json`
- disable and enable tools without deleting them
- import and sync unsynced MCP servers from client configurations
- inspect the setup from a terminal UI

## Quick Start

```bash
cargo run -- status
cargo run -- tui
```

Use a custom surface path:

```bash
cargo run -- --surface ~/.agent-tools status
```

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
AgentToolsManager disable skills old-skill
AgentToolsManager enable skills old-skill
AgentToolsManager tui
```

Most commands support `--json` for scripting.

## MCP Synchronization

Active MCP servers are defined in `mcp-servers.json` in the surface. Unsynced servers detected in client configurations (such as `~/.claude.json`) can be imported into the candidate list or synced into the active surface, which propagates updates to all supported downstream clients automatically.

Disabled MCP entries are moved into `disabled/mcp-servers.json`.
