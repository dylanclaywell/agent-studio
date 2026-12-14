---
name: review-slice
description: Review the uncommitted change for the current spec slice before it goes to the user. Read-only. Checks the diff against the slice, the spec and the repository's CLAUDE.md, and reports Critical, Warning and Passed findings.
---

# Review the slice

Anything the user added: $ARGUMENTS

Review the current slice as a senior developer would, before the user sees it. This is a read-only judgement of the diff. `agent-studio:build-slice` has already run the gate, so don't run it again here.

## 1. Read the change

Look at the whole uncommitted change: `git status` and `git diff`, including untracked files. Where a change affects callers, look at them too, with a code-intelligence tool (such as `codegraph_explore`) if one is available.

## 2. Against the spec

Open the spec in `.claude/specs/` and find the current slice (the first `### [ ] Slice N`). Check that the diff does what the slice says and nothing else:
- scope creep, or files changed that the slice doesn't need;
- half-finished work that belongs to a later slice;
- the slice's Verify steps covered by tests where they can be.

## 3. Against the repository's rules

Read the repository's CLAUDE.md, and any docs it says to follow, now. Don't rely on what you remember of them: rules change, and a review against a remembered version is the failure this step exists to catch. Check the diff against the invariants and conventions you find there.

Then check the usual things: correctness and edge cases, error handling, security (untrusted input, secrets, injection), resource cleanup, tests that test the behavior rather than the implementation, and leftover debug code.

## 4. Report

Report findings in three groups, each finding as `file:line — problem — fix`:

- **Critical (must fix):** bugs, data loss, security problems, broken invariants, work outside the slice.
- **Warning (recommended):** quality, naming, performance, missing tests, small refactors.
- **Passed:** two or three things done well.

If a group is empty, say "none". If you decide a possible finding isn't a problem, say so with the reason rather than dropping it.

## 5. Ask about fixes

Ask the user whether to fold the Critical and Warning fixes into this slice now or go ahead as it is. Wait for the answer, and don't fix anything before it. If told to fix, make the fixes within this slice, then run the full gate again before handing back.
