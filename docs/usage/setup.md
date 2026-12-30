# espal setup

Connect Espalier to your coding agent, so you can ask for a project in plain words.
Works with Claude Code, GitHub Copilot in VS Code, Cursor and Codex.

```bash
cd my_project
espal setup                  # choose from a list
espal setup claude copilot   # or name them
```

Commit the files it writes and your whole team gets the same setup. Then restart your
agent and try "start a new Databricks project with Espalier" or "bring in the latest
template changes".

## What it adds

| | Claude Code | Copilot | Cursor | Codex |
|---|---|---|---|---|
| [MCP server](mcp.md) | `.mcp.json` | `.vscode/mcp.json` | `.cursor/mcp.json` | `.codex/config.toml` |
| Skill | `.claude/skills/espal/` | `.agents/skills/espal/` | `.agents/skills/espal/` | `.agents/skills/espal/` |

- **The MCP server** lets the agent list templates and create projects.
- **The skill** teaches it when to use Espalier and how to do it safely, such as
  previewing an update and checking for conflicts.

Your other MCP servers and settings are kept. Running it again is safe. It refreshes the
skill, so put your own instructions in `AGENTS.md` or `CLAUDE.md`, not in the skill file.

## For every project

```bash
espal setup --user
```

This sets up your home directory, which is what you want for starting projects from
scratch. Claude Code and VS Code manage their own user settings, so for those it prints
one command for you to run.

## Options

| Option | Description |
|---|---|
| `claude`, `copilot`, `cursor`, `codex` | Agents to connect. Leave out to choose from a list |
| `--all` | Connect all four |
| `--user` | Set up your home directory instead of one project |
| `--dir`, `-d` | Project directory. Defaults to the current one |
| `--command` | Program the agent starts. Defaults to `espal`, or whatever is already set |
| `--dry-run` | Show what would change |

## If it doesn't connect

- **The agent can't find `espal`.** Apps opened from the desktop may not see your shell's
  `PATH`. Run `espal setup --command "$(command -v espal)"`. That path is specific to your
  machine, so use it with `--user` rather than committing it.
- **Claude Code** asks you to approve a project's MCP server the first time.
- **Codex** reads a project's config only once you've trusted the project.

For Claude Desktop, Zed and Antigravity, use [`espal mcp install`](mcp.md).
