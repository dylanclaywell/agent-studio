---
name: ship-slice
description: Commit the current spec slice after the user approves. Drafts a commit message for the whole change, asks before committing, marks the slice done in the spec, and stops before the next slice. Never pushes.
---

# Ship the slice

Anything the user added: $ARGUMENTS

## 1. Look at everything

Run `git status` and `git diff` and account for the whole uncommitted change, not only the latest edit. If it holds work that isn't part of this slice, name it and ask whether it belongs in this commit.

Confirm the gate was green for this exact change. If anything changed since it last ran, run it again.

## 2. Mark the slice done

Find the spec in `.claude/specs/` and the current slice (the first `### [ ] Slice N`). Check whether the spec is tracked by git: `git ls-files --error-unmatch <spec path>`.

- **Tracked:** change the slice's heading to `### [x] Slice N — title` now, so the tick goes into this commit.
- **Not tracked (ignored or untracked):** tick it after the commit, and leave the spec out of the commit without comment.

## 3. Draft the message

Follow the repository's commit conventions from its CLAUDE.md: format, body length, trailers. If it names none, use Conventional Commits (`feat: …`, `fix: …`) with a short subject and at most one paragraph of body explaining why. Don't add a `Co-Authored-By` or any other trailer the repository doesn't ask for.

## 4. Ask, then commit

Show the files to be committed and the drafted message, and ask the user to approve the commit with that message or give changes. Ask right before committing, every time: approval for an earlier slice doesn't carry over.

On approval, stage the files named and commit. If the message holds double quotes, write it to a temporary file and use `git commit -F <file>`. Check the result with `git log -1 --format=%s`.

If the slice changes the state of a backlog task, and the repository keeps one with a tool such as drbacklog, ask whether to update it as part of this slice.

## 5. Stop

Report the commit (hash and subject) and the next unchecked slice, if any. Then stop and wait: don't start the next slice until the user says so. Never push. Leave the branch ahead of its remote; the user pushes, and in Agent Studio merges with the app's Merge action.
