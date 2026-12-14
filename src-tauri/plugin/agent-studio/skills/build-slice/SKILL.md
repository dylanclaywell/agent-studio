---
name: build-slice
description: Build the next slice of the current spec in .claude/specs/. Implements the first unchecked slice, runs the repository's gate, reviews the change, and hands it to the user for review and manual testing.
---

# Build the next slice

Anything the user added: $ARGUMENTS

## 1. Find the slice

Open the spec in `.claude/specs/`: the one for this work, or the most recently modified if it isn't clear. The slice to build is the first heading of the form `### [ ] Slice N — title`. If every slice is checked, say the plan is done and stop. If there's no spec, suggest the `agent-studio:plan` skill and stop.

Build only this slice. Work that belongs to a later slice waits for it, even when it's close at hand.

## 2. Implement

Follow the repository's CLAUDE.md for conventions and invariants. Read it rather than relying on memory. Add the tests the slice's Verify steps name. If the repository asks for a regression test with a bug fix, write it to fail before the fix.

If the slice turns out to need a decision the spec didn't settle, or is much bigger than the spec said, stop and ask instead of choosing on your own.

## 3. Run the gate

Take the gate commands from the repository's CLAUDE.md (build, tests, lint, type-check). Don't assume commands it doesn't list. If it lists none, ask the user what must pass.

If something fails, fix it and run the gate again, at most three times. If it still fails, stop and report the failure with its output. If a failure looks environmental (a locked file, a missing dependency, a running instance), ask the user rather than working around it.

## 4. Review

Run the `agent-studio:review-slice` skill on the result, and follow its step about fixes.

## 5. Hand off

Hand the slice to the user in this shape, kept short:

- **One opening line:** the slice is built and reviewed, which review fixes were folded in, and whether the gate is green.
- **Recorded:** anything filed or noted along the way (backlog items added, spec changes, slices added or moved), each with where it lives. Leave this out when there's nothing.
- **Gate:** the actual numbers for each command, such as tests passed and failed and lint warnings (saying whether they were there before), not just "tests pass".
- **For your review, in order of interest:** a numbered list of the files changed, most important first, each with the symbol or line and one plain sentence on what it does. Call out what deserves a close look: a decision taken while building, user-facing wording that changed, or a test shown to fail without its fix. Group test and doc files at the end. The user reviews the diff in Agent Studio's review screen.
- **Manual check:** concrete steps and what the user should see. For a slice with no user-visible behavior, say so plainly and point at what can be checked instead.

Then ask whether the review and manual testing pass or need changes, and wait. Don't hurry the user toward the commit. When they're satisfied, the next step is the `agent-studio:ship-slice` skill.
