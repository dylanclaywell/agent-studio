---
name: plan
description: Plan a feature or task before changing any code. Use at the start of work on a feature, a backlog task or a bug fix, however small, and whenever the user asks for a plan or spec. Writes a spec to .claude/specs/ split into small committable slices, then waits for the user's approval.
---

# Plan a feature

The user asked for: $ARGUMENTS

Write a spec for this work, present it, and wait. Don't change any code in this skill.

## 1. Check for the repository's own flow

Read the repository's CLAUDE.md (and any it links to for workflow), and look in `.claude/commands/` and `.claude/skills/`. If the repository defines its own planning flow, say so in one line and follow that flow instead of this skill.

## 2. Find out what to plan

- If the request above names a backlog task (`#12`, "task 12") and a backlog tool is available (such as drbacklog's `get_task`), read the task in full.
- If it's a description, use it.
- If it's empty, ask the user what to work on. If a backlog tool is available, offer the top few open tasks. Then wait.

## 3. Gather context

Read what the work touches, not the whole repository:
- The repository's CLAUDE.md: its commands, conventions, invariants and gate (the build, test and lint commands that must pass).
- Design docs the CLAUDE.md points to, where they bear on this work.
- The code involved. Prefer a code-intelligence tool (such as `codegraph_explore`) if one is available; otherwise search and read.

When something can't be settled from the code or the docs, list it as a decision to confirm instead of guessing.

## 4. Write the spec

Write it to `.claude/specs/<task#>-<slug>.md`, for example `.claude/specs/23-planning-skills.md`, or `.claude/specs/<slug>.md` when there's no task number. The slug is a few lowercase words joined by hyphens. Create the folder if it's missing. Don't use the scratchpad for the spec: Agent Studio's Plan panel reads `.claude/specs/`.

Use these sections, in this order:

```markdown
# <task#> — <title>

## Objective
What changes for the user, in a short paragraph.

## Out of scope
What this work deliberately leaves alone.

## Acceptance criteria
- Checkable statements, including the repository's gate passing.

## Design decisions to confirm
1. **<decision>.** The proposal, the alternative, and why.

## Slices

### [ ] Slice 1 — <title>
What it changes, in a few sentences, naming the files or modules.

Verify:
- Automated checks (the tests it adds).
- Manual steps and what the user should see, or a plain statement that it has no user-visible behavior.

### [ ] Slice 2 — <title>
...

## Risks
- What could go wrong or turn out bigger than planned.
```

Slice headings must keep exactly the form `### [ ] Slice N — title`: the Plan panel counts progress from them.

Each slice is small and self-contained. It is committable on its own, leaves the gate green, and the user can review it in one sitting. Order slices so the riskiest assumption is checked first. Prefer a few small slices to one large one. A one-line change can be a single slice.

## 5. Present and wait

Give the user a short summary: the objective, the slices (one line each), and the decisions to confirm. Point them to the spec file. Then ask whether the plan looks right or should change, and wait. Don't start building until the user approves. When they do, the next step is the `agent-studio:build-slice` skill.
