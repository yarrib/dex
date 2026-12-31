# CLAUDE.md — Development Rules for Espalier

## What is Espalier

An extensible CLI framework for data project operations — Python packages, Databricks workflows,
and more. 100% Rust, single binary. Extensibility via templates (minijinja) and pass-through
commands (espal.toml config). Distributed as a standalone binary.

See `docs/SPEC.md` and `docs/ARCHITECTURE.md`.

## Architectural History

Before making non-trivial changes, consult `.context/wiki/INDEX.md` — a linked
knowledge graph of every significant decision, feature, and fix, grouped by
functional area, with cross-file coupling ("co-change") clusters. It explains
*why* the code looks the way it does. Start at `.context/USER_MANUAL.md`.

Refresh it with `espal context sync` (the deterministic Rust engine) or the
`/project-memory-engine` skill.

## Build Commands

```bash
# Build
cargo build                      # build all crates
cargo build --release            # release build (produces target/release/espal)

# Test
cargo test                       # run all Rust tests

# Lint & format
cargo clippy -- -D warnings      # lint (treat warnings as errors)
cargo fmt --check                # format check
```

## Repository Structure

```
crates/espal-core/    Rust library. All business logic. No UI, no terminal output.
crates/espal-cli/     Binary crate. CLI (clap), interactive prompts (dialoguer), terminal output (console).
crates/espal-py/      PyO3 bindings. Optional thin FFI layer for Python interop (not required).
crates/espal-sandbox/ Creates projects in the browser (WebAssembly) for docs/sandbox.md. Not released.
templates/          Built-in templates. Embedded at compile time via include_dir.
docs/               Specification and architecture documents.
```

## Architectural Rules

1. **espal-core has no UI.** No terminal colors, no prompts, no spinners. It returns data;
   the CLI layer renders it. This keeps the core testable and reusable.

2. **espal-cli owns all user interaction.** Prompts (dialoguer), output formatting (console),
   progress indicators (indicatif), error display — all in `crates/espal-cli/`.

3. **espal-py is optional.** It exists for backwards compatibility but is not required.
   The primary distribution is the native `espal` binary from espal-cli.

4. **Pass-throughs are config-driven.** Defined in `[passthrough]` in `espal.toml`.
   They delegate to external CLIs via `std::process::Command`.

5. **Extensibility via templates and config.** Orgs customize Espalier through:
   - Custom templates (directory or remote git repos)
   - Pass-through commands in `espal.toml`
   - Standards files for variable pre-fills
   No plugin system or code-based extension needed.

6. **Config is TOML.** Project config is `espal.toml`. Template manifests are `template.toml`.
   User config is `~/.config/espal/config.toml`. No YAML, no JSON for config.

7. **Templates use Jinja2 syntax.** Rendered by minijinja in Rust. File extension `.j2`
   for template files. Familiar to Python users.

8. **Errors are propagated, not panicked.** Use `thiserror` in espal-core, `?` for propagation.
   No `unwrap()` or `expect()` in library code.

## Coding Conventions

### Rust

- Edition 2024, target stable Rust
- `thiserror` for error types in espal-core, never `anyhow`
- `#[must_use]` on functions that return values callers shouldn't ignore
- Public API types in `lib.rs`, implementation in submodules
- Tests in the same file (`#[cfg(test)] mod tests`), integration tests in `tests/`
- No `unwrap()` or `expect()` in library code — propagate errors with `?`
- Prefer `&str` over `String` in function parameters where ownership isn't needed
- `clap` with derive macros for CLI argument parsing
- `dialoguer` for interactive prompts
- `console` for terminal styling

## Adding a New Subcommand

1. Add core logic to `crates/espal-core/src/` (new module or extend existing)
2. Expose via `espal-core`'s public API in `lib.rs`
3. Add clap command in `crates/espal-cli/src/commands/`
4. Register in `crates/espal-cli/src/main.rs`
5. Add tests at each layer
6. Update `docs/SPEC.md` with the command's interface

## Release Process

Releases are tag-driven. Because main is protected, version bumps go through a PR.
The flow is two steps — one command, then a merge:

```bash
# 1. From an up-to-date main, open a release PR (branches, bumps, pushes, opens PR):
make bump-patch        # 0.x.y -> 0.x.(y+1)   (fix:/chore:/refactor:/docs:/test:)
make bump-minor        # feat:
make bump-major        # BREAKING CHANGE

# 2. Review and merge the PR.
```

Merging the PR fires `.github/workflows/tag-on-merge.yml`, which detects the new
version in `crates/espal-cli/Cargo.toml`, pushes the `vX.Y.Z` tag, and dispatches
`release.yml` (build binaries + changelog + GitHub Release). No manual tagging.

`make tag-release` remains as a manual fallback to tag `main` HEAD by hand.

## Git Workflow

- **main is protected.** Never push directly to main.
- **All work goes on branches.** Branch from main: `feat/`, `fix/`, `chore/`, `docs/`.
- **PRs are required.** All CI checks must pass before merging.
- **One logical change per PR.** Keep PRs small and focused.

## Commit Conventions

- Prefix: `feat:`, `fix:`, `refactor:`, `docs:`, `test:`, `chore:`
- Scope is optional: `feat(core):`, `fix(cli):`
- Imperative mood: "add template rendering" not "added template rendering"
- One logical change per commit

## Distribution

The primary distribution is a single native binary. No Python runtime required.

```bash
# Install from source
cargo install --path crates/espal-cli

# Or build release binary
cargo build --release
# Binary at: target/release/espal
```
