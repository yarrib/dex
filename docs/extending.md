# Extending Espalier

Espalier is designed to be extended by teams through configuration and custom templates.
No code is required — everything is driven by `espal.toml` and a templates directory.

## Pass-through commands

The most common extension: expose an external CLI as a `espal` subcommand, forwarding
all arguments and inheriting stdin/stdout/stderr for full interactivity.

Add pass-throughs to `espal.toml` at your project root:

```toml
[passthrough.db]
command = "databricks"
description = "Databricks CLI"

[passthrough.tf]
command = "terraform"
description = "Terraform"

[passthrough.az]
command = "az"
description = "Azure CLI"
```

Your team now has:

```bash
espal db clusters list               # → databricks clusters list
espal tf plan                        # → terraform plan
espal az account show                # → az account show
```

Pass-throughs appear in `espal --help` and forward `--help` to the target command.

## Custom templates

Add custom templates to a directory and tell Espalier where to find them.

### Per-user (global)

In `~/.config/espal/config.toml`, point at a local directory of templates
(a single path string under `dir`):

```toml
[templates]
dir = "~/acme-espal-templates"
```

Or have Espalier clone and update one or more git repos for you:

```toml
[[templates.remotes]]
name = "acme-templates"
url  = "https://github.com/acme/acme-espal-templates.git"
ref  = "v1.2.0"   # optional: branch, tag, or commit
```

### Per-project

Keep templates inside a project (e.g. a monorepo) by opting in from that
project's `espal.toml`. Espalier does not auto-scan `./templates/`, so name the
directory explicitly:

```
my-project/
├── espal.toml          # [templates] dir = "templates"
└── templates/
    └── acme-etl/
        ├── template.toml
        └── files/
```

```toml
# espal.toml
[templates]
dir = "templates"
```

Then use them like any built-in template:

```bash
espal init --template acme-etl --dir my_pipeline
```

See the [Template Authoring Guide](templates/authoring.md) for the full template format,
and [Org Template Registries](templates/org-templates.md) for how to share templates
across a team. For a complete, runnable org setup — a sample templates repo plus
config, standards, and presets files — see [`examples/`](../examples/README.md).

## Org-wide espal.toml

For teams, check a `espal.toml` into your project repos with shared pass-throughs
and task definitions:

```toml
[project]
name = "my-project"

[passthrough.db]
command = "databricks"
description = "Databricks CLI"

[tasks.deploy-dev]
command = "databricks bundle deploy --target dev"
description = "Deploy to dev"

[tasks.deploy-prod]
command = "databricks bundle deploy --target prod"
description = "Deploy to prod"
```

All engineers on the project get the same commands — no individual setup required
beyond having `databricks` on their `PATH`.
