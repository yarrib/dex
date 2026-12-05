---
name: agent-new
description: Scaffold a new AI agent using `dex agent new`
---

Scaffold a new AI agent project with `dex agent new` (a wrapper over
`dex init --template agent-<sdk>`).

Usage:
```bash
dex agent new                                        # prompts for SDK and variables
dex agent new --sdk anthropic --dir ./my_agent       # anthropic | openai | baml
dex agent new --sdk openai --runtime durable --dir ./durable_agent   # agent-dbos
dex agent new --sdk openai --no-prompt --dir ./ci_agent              # all defaults
```

Standard runtime (`agent-anthropic` / `agent-openai` / `agent-baml`) generates:
- `src/<pkg>/agent.py` — plan → act (tool loop) → review → gate
- `src/<pkg>/llm.py` — the only SDK-specific module; `config.py` — `AGENT_*` env settings
- `src/<pkg>/tools/` — auto-discovered, schema-validated tools
- `evals/`, offline `tests/`, `databricks.yml` + `resources/`, `AGENTS.md`, `.mcp.json`
- skills from the `default` and `agent-dev` packs for the chosen `ai_tools`

After scaffolding:
```bash
cd my_agent && uv sync && uv run pytest     # offline, no API key needed
```

When changing the agent templates themselves, keep the SDK-neutral files
identical across `templates/agent-{anthropic,openai,baml}` (an integration test
enforces it) and run `scripts/check-agent-templates.sh` to lint and test every
generated variant.
