# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

Agent Studio is a local-first desktop app for running several Claude Code agents in parallel, each in its own Git worktree, and reviewing their work like a local PR: the real interactive Claude Code in a terminal per session, a dashboard ordered by what needs the user next, and batched line-comment reviews sent into the session. Stack: Tauri 2 (Rust) backend, Vue 3 + Vite + Tailwind frontend, xterm.js and `portable-pty` for the terminals, Monaco for diffs, SQLite for app state.

**Read [draft-design.md](draft-design.md) before starting work.** It holds the module design, data models, IPC surface, the phased roadmap and the open questions. Decisions in it are settled unless the user reopens them. Examples: reviews are batched into one message rather than sent per comment; `.worktreeinclude` files are copied, not symlinked; dev-server port management is deferred. If a task seems to require reversing one of these, stop and ask.

It's a working proof of concept, used for real, built in small slices. Most of this file is invariants rather than conventions; conventions get added here as the code establishes them.

## The constraint that shapes everything

**The agent is an external CLI running in a terminal, and the app only knows what that CLI's hooks and transcript tell it.** Status, attention items, notifications and review replies are built on hook inputs (`http` hooks from a per-launch `--settings` file) and the session's transcript file; reviews reach the agent by being pasted into its terminal. None of these interfaces belong to this project. They change between CLI versions, and examples on the web or from memory are often out of date. That leads to these rules:

- **Verify CLI flags, hook inputs and transcript lines against the installed CLI** (`claude --help`, `claude --version`, and real captured output) before relying on them. Don't write parsing code from memory. The terminal spike in the design doc exists for this reason; its captures are in `src-tauri/tests/fixtures/hooks/`.
- **Parse defensively.** Unknown hook events, transcript lines and fields are skipped, never fatal.
- **One writer per Claude session.** The backend is the only writer to a session's terminal (keystrokes from the view go through it), and a session has at most one terminal. Anything the app sends goes through the outbox, which types only when no turn is running and the user has nothing unsent in the input. A second process resuming the same session corrupts the conversation.
- **Nothing blocks silently.** Anything that leaves an agent waiting on the user must create an attention item. A stalled agent with nothing in the dashboard is the main failure this app exists to prevent.
- **The user answers the agent in the terminal.** Hooks never return a decision; the app notifies and reports, and doesn't answer permissions, questions or plans for the user.

## Commands

Run from the repository root unless noted. The package manager is pnpm.

```bash
pnpm install                 # frontend dependencies
pnpm tauri dev               # run the app: starts Vite on :1420, builds and launches the Rust backend
pnpm build                   # frontend type-check (vue-tsc) + Vite build; must pass
cd src-tauri && cargo test   # Rust unit tests; must pass
```

The Rust code is formatted by hand, not with rustfmt: don't run `cargo fmt`, which would reformat every file. Rust tests that touch git create their own throwaway repositories in a temp directory (`git::test_support::temp_repo`). The app's database is `agent-studio.db` in the Tauri app data directory (`%APPDATA%\com.agentstudio.desktop` on Windows); dev builds (`pnpm tauri dev`) use its `dev` subfolder, so they never share sessions or hook files with the installed app the user works in. Delete the dev one to start fresh. Frontend tests run with Vitest (`pnpm vitest run`).

## Working agreement

- **Committing:** You may commit, but only after explicitly asking "OK to commit?" and
  receiving explicit approval. Never commit without that back-and-forth. This applies to
  **every** commit — approval for one is not approval for the next, and small follow-up
  fixes during a debugging loop are exactly where this gets forgotten.
- **Commit messages:** Conventional Commits format, by convention. Nothing parses them today, but keep them consistent so adopting release tooling later doesn't need a rewrite. Body is one paragraph at most (omit it
  when the subject says enough). Do NOT append "Co-Authored-By: Claude" or any trailer.
- **The message describes everything in the commit.** Run `git status` and `git diff`
  first and account for all of it, not just the most recent edit.
- **Don't sweep up unrelated work.** If the tree holds changes outside what was asked
  for, name them and ask whether they belong in this commit. Staging is part of what
  you're asking approval for, so it gets stated, never assumed.
- **Iteration size:** Keep changes small and committable. Get approval, commit, keep moving.
- **Larger changes:** Plan in slices/phases and work through them together — no big-bang diffs.
  The roadmap phases in the design doc are the outer slices; break each into committable steps.
- **Match here-string syntax to the shell.** The PowerShell tool uses `@'` … `'@` with
  the terminator at column 0; the Bash tool uses a heredoc. `@'` under Bash lands a
  literal `@` in the commit subject. If the message contains double quotes, write it to
  a temp file and use `git commit -F <file>`. Verify with `git log -1 --format=%s`.
- **Never push.** Leave the branch ahead of origin and say so — the user pushes when
  they're ready. Don't ask for permission to push either. If a push is ever rejected, stop and report it rather than resolving the divergence.
- **Branching:** Changes are made on a branch in its own worktree (an Agent Studio session, normally), and committed there, not on `main`. No PRs unless asked. This is a solo project and the history stays linear, with no merge commits, so a branch reaches `main` in this order:
  1. Update `main`: fast-forward it to `origin/main`, or rebase it onto `origin/main` when `main` has local commits of its own.
  2. Rebase the branch onto the updated `main`, in its worktree, and rerun the tests there.
  3. Bring `main` up to the branch: fast-forward (`git merge --ff-only`), or rebase if `main` moved in the meantime.

  `main` is checked out in the main checkout, so steps 1 and 3 run there; a worktree can't check `main` out. The main checkout must be clean for them, so uncommitted edits there (the PM agent's, for instance) block the merge. Do these steps only when the user asks (the app's Merge action does steps 2 and 3 itself, see §5.7 of the design doc). When a rebase conflicts, stop and report it rather than resolving it unasked.
- **Never publish or release** an app build, installer or package. The user does all releases. Stay out of CI configuration unless the task is about CI.
  Releases come from release-please (`.github/workflows/release.yml`): it keeps a release PR open from the Conventional Commits on `main`, and merging that PR tags the release and builds the Windows installer onto it. Never merge, edit or close the release PR. The app's version lives only in `package.json` (`tauri.conf.json` points at it; `Cargo.toml`'s version is the crate's and stays put).
- **Tests:** New behavior ships with a test (Rust unit tests in the backend, Vitest on the frontend once configured). Bug fixes get a regression test that fails before the fix. UI changes are also checked in the running app. Type-checking alone isn't verification.
- **Never point the app's git operations at a real repository during development or tests.** Worktree creation, rebase, merge, teardown and branch deletion are destructive. Use throwaway repos created by the test itself (in a temp directory). Tests should use recorded hook and transcript fixtures rather than spawning a real `claude` process, which costs money and isn't deterministic.
- **Prefer the simplest viable change.** Don't add machinery for cases the design doc defers (ports, symlinks, merge strategies) until the user picks them up.

## Architecture

The design doc covers the modules. These boundaries are easy to break by accident:

- **The `git` command does everything with a repository**, reads included (diffs, status, file contents). Don't use `git2`: one tool for reads and writes keeps git's own config, hooks and worktree handling consistent.
- **The app never commits its own state to the user's repository.** App state lives in SQLite in the app data directory. Local-only repo files go in `.git/info/exclude`, never `.gitignore`.
- **Windows is the primary platform.** Resolve the real `claude` executable (native install vs. an npm `.cmd` shim) before spawning, and watch path lengths for worktrees created next to the repo.
