# Scheduled updates

`espal add update-agent` adds a GitHub Actions workflow that runs on a schedule,
follows a directive you write, and opens a pull request. It never merges.

```bash
espal add update-agent
```

It asks three questions:

| Question | Choices |
|---|---|
| What to keep up to date | `project`: this project, from the template it was generated from. `templates`: the templates in this repo. |
| How often | `weekly` (Monday), `daily` or `monthly`, at 05:23 UTC |
| Directive | What the agent should do, in plain language |

For `templates` it also asks which directory holds the template folders.

It writes two files:

- `.github/espal-agent.md`: the directive and rules. Edit it any time; the next run uses it.
- `.github/workflows/espal-agent.yml`: the schedule and steps.

## What each run does

**Project:** runs `espal update`. If that changed anything, the agent resolves
conflicts using your directive. If conflicts remain, the pull request opens as a
draft and lists them.

**Templates:** the agent edits the templates to match your directive, for example
"Stay on the newest Databricks LTS runtime and matching Python version." The run
then generates a project from every template, and stops without a pull request if
one fails.

A template repo needs a minimal `espal.toml` before you add the agent:

```toml
[project]
name = "acme-templates"
```

## Setup in GitHub

1. **Allow pull requests:** in Settings → Actions → General, turn on "Allow GitHub
   Actions to create and approve pull requests".
2. **Add `ANTHROPIC_API_KEY`** as a repository secret. It is required for
   `templates`. A `project` works without it, but you resolve conflicts yourself.
3. **Optional: add `ESPAL_AGENT_TOKEN`,** a fine-grained token with write access to
   contents, pull requests and workflows. You need it if your template includes
   files in `.github/workflows/`, or if you want CI to run on these pull requests.
   GitHub's built-in token can do neither.

Use the Actions tab → "Espalier agent" → "Run workflow" to try it straight away.

## Limits

- The project's template must be built in or in a git remote the runner can clone.
  A template from a local directory isn't available in GitHub Actions.
- The agent can read and edit files, but it can't run commands or push. Its edits
  reach your default branch only when someone merges the pull request.
