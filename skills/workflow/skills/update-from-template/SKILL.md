---
name: update-from-template
description: Bring the latest template changes into a project made with Espalier (it has a .espal/ folder), including resolving conflicts and testing the result. Use when asked to update, sync or upgrade the project from its template, when an espal update left conflict markers, or when a template update pull request needs work.
---

# Update from the template

`espal update` merges three versions of each file: the template as it was, the template now, and
the project's own. Changes on only one side apply cleanly. Changes to the same lines conflict.

If the `espal` MCP tools are available, use `preview_update` and `apply_update`. Otherwise use the
commands below.

## 1. Prepare

1. Run `git status`. If there is uncommitted work, ask the user to commit or stash it, so that the
   update can be undone.
2. Run the tests. If they already fail, tell the user, so the update doesn't get the blame.
3. Work on a branch.

## 2. Preview

Run `espal update --dry-run`. Tell the user in a few lines what would change and why it matters,
then ask before applying it. If it says the project is up to date, stop.

## 3. Apply

Run `espal update --no-prompt`. It uses the default for any new template question, so tell the
user which ones it answered.

**It succeeds even when there are conflicts.** Always search for them:

```bash
grep -rn '^<<<<<<< ' . --exclude-dir=.git --exclude-dir=.venv --exclude-dir=node_modules
```

## 4. Resolve conflicts

The first half of each block is the project's version and the second is the template's. For each:

1. Find out why the project's side is there. `git log -L <start>,<end>:<file>` shows its history.
2. Keep the intent of both sides. Usually that means the template's new structure with the
   project's own values in it.
3. If the two really disagree, show the user both and ask. Don't pick one silently.

Then read the notices that the update printed. They cover files it kept, skipped or couldn't
merge, such as one the template deleted and the project changed.

## 5. Check and hand over

1. Search for markers again. There should be none.
2. Run install, lint, tests and `validate`, using the tasks in `espal.toml`.
3. Commit everything together, **including `.espal/`**. Without it, the next update starts from the
   wrong place. Never edit that folder by hand.
4. Report what came in, how you resolved each conflict, and what the checks said.

Don't deploy as part of an update. That's a separate decision for the user.

To undo it all before committing: `git restore .`, then delete the new files that the update listed.
