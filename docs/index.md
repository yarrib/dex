# Espalier

**Projects that grow in the right direction.**

<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="images/espalier-still.svg">
  <img src="images/espalier.svg" alt="An apple tree growing along a wire frame, its branches following the wires until they fill with leaves and fruit">
</picture>

An espalier (es-PAL-yer) is a tree trained along a frame. The frame doesn't grow
the tree. It gives the tree a good shape, and regular tending keeps it that way.

Espalier does that for data projects. It's a single command-line tool, `espal`.

## The story

Picture a data platform team with one really good project. It has a tidy Databricks
bundle, tests that run, and separate dev, staging and prod targets. Everyone asks
for a copy, so the team turns it into a template.

**Day one is great.** Every new project starts from the same good place.

**By month six, there are twenty projects.** The platform team improves the job
setup and moves to a newer runtime. New projects get the changes, but the twenty
that already exist don't. Each one has been edited by the people who own it, so
nobody can just copy the new files over the top. Someone starts a spreadsheet.

**By year two, there are twenty different standards.** The template describes how
projects used to start, not how they look now.

Generating a project was never the hard part. Keeping it in shape was.

## How Espalier helps

| In the garden | In your project | Command |
|---|---|---|
| The frame | A template your team owns | |
| Planting | Start a project from the template | `espal init` |
| Tending | Bring in template changes and keep local edits | `espal update` |
| A regular gardener | A scheduled agent that opens update pull requests | `espal add update-agent` |

`espal update` compares three things: the template as it was when you last used it,
the template now, and your project. Changes that don't overlap merge on their own.
Where you and the template changed the same lines, you get normal git conflict
markers and you decide.

The template sets the direction, but the project is still yours.

## Why not just the Databricks CLI?

Use both. `databricks bundle init` starts a bundle from a template, and
`databricks bundle deploy` ships it. Espalier covers the time in between and after:
it keeps existing projects up to date with their template. It also does the same
for work that isn't a bundle, such as Python packages and AI agents.

See [Why Espalier?](why-espal.md) for more comparisons.

## Works wherever you do

Espalier is one file with nothing else to install: no Python and no package
manager. The same command runs on a Linux or macOS laptop, in a CI job or in a
locked-down container. Built-in templates are inside the binary, so generating the
project files needs no network.

## Try it

Make a project in the [sandbox](sandbox.md), look through its files and download it. There's nothing to
install.

## Install

```bash
curl -sSf https://raw.githubusercontent.com/yarrib/espalier/main/install.sh | sh
```

See [Installation](installation.md) for manual downloads and building from source.
Coming from dex? See [Upgrading from dex](installation.md#upgrading-from-dex).

## Try it

```bash
# Start a Databricks bundle
espal init --template dabs-package --dir my_project

# Later, from inside the project: preview template changes, then apply them
cd my_project
espal update --dry-run
espal update
```

## Next steps

- [Quickstart](quickstart.md) — your first project, step by step
- [espal update](usage/update.md) — how the merge works
- [Scheduled updates](usage/update-agent.md) — update pull requests on a schedule
- [espal init](usage/init.md) — all options and templates
- [Templates](usage/templates.md) — template reference
- [Set up Espalier for your org](../examples/README.md) — runnable example: org templates, config, standards, presets
- [Building Org Templates](templates/org-templates-guide.md) — author and share templates with your team
