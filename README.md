# Espalier

**Projects that grow in the right direction.**

<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/images/espalier-still.svg">
  <img src="docs/images/espalier.svg" alt="An apple tree growing along a wire frame, its branches following the wires until they fill with leaves and fruit">
</picture>

An espalier (es-PAL-yer) is a tree trained along a frame. Espalier does that for
data projects: a template sets the shape, `espal init` starts a project from it,
and `espal update` keeps it in line as the template changes, without overwriting
your team's own edits. The command is `espal`.

[Read the story and the docs](https://yarrib.github.io/espalier/).

100% Rust. Single binary. No runtime required.

## Install

```bash
curl -sSf https://raw.githubusercontent.com/yarrib/espalier/main/install.sh | sh
```

Auto-detects your platform and downloads the right binary from GitHub Releases.

## Use it with your coding agent

```bash
espal setup    # Claude Code, Copilot, Cursor, Codex or Genie Code
```

This adds Espalier's MCP server and a skill to your project. Then ask your agent to
"start a new Databricks project with Espalier". [More](docs/usage/setup.md).

## Quick Start

```bash
# Scaffold a new Databricks Asset Bundle
espal init --template dabs-package --dir my_project

# Later: pull in template changes, keeping your edits
espal update --dir my_project

# Add pass-throughs and custom templates via espal.toml
cat espal.toml
```

```toml
[passthrough.db]
command = "databricks"
description = "Databricks CLI"

[passthrough.tf]
command = "terraform"
description = "Terraform"
```

```bash
espal db clusters list    # → databricks clusters list
espal tf plan             # → terraform plan
```

See [Extending Espalier](docs/extending.md) and [Building Org Templates](docs/templates/org-templates-guide.md) for how to share templates and pass-throughs across your team, or jump straight to the runnable [`examples/`](examples/README.md) for a complete org setup you can copy.

To get template updates as pull requests on a schedule, run `espal add update-agent`.
See [Scheduled updates](docs/usage/update-agent.md).

## Development

Requires [Rust](https://rustup.rs/) stable.

```bash
git clone https://github.com/yarrib/espalier
cd espalier
cargo build
cargo test
```

Common targets:

| Target | What it does |
|--------|-------------|
| `make build` | `cargo build` |
| `make test` | `cargo test` |
| `make lint` | `cargo clippy -- -D warnings` |
| `make fmt` | `cargo fmt` |
| `make fmt-check` | Format check without writing |
| `make clean` | Remove build artefacts |
| `make docs-serve` | Serve docs at localhost:3000 |

See [docs/SPEC.md](docs/SPEC.md) and [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for
full specification and architecture.

## Upgrading from dex

Espalier was called dex up to v0.8.0. Existing projects and config keep working;
see [Upgrading from dex](docs/installation.md#upgrading-from-dex).

## License

MIT
