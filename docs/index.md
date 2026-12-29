# Espalier

**Espalier** is an opinionated CLI framework for data project operations. It scaffolds Python packages, Databricks Asset Bundles, and AI agent projects — and can be extended by teams to wrap their own tooling.

100% Rust. Single binary. No runtime required.

## Install

```bash
curl -sSf https://raw.githubusercontent.com/yarrib/dex/main/install.sh | sh
```

Auto-detects your platform and downloads the right binary from [GitHub Releases](https://github.com/yarrib/dex/releases).
See [Installation](installation.md) for manual install, Windows, and build-from-source options.

## 30-second example

```bash
# Scaffold a new Databricks Asset Bundle project
espal init --template dabs-package --dir my_project

# Scaffold a plain Python package
espal init --template default --dir my_package

# Non-interactive (use all defaults)
espal init --template dabs-package --no-prompt --dir my_project
```

## What Espalier generates

For a `dabs-package` project:

```
my_project/
├── src/my_project/
│   ├── __init__.py
│   └── main.py          # entry point with argparse
├── resources/
│   └── my_project_job.yml   # DABs job definition
├── notebooks/
│   └── exploration.py   # Databricks notebook
├── tests/
│   ├── __init__.py
│   └── test_my_project.py
├── databricks.yml       # bundle config (dev/staging/prod targets)
├── pyproject.toml       # project config
├── espal.toml             # espal project config
├── README.md
└── .gitignore
```

## Next steps

- [Installation](installation.md) — install from GitHub Releases or build from source
- [Usage: espal init](usage/init.md) — all options and templates
- [Templates](usage/templates.md) — template reference
- [Set up Espalier for your org](../examples/README.md) — runnable example: org templates, config, standards, presets
- [Building Org Templates](templates/org-templates-guide.md) — author and share templates with your team
