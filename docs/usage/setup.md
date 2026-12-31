# espal setup

Connect Espalier to your coding agent, so you can ask for a project in plain words.
Works with Claude Code, GitHub Copilot in VS Code, Cursor, Codex and Databricks' Genie Code CLI.

```bash
cd my_project
espal setup                  # choose from a list
espal setup claude copilot   # or name them
```

Commit the files it writes and your whole team gets the same setup. Then restart your
agent and try "start a new Databricks project with Espalier" or "bring in the latest
template changes".

## What it adds

| | Claude Code | Copilot | Cursor | Codex | Genie Code |
|---|---|---|---|---|---|
| [MCP server](mcp.md) | `.mcp.json` | `.vscode/mcp.json` | `.cursor/mcp.json` | `.codex/config.toml` | `.genie/config.toml` |
| Skill | `.claude/skills/espal/` | `.agents/skills/espal/` | `.agents/skills/espal/` | `.agents/skills/espal/` | `.agents/skills/espal/` |

- **The MCP server** lets the agent list templates and create projects.
- **The skill** teaches it when to use Espalier and how to do it safely, such as
  previewing an update and checking for conflicts.

Your other MCP servers and settings are kept. Running it again is safe. It refreshes the
skills, so put your own instructions in `AGENTS.md` or `CLAUDE.md`, not in the skill files.

## Skills for your project

New projects come with these. Run `espal setup` to add them to an older one.

| Skill | Ask for it like this |
|---|---|
| `ship-change` | "Ship this": test, check, deploy to dev and confirm that it works |
| `first-deploy` | "Deploy this for the first time": workspace, catalog, warehouse and machine types |
| `update-from-template` | "Update this from the template": preview, apply, resolve conflicts and test |
| `explain-history` | "Why is it like this?": find the reason before changing the code |

`first-deploy` is only for projects with a `databricks.yml`. The skills ask before deploying,
and don't deploy to staging or prod unless you name them.

In a Databricks project, `espal setup` also offers to install
[Databricks' own skills](https://github.com/databricks/databricks-agent-skills), which cover
bundles, jobs, pipelines, Genie and more. They go in your home directory, for all your projects.
Genie Code comes with them.

## Ask questions about your data

```bash
espal setup claude --data
```

This also connects your agents to [Genie](https://learn.microsoft.com/azure/databricks/agents/mcp-tools/genie-mcp),
so you can ask "which regions had the most returns last month?" without leaving your editor. Answers
use your own Databricks permissions.

- **If the project has a Genie Agent**, such as one from the `dabs-genie-space` template, it connects
  to that one. Deploy it first. Use `--target` to pick staging or prod.
- **Otherwise** it connects to Genie One, which answers from all the data you can see. Genie Code can
  already do this.

You need Databricks' `ug` tool, which makes the connection and keeps you signed in:
`uv tool install unity-gateway`. The connection goes in your home directory, not the project, so each
person runs this once.

If it's refused, ask a workspace admin. A Genie Agent needs the **Managed MCP Servers** preview turned
on, and Genie One needs `EXECUTE` on `system.ai.genie_one_mcp`. Questions run on a SQL warehouse and
are billed.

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
| `claude`, `copilot`, `cursor`, `codex`, `genie-code` | Agents to connect. Leave out to choose from a list |
| `--all` | Connect all five |
| `--user` | Set up your home directory instead of one project |
| `--dir`, `-d` | Project directory. Defaults to the current one |
| `--command` | Program the agent starts. Defaults to `espal`, or whatever is already set |
| `--data` | Also let the agents ask questions about your Databricks data |
| `--target`, `-t` | With `--data`, the bundle target whose Genie Agent to use |
| `--dry-run` | Show what would change |

## If it doesn't connect

- **The agent can't find `espal`.** Apps opened from the desktop may not see your shell's
  `PATH`. Run `espal setup --command "$(command -v espal)"`. That path is specific to your
  machine, so use it with `--user` rather than committing it.
- **Claude Code** asks you to approve a project's MCP server the first time.
- **Codex** and **Genie Code** read a project's config only once you've trusted the project.

For Claude Desktop, Zed and Antigravity, use [`espal mcp install`](mcp.md).
