---
name: explain-history
description: Find out why code is the way it is, from project memory, git history and the project's template. Use when asked "why is it like this", "who decided this" or "can we remove this", and before changing or deleting code that looks odd, redundant or wrong.
---

# Why is it like this?

Odd code is often there for a reason. Find the reason before changing it.

## Where to look, in order

1. **Written-down reasons.** Comments next to the code, `AGENTS.md`, and any `docs/` folder.
2. **`espal context why <file>:<start>-<end>`**, or the `explain_code` MCP tool. It gives the commits
   behind those lines, whether the template wrote them, and what usually changes with the file. If
   neither is available, use the git commands below.
3. **Project memory.** If `.context/wiki/INDEX.md` exists, search `.context/wiki/` for the file or
   function name and open the notes that match. Each note covers one commit, and lists files that
   tend to change together.
4. **Git history**, for what that leaves open.
   - `git log -L <start>,<end>:<file>`: every change to those lines
   - `git log -S '<text>' --oneline`: when some text was added or removed
   - `git log --follow --oneline -- <file>`: the file's history, through renames
   - `git show <commit>`: the full change. What else changed with it is often the best clue.
5. **The pull request**, if the commit message has a number such as `(#42)`:
   `gh pr view 42 --comments`. The discussion holds reasons that the code doesn't.
6. **The template.** `.espal/baseline.json` holds each file as the template wrote it. If the code
   is in there, nobody on this project chose it: the reason is in the template. A fix that every
   project needs belongs there too.

Stop when you have a reason that explains the code. In a shallow clone the history is cut short, so
run `git fetch --unshallow` or say so.

## Answer

Give the reason first, then the evidence: the commit, pull request or note, with its date.

Keep what you found apart from what you think:

- **Found:** "Added in a1b2c3d to stop duplicate rows when a job is retried."
- **Guess:** "I found no recorded reason. It looks like a workaround for an old API."

If nothing explains it, say so. Never make up a reason.

## Before changing it

1. Check whether the reason still holds. The bug may be fixed, or the old version gone.
2. If it holds, keep the behavior and tell the user what the change would break.
3. If it doesn't, say why, and put that in the commit message for the next person who asks.
