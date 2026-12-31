---
name: ship-change
description: Take a finished code change from "it's written" to "it works" in a project with an espal.toml. Tests, lints, checks the bundle, deploys to dev and confirms the result. Use when asked to ship, deploy, release, try out or verify a change, or before saying one is done.
---

# Ship a change

The commands come from the project, not from this file. Read `[tasks]` in `espal.toml`, and the
rules in `AGENTS.md`. Run a task with `espal run <name>`, or run its command directly if `espal`
isn't installed. Skip a step whose task doesn't exist, and say that you skipped it.

## 1. Check it locally

1. Look at `git status` and `git diff`. Know what is changing, and leave unrelated edits alone.
2. Format, lint, check types and test. Fix what fails. Never delete, skip or loosen a test to
   make it pass.
3. If nothing tests the change, add a test that fails without it.

For a project that isn't deployed, such as a Python package, build it and stop here.

## 2. Check the bundle

If there is a `databricks.yml`:

1. Run the `validate` task. Read the warnings too.
2. Run `databricks bundle plan` to list what the deploy would create, change or delete.
3. A delete or a recreate can lose data or break a link that someone uses. Tell the user before
   going further.

If it has never been deployed, use the `first-deploy` skill instead of the next step.

## 3. Deploy to dev

1. Ask before deploying, unless the user already asked for it. Name the target and workspace.
2. Run the `deploy` task. It uses the default target, which should be `dev`. Check in
   `databricks.yml`.
3. Never deploy to staging or prod unless the user names that target.

## 4. Confirm that it works

A deploy that succeeds only proves that files were uploaded.

1. Run what changed, with the `run` task or `databricks bundle run <key>`. The command waits, and
   fails if the run fails. Runs use compute, so ask first if it's large or slow.
2. Look at the result: the rows in the table, the model version, or the page the app shows.
3. If it fails, read the error from the run, fix the cause, and start again from step 1.

`databricks bundle summary` lists what was deployed, with links.

## 5. Report

Say what changed, which checks passed, what ran in dev and what you saw. Say what you skipped or
couldn't check. Commit or open a pull request only if asked.
