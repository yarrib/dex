---
name: espal
description: Start, update and extend projects with Espalier (the `espal` command). Use when creating a new Python package, Databricks bundle, data pipeline, app or AI agent project, when a project has an espal.toml or .espal/ folder, or when asked to add CI, Docker or scheduled updates to one, or bring in template changes.
---

# Espalier

Espalier starts projects from templates and keeps them up to date as the templates
change. A project made with it has an `espal.toml` and a `.espal/` folder.

If the `espal` MCP tools are available, use them for listing templates and creating
projects. Otherwise use the commands below. `espal <command> --help` is the authority
on options.

## Start a project

Prefer a template over writing project files by hand. The team's own templates come first.

1. `espal templates list` shows what's available.
2. `espal templates show <name>` shows its variables.
3. Write the answers to a TOML file, one `variable = value` per line. Ask the user about
   anything you can't work out, such as workspace addresses, catalogs or cloud.
4. Create it. Without `--no-prompt` the command waits for keyboard input.

```bash
espal init --template <name> --dir <new-folder> --standards answers.toml --no-prompt
```

Use a new or empty folder. For an AI agent project, use
`espal agent new --sdk anthropic|openai|baml|pydantic-ai --decisions none --dir <new-folder> --no-prompt`.

## Bring in template changes

1. Commit or stash first, so the update can be undone.
2. `espal update --dry-run` lists what would change. Show the user.
3. `espal update --no-prompt` applies it. Local edits are kept.
4. Look for `<<<<<<<` markers. The command succeeds even with conflicts, so check. Resolve
   each one keeping the intent of both sides, and ask the user if they disagree.
5. Run the project's tests.

## Add to a project

`espal add --list` shows what can be added, such as CI, Docker and scheduled updates.
Preview with `espal add <name> --dry-run`, then run `espal add <name> --no-prompt`.

## Work in a project

If `espal.toml` has tasks under `[tasks]`, run them with `espal run <task>`
rather than guessing the commands.

## Rules

- Commit the `.espal/` folder. Never edit or delete it: updates depend on it.
- Fix a problem that affects every project in the template, not in each project.
- Ask before running a task that deploys.
