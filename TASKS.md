# Espalier — Task Backlog

## In Progress

_(nothing active)_

## Backlog

### Features

- [ ] Remote trait sources — `[traits.remotes]` in `espal.toml`/user config (prerequisite for `espal.lock`)
- [ ] `espal.lock` — reproducible trait & skill resolution (see `docs/internal/prd-espal-lock.md`); `espal update` already records the template's resolved commit SHA in `.espal/manifest.toml`, a step toward this
- [ ] `espal update --smart` — LLM-assisted reconciliation for conflicted hunks (seam left in `update::plan`)
- [ ] WASM Compatibility — compile `espal-core` to `wasm32-unknown-unknown` (see `docs/internal/prd-ai-ready-scaffolding.md`)
- [ ] Context-Map: populate `tasks` from scaffolded `espal.toml` at write time
- [ ] MCP: `apply_trait` tool (expose `espal add` via MCP)

### Infrastructure

- [ ] Docs: update to reflect native binary distribution (remove any remaining PyO3/maturin references)

## Done

- [x] Initial Rust core — template engine, config, file I/O (`espal-core`)
- [x] Native binary CLI (`espal-cli`) — `espal init`, `espal add`, `espal skills`, `espal templates`, `espal mcp`, `espal run`
- [x] `espal update` — re-apply template changes via 3-way merge; `.espal/` state (manifest/history/baseline cache) written at init; deterministic offline merge with git conflict markers, remote latest-tag/SHA resolution, and `pre_update`/`post_update` hooks
- [x] `dabs-platform` — profile-driven Databricks Asset Bundle template (presets: `data_eng`, `mlops`, `agents`, `extraction_agents`); supersedes `dabs-package`/`dabs-etl`/`dabs-ml`/`dabs-aiagent`
- [x] `default`, `python-package`, `dabs-package`, `dabs-etl`, `dabs-ml`, `dabs-aiagent` templates
- [x] Multi-variable scaffolding — all manifest variables prompted interactively
- [x] `espal.toml` written by `espal init` (unblocks `espal add`)
- [x] `espal templates list/show` — discover built-in and remote templates
- [x] Skills system — `espal skills init/list/add/sync`, pack manifests, multi-target install
- [x] Traits system — `espal add <trait>`, embedded `ci-github` and `docker` traits
- [x] `notebook` built-in trait — `espal add notebook` adds a Databricks notebook (percent format)
- [x] MCP server — `espal mcp serve`, `.mcp.json` wiring, full `scaffold_project`, `get_template_variables`, `list_templates` tools
- [x] MCP client wiring — `espal mcp install` writes/merges config for claude-code, claude-desktop, cursor, vscode/copilot, codex, zed, antigravity; install.sh hook
- [x] User config — `~/.config/espal/config.toml` + `espal.toml`, remote template sources, presets, standards
- [x] Devcontainer + ai-dev-kit integration — profile-based skill setup, `scripts/setup_dev_kit.sh`
- [x] GitHub Releases — `install.sh`, platform binaries (linux x86_64/aarch64, macos x86_64/aarch64)
- [x] Docs site — mkdocs-material, versioned with mike, GitHub Pages
- [x] CI/CD — `ci.yml`, `release.yml` (cross-compiled musl), `docs.yml`
- [x] `dabs-dashboard`, `dabs-genie-space`, `databricks-app-streamlit` templates
- [x] `databricks-app-react` template — Databricks Apps + Next.js (TypeScript, App Router)
- [x] Context-Map Generation — `.context-map.json` written after `espal init` for AI agent consumption
