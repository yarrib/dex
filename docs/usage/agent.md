# espal agent new

Scaffold a batteries-included AI agent project. The output is
coding-assistant agnostic: it works with Claude Code, Cursor, Copilot, Claude
Desktop, or any MCP client out of the box.

## Synopsis

```
espal agent new [--sdk <anthropic|openai|baml|pydantic-ai|langgraph>] [--runtime <standard|durable>]
              [--decisions <none|jev|llm>] [--dir <path>] [--no-prompt]
              [--preset <profile>] [--standards <path>]
```

`espal agent new` is a thin wrapper over `espal init` that restricts template
choice to the `agent-*` family.

## SDK choice

```bash
espal agent new --sdk anthropic     # Anthropic SDK (claude-* models)
espal agent new --sdk openai        # OpenAI SDK — or any OpenAI-compatible endpoint
espal agent new --sdk baml          # BAML typed functions (any provider)
espal agent new --sdk pydantic-ai   # Pydantic AI (any provider, typed outputs)
espal agent new --sdk langgraph     # LangGraph on Databricks Agent Bricks (beta)
```

With `pydantic-ai`, the provider is part of the model string
(`AGENT_MODEL=anthropic:claude-opus-5-5`, `openai:gpt-5.5`, …): the review
verdict is a typed `output_type` that Pydantic AI validates and retries, and
tests run on its `FunctionModel` with real model requests blocked.

`langgraph` uses the `agent-bricks` template, which works differently from the others. Databricks
hosts the agent, and the rest of this page doesn't apply to it. See
[built-in templates](../templates/built-in.md#agent-bricks).

Omit `--sdk` to be prompted.

## Runtime choice

```bash
espal agent new --sdk openai                       # default: plain agent loop
espal agent new --sdk anthropic --runtime durable  # durable runs on DBOS (agent-dbos)
```

`--runtime durable` scaffolds the `agent-dbos` template: every model and tool call is a
checkpointed step, so a crashed or redeployed run resumes instead of restarting, and a run can
wait days for a human approval. `--sdk` picks the model client (`llm_sdk`: `anthropic`, `openai`, or
`pydantic-ai`, whose `LLM_MODEL` is a `provider:model` string); `baml` is not
available with the durable runtime. The durable template asks its own questions (database,
HITL, API, deploy target) — see [built-in templates](../templates/built-in.md#agent-dbos).

## Variables

Prompts asked (defaults from `template.toml`):

| Variable | Description |
|---|---|
| `project_name` | Python-valid package name (required) |
| `description` | One-sentence agent description |
| `trigger` | `user_request` / `schedule` / `event` / `upstream_system` |
| `success_criteria` | What success looks like |
| `reads` / `writes` | Data sources / sinks |
| `autonomous` | Act without confirmation (bool) |
| `example_input` / `example_output` / `bad_output` | Seeded into evals |
| `deploy_target` | `job` / `serving_endpoint` (adds the serving resource) |
| `decision_backend` | `none` / `jev` / `llm` — see [Decision layer](#decision-layer-jev) (`--decisions`) |
| `ai_tools` | Multi-select: `claude`, `cursor`, `copilot`, `generic` (default: all) |
| `include_mcp` | Write `.mcp.json` (default: true) |

## What gets written

```
my-agent/
├── AGENTS.md                     # canonical, vendor-neutral orientation doc
├── CLAUDE.md                     # 3-line pointer at AGENTS.md
├── .mcp.json                     # registers `espal mcp serve` (if include_mcp)
├── espal.toml                      # [skills] packs = ["default", "agent-dev", "workflow"]
├── databricks.yml                # DAB root config
├── .env.example                  # credentials + AGENT_* overrides
├── pyproject.toml                # `agent` console script = the job entry point
├── baml_src/                     # (baml only) typed functions + client config
├── src/my_agent/
│   ├── agent.py                  # plan → act → review → gate
│   ├── config.py                 # settings from AGENT_* env vars
│   ├── llm.py                    # the only module that calls the model
│   ├── prompts/
│   │   ├── system.md
│   │   ├── planning.md           # planner instructions
│   │   └── review.md             # reviewer instructions
│   └── tools/
│       ├── __init__.py           # discovery, schemas, ToolResult
│       ├── planner.py            # planning step
│       ├── reviewer.py           # structured review verdict
│       └── example_tool.py       # replace with real tools
├── evals/
│   ├── cases/
│   │   ├── example.json
│   │   └── guardrail.json        # negative case using bad_output
│   └── runner.py
├── resources/                    # DAB job (+ serving endpoint)
└── tests/                        # offline: fake model client, no API key
```

(This is the standard runtime; `--runtime durable` lays out `agent-dbos`.)

Plus (installed automatically by the `on_success` hook, gated on `ai_tools`):

- `.claude/commands/*.md`, `.claude/agents/*.md`
- `.cursor/rules/*.mdc`
- `.github/copilot-instructions.md`
- `.ai-skills/commands/*.md`, `.ai-skills/agents/*.md`
- `.claude/skills/*/SKILL.md`, `.agents/skills/*/SKILL.md`

The skills are the union of the `default`, `agent-dev` and `workflow` packs, so you get
`/build`, `/test`, `/lint` plus `/eval`, `/trace-review`, `/prompt-tune`,
`/tool-add` and agent personas like `/planner`, `/safety-reviewer` surfaced
natively in each assistant.

## Plan → act → review → gate

In the standard runtime, `agent.py` runs the same loop for every SDK, as one
MLflow `AGENT` trace:

1. **Plan** — `tools/planner.py` writes an explicit plan from `prompts/planning.md`.
2. **Act** — `llm.act()` runs a real tool-use loop: every public, docstringed,
   type-hinted function in `tools/` is offered to the model with a
   pydantic-generated schema; arguments are validated, failures come back to
   the model as error results, and the loop stops after `AGENT_MAX_STEPS`.
3. **Review** — `tools/reviewer.py` returns a structured `Review`
   (`verdict`, `issues`, `rewrite`).
4. **Gate** — `accept` returns the draft, `revise` the rewrite, `reject` a
   refusal. If the review itself fails, the agent returns nothing it couldn't
   verify (fail closed).

`run_detailed()` returns an `AgentResult` (output, verdict, plan, draft,
issues, tool calls), which the eval runner uses so cases can assert on
`allowed_verdicts` as well as content. Models are configured by environment
(`AGENT_MODEL`, `AGENT_EFFORT`, `AGENT_MAX_STEPS`, …) and SDK clients are
created lazily, so `uv run pytest` works offline in a fresh project.

| | Model (`AGENT_MODEL`) | Structured output | Tracing |
|---|---|---|---|
| `anthropic` | `claude-opus-5-5` | `output_config.format` (JSON schema) | `mlflow.anthropic.autolog()` |
| `openai` | `gpt-5.5`; `OPENAI_BASE_URL` for Azure OpenAI or Databricks serving endpoints | strict `json_schema` | `mlflow.openai.autolog()` |
| `baml` | `baml_src/clients.baml`, or a `provider/model` override | typed BAML functions | an `LLM` span per BAML call |
| `pydantic-ai` | `anthropic:claude-opus-5-5` — any Pydantic AI model string | typed `output_type` (validated + retried) | `mlflow.pydantic_ai.autolog()` |

## Decision layer (Jev)

Many agent steps aren't generation — they're decisions: *route this
request*, *does it have side effects*, *how risky is it*. A **decision model**
such as TypeSafe's [Jev](https://docs.typesafe.ai) answers those as typed
values with calibrated probabilities, and can't answer outside the options it
is given. `--decisions` (the `decision_backend` variable, on every agent
template including `agent-dbos`) adds a decision layer built around that idea:

```bash
espal agent new --sdk anthropic --decisions jev                 # Jev, escalating unsure answers to the LLM
espal agent new --sdk openai --decisions llm                    # Jev-like, on the agent's own model
espal agent new --sdk openai --runtime durable --decisions jev  # triage as a checkpointed DBOS step
```

- **`decisions/questions.toml`** — question sets using Jev's primitives:
  `choice` (pick a label), `noul` (yes/no as P(yes)), and `score` (expected
  level on a rubric). Scaffolded with a `[triage]` set (`route`,
  `side_effects`, `risk`) seeded from your answers.
- **`decide("triage", state)`** returns an `Answer` per question with
  `value`, `confidence`, `probabilities`, `backend`, and `escalated`.
- **Triage gate** — before planning, the agent can refuse or ask to clarify
  (and, in the standard runtime, non-autonomous agents ask to confirm a side
  effect) without spending any generation. In `agent-dbos` triage is a DBOS
  step, so a recovered run keeps its decisions.
- **`jev` backend** — answers below `confidence_threshold` are re-asked of
  the LLM, and if Jev is unreachable the LLM answers everything
  (`escalate_on_error`); if that escalation fails, Jev's answers stand. Needs
  `TYPESAFE_API_KEY`.
- **`llm` backend** — the same questions answered by the project's own model,
  asked for a probability per option: no extra account, but the probabilities
  are self-reported, not calibrated. Switch to Jev later with
  `uv add typesafe-sdk` and `DECISION_BACKEND=jev`.

`decisions/__init__.py`, `jev.py` and `questions.toml` are identical in every
agent template; only the LLM call underneath differs.

## Using it from a coding assistant

### Claude Code / Claude Desktop

The scaffold writes `.mcp.json` and `.claude/commands/`. Open the directory
and slash commands + the `espal` MCP server resolve automatically.

### Cursor

`.cursor/rules/*.mdc` files are picked up by Cursor. `.mcp.json` is also
honored by Cursor's MCP client.

### GitHub Copilot

`.github/copilot-instructions.md` is appended with the selected skills.

### Any MCP client

Point your client at the project's `.mcp.json`, or invoke
`espal mcp serve` directly and call `scaffold_agent`, `scaffold_project`,
`get_template_variables`, or `list_templates`.

## Scaffolding from an agent via MCP

The MCP server exposes `scaffold_agent`:

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "tools/call",
  "params": {
    "name": "scaffold_agent",
    "arguments": {
      "sdk": "anthropic",
      "dir": "/path/to/new-agent",
      "variables": {
        "project_name": "demo_agent",
        "description": "summarize customer tickets"
      }
    }
  }
}
```

The MCP path installs skills via the library API directly (no shell) so the
output is identical to `espal agent new` without requiring a subshell.
