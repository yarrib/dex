# espal context

Find out why code is the way it is. `why` answers for one file or line, straight from git.
`sync` builds project memory: notes on every significant commit, for people and coding agents to
browse.

Both work in any git repository, not only ones made from a template.

## Why is this here?

```bash
espal context why src/pipeline.py          # a whole file
espal context why src/pipeline.py:42       # one line
espal context why src/pipeline.py:42-60    # a few lines
```

For example:

```text
src/pipeline.py, line 42

8f2c1ab 2026-03-04  fix: drop repeated events (#31)
    Ada
    The source resends events after a timeout, so the same ID can arrive twice.

1d09e7c 2026-01-15  feat: load events
    Ada
```

It shows:

- **The commits behind the code**, newest first, with the reasons in their messages. The commit that
  added it is always included. Use `--limit` to see more or fewer.
- **Whether the template wrote it.** If a line is exactly what your template generated, nobody on
  your project chose it, and the reason is in the template.
- **Files that often change with it**, when you ask about a whole file.

Line numbers are the ones in your editor, even with changes you haven't committed.

The answer is only as good as your commit messages. If a commit doesn't give a reason, neither can
this.

Coding agents get the same answer from the [`explain_code` MCP tool](mcp.md).

## Build project memory

```bash
espal context sync
```

This writes to `.context/`:

- `wiki/INDEX.md`: the list of notes, grouped by the part of the code they changed
- `wiki/<commit>-<title>.md`: a note for each commit, linked to related ones
- `USER_MANUAL.md`: how to read it

Commit the folder so that your team and their agents share it. Run it again to add notes for new
commits. Notes you've edited are kept, unless you use `--rebuild`.

Releases, dependency bumps and CI changes are left out. Add `--all` to include them.

## Choose the areas

Commits are grouped by the folders they change. `src/`, `packages/` and similar folders are opened
up, so `src/shop/orders/` and `resources/` each get an area. Tests, docs and CI are grouped
separately, and code that's gone goes under "Removed code".

To group by what the code does instead, list your areas in `espal.toml`:

```toml
[[context.areas]]
name = "Ingestion"
paths = ["src/shop/ingest", "resources/ingest.job.yml"]
scopes = ["ingest"]        # commits like "fix(ingest): ..."

[[context.areas]]
name = "Reports"
paths = ["src/shop/reports", "dashboards"]

[[context.areas]]
name = "Docs and CI"
paths = ["docs", ".github"]
background = true          # only for commits that change nothing else
```

The most specific path wins, and `"."` matches everything. Anything you don't list goes under
"Other code".

Then run `espal context sync` to regroup the index. Notes that already exist keep the area written
in them, unless you use `--rebuild`, which also replaces your edits.

## Publish it

`espal context export` turns project memory into pages for an [mdBook](https://rust-lang.github.io/mdBook/)
site, with an interactive graph.
