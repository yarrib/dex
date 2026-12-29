# AGENTS.md — AI Agent Integration for Espalier

## What this is

`espal` supports AI coding assistants (Claude Code, Cursor, Copilot, Claude
Desktop, or any MCP client) through three surfaces:

1. **Skill packs** — vendor-neutral markdown skills installed into each tool's
   native location by `espal skills init`.
2. **MCP server** (`espal mcp serve`) — programmatic tool access for autonomous
   agents over the Model Context Protocol.
3. **Agent scaffolds** — `espal agent new` generates a batteries-included agent
   project with planner, reviewer, evals, MCP config, and `AGENTS.md`.

---

## Architectural History (read before non-trivial changes)

This repo keeps a **project-memory knowledge graph** in `.context/wiki/`: one
node per significant commit, classed `[Decision] / [Evolution] / [Stability] /
[Dependency]`, linked with `[[wikilinks]]` and grouped by functional area in
`.context/wiki/INDEX.md`. It is the fastest way to learn *why* the code is shaped
the way it is and which files move together. Start at `.context/USER_MANUAL.md`.

Build/refresh it with `espal context sync` or the `/project-memory-engine` skill.

---

## Quick Start (any coding assistant)

Skills are authored once as plain markdown and installed into whichever tools
you use:

```bash
espal skills init              # interactive: pick packs + targets
espal skills init --yes \
    --packs default,agent-dev \
    --targets claude,cursor,copilot,generic
```

Available slash commands (surfaced in Claude Code, Cursor, etc.):

```
/build /test /lint /review-pr /commit              # default pack
/eval /trace-review /prompt-tune /tool-add         # agent-dev pack
```

Agent personas:

```
/architect /code-reviewer /common-sense            # default pack
/planner /prompt-engineer /eval-designer /safety-reviewer   # agent-dev pack
```

---

## Agent Scaffolding

```bash
espal agent new                      # prompts for SDK
espal agent new --sdk anthropic      # or: openai | baml
```

Generated output is coding-assistant agnostic. Every scaffold produces:

- `AGENTS.md` — canonical vendor-neutral orientation doc.
- `CLAUDE.md` — 3-line pointer at `AGENTS.md` (Claude Code convention).
- `.mcp.json` — registers `espal mcp serve` for any MCP-capable client.
- `src/<name>/agent.py` — plan → act → review loop with MLflow tracing.
- `src/<name>/tools/{planner,reviewer}.py` — wired into the loop.
- `src/<name>/prompts/{system,planning,review}.md` — editable.
- `evals/cases/*.json` — including a `guardrail.json` negative case.
- `.claude/`, `.cursor/rules/`, `.github/copilot-instructions.md`,
  `.ai-skills/` — populated automatically by `on_success` → `espal skills init`.

The `ai_tools` variable selects which assistant surfaces get written (default:
all four). The `include_mcp` variable toggles `.mcp.json` (default: true).

---

## MCP Server

Expose Espalier operations as tools over stdio:

```bash
espal mcp serve
```

`.mcp.json` registers the server in Claude Code, Claude Desktop, Cursor, and
any MCP client:

```json
{
  "mcpServers": {
    "espal": {
      "command": "espal",
      "args": ["mcp", "serve"]
    }
  }
}
```

### Available tools

| Tool | Status | Description |
|------|--------|-------------|
| `list_templates` | implemented | List all available templates |
| `get_template_variables` | implemented | Return variable spec for a template |
| `scaffold_project` | implemented | Scaffold a project from a template |
| `scaffold_agent` | implemented | Scaffold an AI agent (sdk = anthropic/openai/baml) |

---

## Repository conventions for AI agents

- **Language**: Rust (crates/espal-core, crates/espal-cli, crates/espal-py)
- **Build**: `cargo build`; `cargo test`; `cargo clippy -- -D warnings`
- **Config**: TOML everywhere — no YAML, no JSON for config
- **Templates**: Jinja2 syntax (`.j2` extension), rendered by minijinja in Rust
- **Skills**: plain markdown under `skills/<pack>/{commands,agents}/`
- **Error messages**: user-facing and actionable — no stack traces in user output
- **UI**: `espal-cli` only — `espal-core` never touches the terminal

Full rules: see `CLAUDE.md`.

---

## Known issues / rough edges

Surfaced here so AI assistants don't silently hit them. Fix in a focused branch
— do not address inline during unrelated work.

- `DABs composite mode` removed — all templates are standalone (minijinja only).
- `AgentScaffoldResultPy` drops `system_prompt` and `claude_md` fields.
- `agent_new` name/description logic has a no-op guard.
- `MCP scaffold_agent` runs entirely in-process: it does not execute any
  template `[on_success]` command. Agent templates do not rely on that
  (skills install via the library API), but any future template using
  `on_success.run` will be skipped when invoked via MCP.
- `.mcp.json` uses bare `"command": "espal"`. GUI-launched MCP clients (e.g.
  Claude Desktop on macOS) may not inherit a login-shell PATH — if the server
  fails to launch, edit `.mcp.json` to use the absolute path to the `espal`
  binary.
