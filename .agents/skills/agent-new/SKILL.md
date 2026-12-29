---
name: agent-new
description: Scaffold a new AI agent using `espal agent new`
---

Scaffold a new AI agent project with `espal agent new` (a wrapper over
`espal init --template agent-<sdk>`).

Usage:
```bash
espal agent new                                        # prompts for SDK and variables
espal agent new --sdk anthropic --dir ./my_agent       # anthropic | openai | baml | pydantic-ai
espal agent new --sdk openai --runtime durable --dir ./durable_agent   # agent-dbos
espal agent new --sdk openai --no-prompt --dir ./ci_agent              # all defaults
espal agent new --sdk anthropic --decisions jev --dir ./triage_agent   # + Jev decision layer
```

Standard runtime (`agent-anthropic` / `agent-openai` / `agent-baml`) generates:
- `src/<pkg>/agent.py` — plan → act (tool loop) → review → gate
- `src/<pkg>/llm.py` — the only SDK-specific module; `config.py` — `AGENT_*` env settings
- `src/<pkg>/tools/` — auto-discovered, schema-validated tools
- `evals/`, offline `tests/`, `databricks.yml` + `resources/`, `AGENTS.md`, `.mcp.json`
- skills from the `default` and `agent-dev` packs for the chosen `ai_tools`

`--decisions` adds the decision layer (`src/<pkg>/decisions/`, driven by
`questions.toml`) to any agent template: `jev` = TypeSafe Jev with LLM
escalation for unsure answers, `llm` = a Jev-like stand-in on the agent's own
model, `none` (default) = off.

After scaffolding:
```bash
cd my_agent && uv sync && uv run pytest     # offline, no API key needed
```

When changing the agent templates themselves, keep the SDK-neutral files
identical across `templates/agent-{anthropic,openai,baml}` (an integration test
enforces it) and run `scripts/check-agent-templates.sh` to lint and test every
generated variant.
