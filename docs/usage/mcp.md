# espal mcp serve

Start the Espalier MCP server to expose Espalier tools to Claude and other MCP clients.

## Synopsis

```
espal mcp serve
```

## Overview

The MCP (Model Context Protocol) server lets AI coding tools — Claude Code, Claude
Desktop, Cursor, VS Code / GitHub Copilot, OpenAI Codex, Genie Code, Zed, Google Antigravity,
and any other MCP-capable client — call Espalier operations directly: scaffolding
projects, listing templates, and creating agents without leaving the chat interface.

## Available tools

| Tool | What it does |
|---|---|
| `list_templates` | Lists your team's templates and the built-in ones |
| `get_template_variables` | Shows a template's variables, choices and defaults |
| `scaffold_project` | Creates a project from a template |
| `scaffold_agent` | Creates an AI agent project (`sdk` = `anthropic`, `openai`, `baml` or `pydantic-ai`) with skills for coding agents |
| `get_project` | Describes a project: its template, added features, and tasks |
| `preview_update` | Shows what template changes would do to a project, with diffs |
| `apply_update` | Brings template changes in, keeping local edits |
| `list_traits` | Lists features you can add, such as CI, Docker and scheduled updates |
| `add_trait` | Adds one to a project, or previews it |
| `explain_code` | Finds out [why a file or line is the way it is](context.md), in any git repository |

A project your agent creates is the same as one from `espal init`. It uses the same
[team templates](../extending.md) and saved standards.

## What it won't do on its own

- **Run your project's commands.** Tasks and template hooks are shown to the agent as text. To
  run one it has to use its own shell, so you see the real command before it runs.
- **Replace files.** Creating a project over existing files fails unless `overwrite` is set.
- **Update over uncommitted work.** `apply_update` fails unless `allow_uncommitted` is set, so
  you can always undo an update with git.
- **Guess.** Values that don't fit are refused, and the agent is told which defaults were used so
  it can tell you.

## Installation

Install the `espal` binary first — the MCP server is built in, no separate install needed.

**Install script (Linux/macOS):**

```bash
curl -sSf https://raw.githubusercontent.com/yarrib/espalier/main/install.sh | sh
```

**Build from source:**

```bash
cargo install --path crates/espal-cli
```

See [Installation](../installation.md) for full details.

## Quick setup

For Claude Code, Copilot, Cursor, Codex or Genie Code, use [`espal setup`](setup.md). It also installs
the Espalier skill.

### Only the server: `espal mcp install`

This covers more clients but adds only the MCP server. It merges a `espal` entry into each client's config file **without disturbing
any servers you already have**.

```bash
# Interactive picker over all supported clients
espal mcp install

# Or target specific clients
espal mcp install --client claude-code --client cursor

# Or wire up everything
espal mcp install --all

# Preview the exact changes without writing anything
espal mcp install --all --dry-run
```

Supported `--client` values: `claude-code`, `claude-desktop`, `cursor`, `vscode`
(alias `copilot`), `codex`, `genie-code`, `zed`, `antigravity`.

Useful flags:

| Flag | Purpose |
|---|---|
| `--all` | Wire up every supported client |
| `--client <name>` | Target one client (repeatable) |
| `--dir <path>` | Project dir for project-scoped clients (`claude-code`, `vscode`); defaults to `.` |
| `--command <path>` | Executable the client launches; defaults to `espal`. Use an absolute path if Espalier isn't on the client's `PATH` |
| `--dry-run` | Print the resulting config for each client without writing |

After installing, **restart the client** (or reload its MCP servers) to pick up
the change. The install script can also run this for you at the end of a binary
install.

## Wiring into a client manually

Prefer to edit config by hand, or using a client `espal mcp install` doesn't cover?
Every client launches the same command — `espal mcp serve` — over stdio. Only the
config file location and its surrounding shape differ. The shapes you'll see are:

- **`mcpServers` JSON** — Claude Desktop, Claude Code, Cursor, Antigravity
- **`servers` JSON** (with `"type": "stdio"`) — VS Code / GitHub Copilot
- **`context_servers` JSON** — Zed
- **`mcp_servers` TOML** — OpenAI Codex CLI, Genie Code CLI

> **PATH note (read this first):** GUI apps (Claude Desktop, Cursor, Zed,
> Antigravity, VS Code) often don't inherit your shell's `PATH`, so a bare
> `"espal"` may fail with "command not found". If a server won't start, run
> `which espal` and use the absolute path instead — e.g.
> `"command": "/Users/you/.local/bin/espal"`.

### Claude Code

Quickest path is the CLI:

```bash
# project scope — writes .mcp.json in the current directory (shareable with your team)
claude mcp add espal --scope project -- espal mcp serve

# user scope — available across all your projects
claude mcp add espal --scope user -- espal mcp serve
```

Or create `.mcp.json` at your project root by hand:

```json
{
  "mcpServers": {
    "espal": { "command": "espal", "args": ["mcp", "serve"] }
  }
}
```

Claude Code starts the server automatically when you open the project. Run `/mcp`
to confirm the `espal` server is connected.

### Claude Desktop

Add to `claude_desktop_config.json` (Settings → Developer → Edit Config), then
restart the app. The Espalier tools appear in the tool picker.

```json
{
  "mcpServers": {
    "espal": { "command": "espal", "args": ["mcp", "serve"] }
  }
}
```

### Cursor

Add to `~/.cursor/mcp.json` (global) or `.cursor/mcp.json` (project root):

```json
{
  "mcpServers": {
    "espal": { "command": "espal", "args": ["mcp", "serve"] }
  }
}
```

### VS Code / GitHub Copilot

VS Code (agent mode / Copilot) uses a `servers` key and an explicit
`"type": "stdio"`. Add `.vscode/mcp.json` to your workspace (or run the
**MCP: Add Server** command):

```json
{
  "servers": {
    "espal": { "type": "stdio", "command": "espal", "args": ["mcp", "serve"] }
  }
}
```

Open the Copilot Chat **Agent** view and check the tools picker; Espalier's tools
appear once the server starts. (The standalone GitHub Copilot CLI uses its own
`copilot mcp add` command with the same `espal mcp serve` invocation.)

### OpenAI Codex CLI

Codex uses TOML, not JSON. Add to `~/.codex/config.toml` (or run
`codex mcp add`):

```toml
[mcp_servers.espal]
command = "espal"
args = ["mcp", "serve"]
```

### Genie Code CLI

The same as Codex, but in `~/.genie/config.toml`. Or run:

```bash
genie mcp add espal -- espal mcp serve
```

### Zed

Zed calls them *context servers*. Add to `settings.json` (open with
`cmd`/`ctrl`+`,`):

```json
{
  "context_servers": {
    "espal": {
      "source": "custom",
      "command": "espal",
      "args": ["mcp", "serve"],
      "env": {}
    }
  }
}
```

Zed restarts the context server on save — no editor restart needed. Check the
Agent Panel settings for a green indicator next to `espal`.

### Google Antigravity

Antigravity uses the `mcpServers` shape at
`~/.gemini/config/mcp_config.json`. Either edit that file directly, or in the
IDE open the **MCP Servers** panel (the `...` dropdown on the agent panel) →
**Manage MCP Servers** → **View raw config**:

```json
{
  "mcpServers": {
    "espal": { "command": "espal", "args": ["mcp", "serve"] }
  }
}
```

### Any other MCP client

Espalier follows the standard MCP stdio transport, so any compliant client works.
Whatever the config format, the two things it needs are the **command** (`espal`)
and its **args** (`["mcp", "serve"]`). Map those onto the client's schema.

## Usage examples

Once connected, you can prompt your assistant naturally:

**List templates:**
```
What espal templates are available?
```

**Inspect a template:**
```
What variables does the dabs-package template need?
```

**Scaffold a project:**
```
Scaffold a new dabs-package project called my_pipeline in ~/projects/my_pipeline
```

**Scaffold an AI agent:**
```
Scaffold an anthropic agent called triage_bot in ~/projects/triage_bot
```

**Bring in template changes:**
```
Are there template updates for this project? Show me before you change anything.
```

**Add a feature:**
```
Add GitHub Actions CI to this project
```

## See also

- [Installation](../installation.md)
- [espal init](init.md) — scaffold directly from the CLI
