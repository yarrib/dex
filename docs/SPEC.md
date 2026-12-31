# Espalier — Project Specification

## 1. Overview

Espalier is an opinionated CLI framework for data project operations. It provides scaffolding,
task running, and pass-through delegation — with an extensible architecture that lets
teams configure their own org-specific tooling on top.

**Core philosophy:**

- **100% Rust, single binary.** No Python runtime. No runtime dependencies. Ships as a
  self-contained native binary.
- **Opinionated defaults, escape hatches everywhere.** Espalier ships with strong opinions
  about project structure and workflows, but every opinion is overridable.
- **Pass-through, not reimplementation.** Espalier wraps existing CLIs (databricks, az, aws)
  rather than reimplementing their functionality. It adds ergonomics on top.
- **Config-driven extensibility.** Teams extend Espalier through `espal.toml` (pass-through
  commands) and custom template directories. No code required.

## 2. Target Users

- **ML engineers** working with Databricks who want consistent project structure and workflows.
- **Platform/MLOps teams** standardizing tooling across an organization.
- **Data engineers** building pipelines on Databricks who want ergonomic project operations.

## 3. Distribution

Espalier is distributed as a pre-built native binary.

```bash
# Install via script (Linux/macOS)
curl -sSf https://raw.githubusercontent.com/yarrib/espalier/main/install.sh | sh

# Or build from source
cargo install --path crates/espal-cli
```

Teams extend Espalier by:
- Adding a custom `espal.toml` with pass-through commands
- Pointing to a custom templates directory
- Optionally wrapping Espalier in their own binary with a custom name

## 4. CLI Interface

### 4.1. Built-in Commands

```
espal init [--template <name>] [--dir <path>] [--no-prompt]
         [--preset <profile>] [--presets-file <path>]
         [--standards <path>]
    Scaffold a new project from a template. Prompts for variables interactively
    unless --no-prompt is set (uses defaults). --preset loads a named profile
    from the presets file; --standards loads flat key-value pre-fills.

espal agent new [--sdk <anthropic|openai|baml|pydantic-ai|langgraph>] [--runtime <standard|durable>]
              [--decisions <none|jev|llm>] [--dir <path>] [--no-prompt]
              [--preset <profile>] [--standards <path>]
    Scaffold a batteries-included AI agent project. Thin wrapper over
    `espal init` that restricts the template to the `agent-*` family. The
    generated project is coding-assistant agnostic: it includes AGENTS.md,
    .mcp.json, planner/reviewer stubs, and — via an on_success hook — skills
    installed into .claude/, .cursor/, .github/, and .ai-skills/.
    --runtime durable scaffolds `agent-dbos` (DBOS checkpointed model/tool
    steps) with `llm_sdk` set from --sdk; it supports anthropic, openai and
    pydantic-ai (others are rejected). --sdk langgraph scaffolds `agent-bricks`,
    which has no decision layer and only the `workflow` skills. Default runtime is `standard`.
    --decisions sets the decision_backend variable (see 8.4.2).

espal init --template agent-anthropic
espal init --template agent-openai
espal init --template agent-baml
espal init --template agent-pydantic-ai
espal init --template agent-dbos
espal init --template agent-bricks
    Alternative entry point to the same agent templates. `espal agent new` is
    the recommended UX; `espal init --template agent-*` is the equivalent
    low-level form.

espal setup [claude|copilot|cursor|codex|genie-code ...] [--all] [--user]
            [--dir <path>] [--command <path>] [--data [--target <name>]] [--dry-run]
    Connect espal to coding agents: writes each agent's MCP config and the
    `espal` skill (.claude/skills/ for Claude Code, .agents/skills/ for the
    rest). Project files by default; --user targets the home directory and
    prints commands for settings that Claude Code and VS Code manage
    themselves. All changes are planned before any file is written. An existing
    espal entry is kept unless --command is given. Omit agents for a picker;
    without a terminal, agents or --all are required. In an Espalier project it
    also installs the `workflow` skills, and `databricks` if there is a
    databricks.yml. There it offers to run `databricks aitools install` too,
    or prints the command when it can't ask.
    --data also connects the agents to Genie by running Databricks' `ug mcp add`:
    to the Genie Agents deployed by the project's bundle (IDs from `databricks
    bundle summary`, workspace from `databricks auth describe`), or to Genie One
    when it has none. An undeployed agent, or a failing tool, is an error.

espal mcp serve
    Start the MCP server for AI agent integration.
    Tools: list_templates, get_template_variables, scaffold_project,
    scaffold_agent, get_project, preview_update, apply_update, list_traits,
    add_trait, explain_code. Projects are created by the same code as `espal init`, including
    configured template sources and standards. The server never runs project
    tasks or template hooks; it reports the commands. Existing files and
    uncommitted changes are errors unless overwrite / allow_uncommitted is set.

espal mcp install [--client <name>...] [--all] [--dir <path>]
                [--command <path>] [--dry-run]
    Wire the espal MCP server into AI coding assistants by writing/merging the
    server entry into each client's config file (without disturbing other
    servers). Clients: claude-code, claude-desktop, cursor, vscode, codex, genie-code,
    zed, antigravity. Omit --client/--all for an interactive picker.

espal run <task> [-- <extra-args>]
    Run a task defined in [tasks.*] in espal.toml. Respects depends_on ordering.
    Extra args after -- are appended to the task command. Runs pre hooks before
    the task and post hooks after it succeeds. A failing pre hook aborts the task.

espal update [--ref <ref>] [--dry-run] [--no-prompt] [--dir <path>]
    Re-apply template changes to an already-generated project without clobbering
    local edits. Renders the template at the recorded ref (from the committed
    baseline) and at the target ref with the stored answers, then performs a
    per-file 3-way merge into the working tree (base = old render, ours = working
    tree, theirs = new render). Clean hunks apply automatically; conflicts are
    written with standard git conflict markers to resolve by hand (exit 0 — a
    conflict is a normal outcome). Files outside both renders are never touched,
    so unrelated local edits never conflict. --ref selects a target (default:
    latest for the source); --dry-run previews without writing. Requires the
    `.espal/` state written at `espal init` time (see §5.5).

espal add update-agent [--dir <path>]
    Add a scheduled GitHub Actions workflow plus a directive file. On each run
    it updates the project from its template, or maintains the templates in a
    template repo, and opens a pull request. See docs/usage/update-agent.md.

espal context sync [--dir <path>] [--rebuild] [--limit <n>] [--all]
    Build/refresh the project-memory knowledge graph in .context/wiki/.
    Reads git history, classifies commits ([Decision]/[Evolution]/[Stability]/
    [Dependency]), stitches [[wikilink]] edges, and writes per-commit nodes +
    INDEX.md + USER_MANUAL.md. Incremental by default; --rebuild regenerates all.
    Commit bodies are cleaned of AI-assistant attribution (Co-authored-by,
    "Generated with Claude Code" footers, claude.ai links). The [Dependency]
    class (releases, version bumps, CI tweaks, docs plumbing) is filtered out by
    default so the graph is code changes and major decisions only; design docs
    (PRD/SPEC/ARCHITECTURE/SCOPE) are kept (they classify as [Decision]). Pass
    --all to include every commit.
    Commits are grouped by area: `[[context.areas]]` in espal.toml (see §5.1),
    or the repository's own folders when there are none.

espal context why <file>[:<line>[-<line>]] [--dir <path>] [--limit <n>]
    Explain a file or lines of it: the commits behind them with their messages
    (following renames, always including the one that added them), whether the
    project's template wrote them (from .espal/baseline.json), and, for a whole
    file, the files that often change in the same commits. Reads git directly,
    so it needs no synced graph. Line numbers are those of the working file.
    Also available to agents as the `explain_code` MCP tool.

espal agent-env init [--dir <path>] [--dry-run]
    Generate a reproducible, non-interactive dev environment for coding agents
    from espal.agent-env.toml: .devcontainer/devcontainer.json + Dockerfile,
    an auth-bootstrap script, a verify script, and a CI workflow stub (see
    §10 for the manifest schema and generated structure). Idempotent — safe
    to re-run after editing the manifest; --dry-run previews without writing.

espal context export [--dir <path>] [--out <dir>] [--summary <file>] [--all]
    Render the graph into mdBook-ready pages (default docs/wiki/), rewriting
    [[wikilinks]] to relative links and injecting a SUMMARY.md nav section.
    Also emits graph.md: an interactive, Obsidian-style force-directed graph
    (pan/zoom/drag; tap a node for details, again to open), coloured by area.
    Applies the same [Dependency]-class filter as sync (--all to include all).
    Used by the docs-deploy workflow to publish the graph to GitHub Pages.

espal add <component> [--dry-run]                              # future
    Bolt a component onto an existing project.

espal config [get|set|list]                                    # future
    Manage espal configuration.

espal self update                                              # future
    Update espal to the latest version.
```

### 4.2. Pass-through Commands

Pass-throughs delegate to external CLIs, forwarding all arguments:

```
espal db <args...>        →  databricks <args...>
espal az <args...>        →  az <args...>
```

Pass-throughs are configured in `espal.toml`:

```toml
# espal.toml
[passthrough.db]
command = "databricks"
description = "Databricks CLI"

[passthrough.az]
command = "az"
description = "Azure CLI"
```

Pass-throughs appear in `espal --help` and support `--help` forwarding.

## 5. Configuration

### 5.1. Project Config: `espal.toml`

Lives at the project root. Defines project-level settings, tasks, and pass-throughs.

```toml
[project]
name = "my-ml-project"
description = "Revenue forecasting pipeline"
template = "ml-pipeline"           # template this project was scaffolded from

[passthrough.db]
command = "databricks"
description = "Databricks CLI"

[tasks.test]
command = "pytest tests/"
description = "Run tests"
pre = ["pip install -r requirements-test.txt"]
post = ["echo 'tests passed'"]

[tasks.lint]
command = "ruff check ."
description = "Lint code"

[profiles.dev]
workspace_url = "https://dev.cloud.databricks.com"
cluster_id = "0123-456789-abcdef"

[profiles.staging]
workspace_url = "https://staging.cloud.databricks.com"
cluster_id = "9876-543210-fedcba"
```

Project memory areas are optional:

```toml
[[context.areas]]
name = "Ingestion"
paths = ["src/shop/ingest"]   # most specific match wins; "." matches everything
scopes = ["ingest"]           # commit scopes, as in `fix(ingest): ...`
background = false            # true: only for commits that touch nothing else
```

### 5.2. User Config: `~/.config/espal/config.toml`

User-level defaults and preferences.

```toml
[defaults]
template = "dabs-package"

[templates]
# A local directory of templates (single path string).
dir = "~/espal-templates"

# And/or remote git repos that espal clones and keeps updated.
[[templates.remotes]]
name = "acme-templates"
url  = "https://github.com/acme/acme-espal-templates.git"
ref  = "main"      # optional: branch, tag, or commit

[ui]
color = "auto"    # auto | always | never
```

### 5.3. Presets: `~/.config/espal/presets.toml`

Named profiles of variable pre-fills. Select a profile with `espal init --preset <name>`;
any matching template variables are filled in without prompting.

```toml
[profiles.ml-project]
workspace_url  = "https://ml.cloud.databricks.com"
cluster_id     = "0123-456789-ml"
python_version = "3.12"

[profiles.etl]
workspace_url  = "https://etl.cloud.databricks.com"
python_version = "3.11"
```

```bash
espal init --template dabs-package --preset ml-project
```

A template can ship its own `presets.toml` next to `template.toml`. A profile with the same
name in the user file replaces the bundled one. `--presets-file` searches only that file.

**Pre-fill precedence (lowest → highest):**

1. Template defaults (`template.toml`)
2. Preset profile values (`--preset`)
3. Standards values (`--standards` / `~/.config/espal/standards.toml`)
4. Interactive prompt answer

### 5.4. Standards: `~/.config/espal/standards.toml`

Flat key-value file. Pre-fills template variables org-wide.

```toml
author         = "yarrib"
python_version = "3.12"
```

```bash
espal init --template default --standards ./org-standards.toml
```

### 5.5. Project State: `.espal/`

`espal init` writes a espal-owned state folder (analogous to `.git/`) that lets
`espal update` re-apply template changes later:

```
.espal/
  manifest.toml        # template source, ref, answers, and update hooks
  history.toml         # append-only log of applied updates
  baseline.json        # the template rendered at the recorded ref (merge base)
```

All of `.espal/` is meant to be committed, so `espal update` works from any clone.
`manifest.toml` records the template `source` (embedded/directory/
remote), the `ref` (a commit SHA for remote sources, the template version for
embedded/directory sources), and the typed `[answers]` used at generation, so
updates replay with the same answers and gate `[[files]]` conditions correctly.

```toml
schema_version = 1

[template]
name = "dabs-package"
source = "remote"
location = "https://github.com/org/templates.git"
ref = "9f3ab12…"
version = "0.3.0"
espal_version = "0.6.0"

[answers]
project_name = "user_events"
include_notebook = true

[hooks]                       # optional; copied from template.toml, user-editable
post_update = "uv sync"
```

## 6. Template System

espal templates are rendered by minijinja (Jinja2 syntax) in Rust. Built-in templates
are embedded in the binary at compile time.

### 6.1. Template Structure

```
my-template/
  template.toml              # manifest: metadata, variables, file rules
  files/                     # template files (Jinja2 syntax)
    pyproject.toml.j2
    README.md.j2
    espal.toml.j2
    src/
      {{ project_name }}/
        __init__.py
        main.py.j2
    tests/
      test_main.py.j2
```

### 6.2. Template Manifest: `template.toml`

```toml
[template]
name = "default"
description = "Minimal Python project"
version = "0.1.0"
min_espal_version = "0.1.0"

[[variables]]
name = "project_name"
prompt = "Project name"
type = "string"
required = true
validate = "^[a-z][a-z0-9_-]*$"

[[variables]]
name = "python_version"
prompt = "Python version"
type = "choice"
choices = ["3.12", "3.11"]
default = "3.12"

[[files]]
src = "notebooks/"
condition = "include_notebook"
```

### 6.3. Variable Types

| Type     | Prompt Widget           |
|----------|-------------------------|
| `string` | Text input              |
| `bool`   | Confirm (y/n)           |
| `choice` | Select from list        |
| `multi`  | Multi-select from list  |

### 6.4. Template Sources

Templates are resolved in order:

1. **Embedded** — built-in templates compiled into the binary
2. **User-configured** — `templates.dir` and `[[templates.remotes]]` in
   `~/.config/espal/config.toml` (or in a project's `espal.toml`)

Later sources win on a name collision, so an org template can shadow a built-in.
A project that wants to ship its own `templates/` directory opts in with
`[templates] dir = "templates"` in its `espal.toml`; there is no automatic scan.

## 7. Extension Model

Espalier is extensible via config and templates — no code required.

### 7.1. Pass-through Commands via espal.toml

Configure pass-throughs in any `espal.toml`:

```toml
[passthrough.db]
command = "databricks"
description = "Databricks CLI"

[passthrough.tf]
command = "terraform"
description = "Terraform"
```

```bash
espal db clusters list
espal tf plan
```

### 7.2. Custom Templates

Add custom templates to a directory and reference it in `~/.config/espal/config.toml`:

```toml
[templates]
dir = "~/acme-espal-templates"
```

Or have Espalier clone and update a git repo of templates:

```toml
[[templates.remotes]]
name = "acme-templates"
url  = "https://github.com/acme/acme-espal-templates.git"
ref  = "main"
```

See [Template Authoring](templates/authoring.md), [Org Templates](templates/org-templates.md),
and the runnable [`examples/`](../examples/README.md).

## 8. Agent Scaffolding (templates)

### 8.1. Overview

AI agent projects are scaffolded via `espal agent new` (or `espal init --template
agent-*`). Choose the SDK that matches your provider. All agent templates share
the same variable set (description, trigger, reads/writes, etc.) and produce a
batteries-included, coding-assistant-agnostic skeleton integrated with
Databricks Asset Bundles.

```
espal agent new --sdk anthropic   # Anthropic SDK (claude-*)
espal agent new --sdk openai      # OpenAI SDK (gpt-*)
espal agent new --sdk baml        # BAML typed functions (any provider)
```

Every scaffold includes a plan → act → review agent loop, a vendor-neutral
`AGENTS.md` orientation doc, a `.mcp.json` that registers `espal mcp serve` for
any MCP client, and an `on_success` hook that installs the `default` and
`agent-dev` skill packs into whichever assistants the user selected
(`ai_tools` variable: claude, cursor, copilot, generic).

### 8.2. Shared Template Variables

All agent templates prompt for the same variables:

| Variable | Type | Description |
|---|---|---|
| `project_name` | string | Python-valid package name |
| `description` | string | One-sentence agent description |
| `trigger` | choice | `user_request` / `schedule` / `event` / `upstream_system` |
| `success_criteria` | string | What success looks like |
| `reads` | string | Data sources the agent reads |
| `writes` | string | Systems the agent writes to |
| `autonomous` | bool | Act without confirmation |
| `example_input` | string | Seeded into eval case |
| `example_output` | string | Seeded into eval case |
| `bad_output` | string | Seeded into system prompt constraints |
| `deploy_target` | choice | `job` / `serving_endpoint` (gates the serving resource) |
| `decision_backend` | choice | `none` / `jev` / `llm` — the decision layer (8.4.2); also on `agent-dbos` |

### 8.3. Generated Structure

```
my-agent/
├── AGENTS.md               # canonical vendor-neutral orientation doc
├── CLAUDE.md               # 3-line pointer at AGENTS.md
├── .mcp.json               # registers `espal mcp serve` (MCP standard)
├── baml_src/               # (agent-baml only) BAML function definitions
├── src/my_agent/
│   ├── agent.py            # plan → act → review loop (MLflow-traced)
│   ├── tools/
│   │   ├── planner.py      # Planner tool stub
│   │   └── reviewer.py     # Reviewer tool stub
│   └── prompts/
│       ├── system.md
│       ├── planning.md
│       └── review.md
├── evals/
│   ├── cases/example.json
│   └── cases/guardrail.json    # negative case using bad_output
├── resources/              # DAB job and serving endpoint definitions
├── tests/
├── databricks.yml
└── pyproject.toml
```

Plus assistant surfaces installed directly by `espal init` via the library
API (gated on the `ai_tools` multi-select variable):

- `.claude/commands/*.md`, `.claude/agents/*.md`
- `.cursor/rules/*.mdc`
- `.github/copilot-instructions.md`
- `.ai-skills/commands/*.md`, `.ai-skills/agents/*.md`
- `.claude/skills/*/SKILL.md`, `.agents/skills/*/SKILL.md`

### 8.4. Framework Differences

The four standard templates share `agent.py` (plan → act → review → gate),
the tool layer, prompts, evals, and DAB resources byte-for-byte (an
integration test enforces it). The SDK only changes `llm.py`, `config.py`,
and the SDK's tests:

| | `agent-anthropic` | `agent-openai` | `agent-baml` | `agent-pydantic-ai` |
|---|---|---|---|---|
| Package | `anthropic` | `openai` | `baml-py` (pinned to the generator) | `pydantic-ai-slim[anthropic,openai]` |
| Model (`AGENT_MODEL`) | `claude-opus-5-5` | `gpt-5.5`; `OPENAI_BASE_URL` for Azure / Databricks / compatible servers | `baml_src/clients.baml`, or `provider/model` | any model string, default `anthropic:claude-opus-5-5` |
| Tool loop | `messages.create` + `tool_use` blocks | `chat.completions` + `tool_calls` | `NextStep -> ToolCall \| FinalAnswer` | `Agent` + `Tool.from_schema`, `UsageLimits` |
| Structured output | `output_config.format` JSON schema | strict `json_schema` response format | typed BAML functions | typed `output_type`, `StructuredDict` |
| Tracing | `mlflow.anthropic.autolog()` | `mlflow.openai.autolog()` | `LLM` span per BAML call | `mlflow.pydantic_ai.autolog()` |
| Test double | fake `messages` client | fake `chat.completions` client | fake `b` + `b.parse` schema checks | `FunctionModel` |

The review verdict is enforced and fails closed; the `agent` console script is
the DAB job's entry point; the serving resource is generated only when
`deploy_target = "serving_endpoint"`.

### 8.4.1. Durable Agent Template (`agent-dbos`)

Not part of the plan → act → review family above: `agent-dbos` scaffolds the *orchestration*
of an agent whose runs must survive crashes, redeploys and long human waits. Every LLM call
and tool call is a checkpointed DBOS step; the agent loop is a DBOS workflow; a DBOS queue
bounds concurrency; human approval is a durable `DBOS.recv`; progress streams over SSE with
resumable offsets. See `docs/templates/built-in.md#agent-dbos` for variables and layout.

Template-engine note: a `[[files]]` entry's `condition` is a Jinja2 expression over the
template variables — a bare name (`include_api`) or a comparison
(`database == 'postgres'`, `'claude' in ai_tools`). `agent-dbos` uses this to gate files on
choice variables.

### 8.4.2. Decision Layer (`decision_backend`)

Opt-in on every agent template (`espal agent new --decisions jev|llm`). Adds
`src/<pkg>/decisions/`:

- `questions.toml` — question sets of typed questions mirroring TypeSafe
  Jev's primitives: `choice` (label → description, ≤ 255 options), `noul`
  (yes/no answered as P(yes)), `score` (ordered rubric, ≤ 10 levels).
  Scaffolded with a `[triage]` set (`route`, `side_effects`, `risk`).
  `[settings]` holds the backend, Jev model, `confidence_threshold`,
  `noul_threshold`, and `escalate_on_error`.
- `decide(set, state)` → `{name: Answer(value, confidence, probabilities,
  backend, escalated)}`. With the `jev` backend, answers below the confidence
  threshold are re-asked of the LLM, and a Jev failure escalates everything
  when `escalate_on_error` is on.
- Backends: `jev.py` (`typesafe-sdk`, `TYPESAFE_API_KEY`) and `llm.py` (the
  project's LLM asked for a probability per option — Jev-like, uncalibrated;
  BAML answers through a typed `Decide` function).
- Standard runtime: `agent.py` runs a triage gate before planning (`refuse` /
  `clarify` stop the run; non-autonomous agents stop for confirmation when
  `side_effects` is true). `agent-dbos`: `triage` is a checkpointed DBOS step
  before the loop, and `gate()` stops the run as `refused` / `clarify`.

Overrides: `DECISION_BACKEND`, `DECISION_MODEL`, `DECISION_THRESHOLD`.

### 8.5. Terraform Agent Template (`dabs-tf-agent`)

A distinct agent template for **agentic Infrastructure-as-Code**. Unlike the
plan→act→review chat agents above, the deployed workload here drafts and edits
**Terraform** and proposes every change as a **pull request** — it never runs
`terraform apply`.

```
espal init --template dabs-tf-agent
```

Key differences from the chat-agent templates:

| Aspect | `agent-*` templates | `dabs-tf-agent` |
|---|---|---|
| Deliverable | text response | a Terraform PR (GitHub or Azure DevOps) |
| Side effects | none / tool calls | branch + pull request only — never applies |
| Auth | API key | OBO user (interactive) / managed identity (headless) |
| Dynamic form | scaffold-time prompts | scaffold-time **plus** a runtime change-request form that auto-populates from existing Terraform |
| Model backend | Anthropic / OpenAI / BAML | Databricks Foundation Model endpoint or Anthropic SDK |

Host-specific behavior is selected by the `git_host` choice (`github` /
`azure_devops`); only the relevant org/repo variables are prompted (via the
`when` field), and the single `git_host.py` client renders the correct REST
calls through Jinja. The runtime "dynamic form"
(`forms/change_request.schema.json` + `forms.py`) infers as many attributes as
it can from the repo and request, prompting the human only for what's missing.
Skills follow the agent convention: `[skills] packs = ["default", "agent-dev",
"databricks"]`, installed into the surfaces chosen by `ai_tools`.

Generated structure:

```
my-tf-agent/
├── AGENTS.md / CLAUDE.md / .mcp.json   # assistant orientation + MCP
├── databricks.yml                      # DAB root
├── resources/                          # job (+ optional serving) defs
├── terraform/                          # seed Terraform the agent maintains
├── forms/change_request.schema.json    # dynamic runtime form schema
├── src/my_tf_agent/
│   ├── agent.py        # parse → draft → validate → open PR (never applies)
│   ├── auth.py         # OBO / managed-identity + git-token resolution
│   ├── git_host.py     # GitHub or Azure DevOps branch + PR client
│   ├── terraform.py    # fmt / validate / plan (no apply)
│   ├── llm.py          # HCL drafting (Databricks FM endpoint or Anthropic)
│   ├── forms.py        # builds + auto-populates the change form
│   └── tools/          # change_request, plan_reader -> ToolResult
├── evals/              # offline form/guardrail eval harness
└── tests/
```

## 9. Skills System (`espal skills`)

### 9.1. Overview

`espal skills` manages AI agent skill packs — collections of AI agent skills (slash
commands and agent personas) for tools like Claude Code, Cursor, and GitHub Copilot.

Skills are plain markdown files (source-of-truth) installed into tool-specific
locations. Packs are versioned and distributed via git repositories.

```
espal skills init                 # interactive: pick packs + targets, install
espal skills list                 # list available packs
espal skills list --verbose       # show individual skills within each pack
espal skills add <url>            # register a remote skill pack repository
espal skills sync                 # re-install per espal.toml [skills] config
espal skills sync --update        # fetch latest from remotes first
```

### 9.2. Skill Pack Format

A skill pack is a directory containing a `skills.toml` manifest and markdown files:

```
my-pack/
  skills.toml
  commands/          ← slash commands (one .md per skill)
    deploy.md
  agents/            ← agent personas (one .md per skill)
    data-engineer.md
```

Manifest format (`skills.toml`):

```toml
[pack]
name        = "my-pack"
description = "Description shown in espal skills list"
version     = "1.0.0"

[[skills]]
name        = "deploy"
type        = "command"   # "command" | "agent" | "skill"
file        = "commands/deploy.md"
description = "Deploy to production"
```

### 9.3. Install Targets

Skills are installed into tool-specific directories:

| Target    | Command location                | Agent location                  |
|-----------|---------------------------------|---------------------------------|
| `claude`  | `.claude/commands/<name>.md`    | `.claude/agents/<name>.md`      |
| `cursor`  | `.cursor/rules/<name>.mdc`      | `.cursor/rules/<name>.mdc`      |
| `copilot` | `.github/copilot-instructions.md` (appended)  | same          |
| `generic` | `.ai-skills/commands/<name>.md` | `.ai-skills/agents/<name>.md`   |

Native skills (`type = "skill"`) go to `.claude/skills/<name>/SKILL.md` for `claude`. The other
targets share one copy in `.agents/skills/<name>/SKILL.md`, which Copilot, Cursor, Codex and Genie Code read.

### 9.4. Configuration

User config (`~/.config/espal/config.toml`):

```toml
[skills]
dir = "~/my-org-skills"          # local pack directory

[[skills.remotes]]
name = "my-org"
url  = "https://github.com/my-org/espal-skills.git"
ref  = "main"
```

Project config (`espal.toml`):

```toml
[skills]
packs   = ["default", "my-org"]
targets = ["claude", "cursor"]
```

Template integration (`template.toml`):

```toml
[skills]
packs = ["my-org"]   # suggested packs — shown as hint after espal init
```

### 9.5. Built-in Packs

Espalier ships built-in skill packs embedded in the binary:

**`default`** — General-purpose development skills:
- Commands: `build`, `test`, `lint`, `review-pr`, `commit`
- Agents: `architect`, `code-reviewer`, `common-sense`

**`workflow`** — Working in an Espalier project (installed by every template):
- Skills: `ship-change`, `update-from-template`, `explain-history`

**`databricks`** — Setting a project up on Databricks (installed by the Databricks templates):
- Skills: `first-deploy`

For Databricks itself, use its own skills: `databricks aitools install`.

**`agent-dev`** — AI-agent development skills (suggested by the `agent-*`
templates alongside `default`):
- Commands: `eval`, `trace-review`, `prompt-tune`, `tool-add`
- Agents: `planner`, `prompt-engineer`, `eval-designer`, `safety-reviewer`

### 9.6. Authoring Custom Packs

See [docs/skills-authoring.md](skills-authoring.md) for the complete authoring guide.

Organizations distribute skill packs via git repos:

```bash
# Register a remote pack
espal skills add https://github.com/my-org/espal-skills.git --name my-org

# Install interactively
espal skills init

# Reproducible install via espal.toml
espal skills sync
```

## 10. Agent Environments (`espal agent-env`)

### 10.1. Overview

`espal agent-env` lets a project declare — in one manifest, `espal.agent-env.toml`
at the project root — everything a coding agent needs for a reproducible,
non-interactive dev environment: a devcontainer, credential bootstrap, and a
verify step. It composes with (doesn't replace) `databricks.yml`.

```
espal agent-env init [--dir <path>] [--dry-run]
```

`init` is idempotent: it regenerates every file from the manifest on each run
(never patches by hand) and reports each as created, updated, or unchanged.

### 10.2. Manifest Fields (`espal.agent-env.toml`)

| Section | Field | Required | Description |
|---|---|---|---|
| (root) | `version` | yes | Manifest schema version. Only `1` is supported. |
| `[base]` | `image` | yes | Devcontainer base image. |
| `[base]` | `extra_packages` | no | `apt-get install` targets layered onto the base image. |
| `[base]` | `repos` | no | Repos to clone in `postCreateCommand` (`org/repo` slugs). Defaults to `["self"]`; `"self"` is skipped (already mounted). |
| `[auth]` | `provider` | yes | Only `"databricks-oauth-m2m"` is supported in v1. |
| `[auth]` | `workspace` | yes | Short label; becomes the `.databrickscfg` profile name. |
| `[auth]` | `workspace_host` | yes | Literal `https://...` Databricks workspace URL used for the OAuth token exchange. |
| `[auth.service_principal_env]` | `client_id`, `client_secret` | yes | **Names** of the environment variables holding the service-principal credentials (not the values themselves). |
| `[auth.scope]` | `catalog`, `schema` | yes | The sandbox catalog/schema the service principal is scoped to — least privilege, not the whole workspace. |
| `[[verify.steps]]` | `name`, `run` | yes | An ordered verify step: a label and a shell command. |
| `[[verify.steps]]` | `always` | no | If `true`, the step still runs even if an earlier step failed (default `false`). |
| `[refresh]` | `schedule` | no | `"nightly"`, `"weekly"`, or a raw 5-field cron expression — when the CI workflow rebuilds the base image. |

### 10.3. Generated Structure

```
my-project/
├── espal.agent-env.toml           # manifest (hand-authored)
├── .devcontainer/
│   ├── devcontainer.json        # pinned image, repo clones, env forwarding
│   ├── Dockerfile                # base image + apt packages
│   ├── auth-bootstrap.sh         # Databricks OAuth M2M -> .databrickscfg
│   └── verify.sh                 # runs [[verify.steps]] in order
└── .github/workflows/
    └── agent-env.yml             # rebuilds base image on schedule, runs verify on PRs
```

### 10.4. Worked Example

```toml
version = 1

[base]
image = "mcr.microsoft.com/devcontainers/python:3.12"
extra_packages = ["ripgrep", "jq"]
repos = ["self", "my-org/shared-libs"]

[auth]
provider = "databricks-oauth-m2m"
workspace = "dev"
workspace_host = "https://adb-123.4.azuredatabricks.net"

[auth.service_principal_env]
client_id = "DATABRICKS_CLIENT_ID"
client_secret = "DATABRICKS_CLIENT_SECRET"

[auth.scope]
catalog = "main"
schema = "agent_dev"

[[verify.steps]]
name = "lint"
run = "ruff check ."

[[verify.steps]]
name = "test"
run = "pytest -q"

[[verify.steps]]
name = "cleanup"
run = "rm -rf /tmp/agent-scratch"
always = true

[refresh]
schedule = "nightly"
```

```bash
espal agent-env init
```

### 10.5. Security Note

Scope the service principal to a sandbox catalog/schema (`[auth.scope]`), not
the full workspace — least privilege. `DATABRICKS_CLIENT_ID`/`DATABRICKS_CLIENT_SECRET`
(or whatever env var names the manifest configures) must be provided by the
environment (devcontainer `remoteEnv`/host env, or CI secrets); Espalier never
writes secret values into generated files. See
[docs/usage/agent-env.md](usage/agent-env.md) for the full guide, including
the trust boundary around `verify.steps[].run` (executed as raw shell, same
as `espal.toml`'s `[tasks]`).

## 11. v0.1 Scope

**Ship: `espal init` with built-in templates.**

### What's In

- `espal init` command with interactive prompts
- Built-in templates for Databricks projects
- Template rendering via minijinja (Jinja2 syntax)
- `template.toml` manifest format with variable declarations
- Terminal output (colors, spinners, styled prompts via console/dialoguer)
- `espal.toml` project config
- Native binary installable from GitHub Releases
- Pass-through commands via `espal.toml`

### What's Out (Future)

- `espal add`, `espal switch`, `espal deploy`
- Hooks
- `espal self update`
