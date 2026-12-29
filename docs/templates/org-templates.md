# Org Template Registries

Teams can publish their own templates and share them across the org via a shared directory
or git repository. Users reference them the same way as built-in templates.

## How it works

1. Create a directory of templates following the [authoring guide](authoring.md)
2. Distribute the directory (git repo, shared filesystem, etc.)
3. Users point Espalier at the templates via `~/.config/espal/config.toml`

No package manager, no Python, no runtime required.

---

## 1. Create the template directory

```
acme-espal-templates/
├── acme-etl/
│   ├── template.toml
│   └── files/
│       ├── espal.toml.j2
│       ├── pyproject.toml.j2
│       ├── README.md.j2
│       └── src/
│           └── {{ project_name }}/
│               └── pipeline.py.j2
└── acme-ml/
    ├── template.toml
    └── files/
```

Templates follow the same format as built-in templates. See the [authoring guide](authoring.md).

---

## 2. Distribute

Host the templates in a git repository, or sync the directory to a shared
location your team can reach.

---

## 3. Configure Espalier to find the templates

### Per-user, local directory

Point `~/.config/espal/config.toml` at a directory of templates. `dir` is a
single path string (not a list, and not `paths`):

```toml
[templates]
dir = "~/acme-espal-templates"
```

Now all `espal` commands on this machine can use the org templates.

### Per-user, remote git repo

Let Espalier own the clone. It clones each repo into its cache
(`~/.cache/espal/templates/<name>`) on first use and `git pull`s it on later
runs, so engineers never clone or update by hand:

```toml
[[templates.remotes]]
name = "acme-templates"
url  = "https://github.com/acme/acme-espal-templates.git"
ref  = "main"   # optional: branch, tag, or commit
```

You can list `dir` and one or more `[[templates.remotes]]` together.

### Per-project

Keep templates inside a project repo and opt in from its `espal.toml`. Espalier does
not auto-scan `./templates/`, so name the directory explicitly:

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

---

## User experience

After configuring the templates path, users have all built-in templates plus the org templates:

```bash
espal init --template default       # built-in
espal init --template dabs-package  # built-in
espal init --template acme-etl      # org template
espal init --template acme-ml       # org template
```

If an org template name conflicts with a built-in, the org template takes precedence.

---

## Versioning org templates

With a remote, pin a tag or commit via `ref` so everyone resolves the same
templates:

```toml
[[templates.remotes]]
name = "acme-templates"
url  = "https://github.com/acme/acme-espal-templates.git"
ref  = "v1.2.0"
```

With a local `dir`, pin in your team's setup instructions instead:

```bash
git clone --branch v1.2.0 https://github.com/acme/acme-espal-templates ~/acme-espal-templates
```

## Monorepo pattern

If templates live in a monorepo alongside other tooling, point `dir` at the
subdirectory:

```toml
# ~/.config/espal/config.toml
[templates]
dir = "~/acme-platform/espal-templates"
```

---

## A runnable example

[`examples/`](../../examples/README.md) contains a complete worked setup: a
sample `acme-espal-templates` repo with a working `acme-etl` template, plus
example `config.toml`, `standards.toml`, `presets.toml`, and project `espal.toml`
files you can copy.
