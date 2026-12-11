# Agent Studio

A local-first desktop app for running several [Claude Code](https://docs.claude.com/en/docs/claude-code) agents in parallel, each in its own Git worktree, and reviewing their work like a local pull request.

The app is built around one question: **what needs me next?** When an agent waits on a permission, asks a question, fails or finishes a change set, that becomes an attention item on the dashboard, and an OS notification if the window isn't focused. Nothing blocks silently.

It's a working proof of concept, used daily, and built in small slices. Windows is the primary platform.

## What it does

- **One session per feature.** A new feature gets its own branch, a worktree under `<repo>/.claude/worktrees/`, and its own Claude Code conversation. Gitignored files listed in `.worktreeinclude` (env files, `.claude/` content) are copied in, and you see the list before anything is created.
- **The real Claude Code, in the app.** Each session runs the interactive `claude` CLI in an embedded terminal, so plugins, MCP servers, `/login` and slash commands all work as usual. You answer permissions, questions and plan approvals there. The app watches the CLI's hooks and transcript to know what each agent is doing.
- **Attention dashboard.** Every session with its status (running, waiting on you, ready for review, error) and its open items, most urgent first.
- **Local PR review.** A Monaco diff of the branch's changes against its merge base, narrowed to all changes, the uncommitted ones or a single commit. Draft line comments, then submit them as one batched review (or approve). The agent answers each comment, and the comments become threads you can reply to and resolve, with a Conversation view like a PR's.
- **Plan and Info panels.** The session's spec from `.claude/specs/` rendered beside the terminal, plus session details, copied files, the settings files that apply, and branch renaming.
- **Run commands.** Per-repository dev commands (a dev server, a watcher) run inside the app in each session's worktree, with stop and restart.
- **Teardown.** Removing a session stops its run commands and its agent, then deletes the worktree and, optionally, the branch. Merging from the app (rebase, then fast-forward the main checkout) is planned; for now you merge with git.
- **Backlog and project manager.** A repository's drbacklog backlog in a tab, with **Start feature** on a task, and a per-repository project manager agent that works in the main checkout on the backlog, planning and docs.
- **Nothing committed to your repository.** App state lives in SQLite in the app data directory. Local-only entries go in `.git/info/exclude`, never `.gitignore`.

## Requirements

- Windows 10 or 11
- [Claude Code](https://docs.claude.com/en/docs/claude-code), signed in. The native install is preferred; an npm install works with a few limits (the startup prompt and appended system prompt can't go through its `.cmd` shim).
- Git
- `curl` on `PATH` (Windows ships it), used by the `SessionStart` hook
- Optional: `drbacklog` on `PATH` for the Backlog tab, and Windows Terminal for the Shell button

## Install

Download the installer from the [latest release](https://github.com/dylanclaywell/agent-studio/releases/latest) and run it. It installs per user. The app checks for updates at startup and shows a banner when one is available; it never installs on its own, since restarting ends the agents running in it (their conversations resume afterwards).

## Using it

1. **Add repository…** and pick a local Git repository.
2. **New feature:** give a branch name, a base branch and, optionally, a first message for the agent. The app creates the worktree and starts the agent.
3. Work with the agent in its terminal. When it's waiting on you, the dashboard and a notification say so.
4. When a turn ends with changes, open **Review**, comment on the diff and submit. The review is pasted into the agent's terminal once it's idle and you have nothing unsent in its input.
5. Merge the branch with git when you're happy, then **Remove session** to delete the worktree.

To have files such as `.env` or `.claude/settings.local.json` copied into every new worktree, list them in a `.worktreeinclude` file at the repository root (gitignore syntax). Only files that are also gitignored are copied, matching Claude Code's own `--worktree`.

## Development

Prerequisites: Node.js, pnpm (the version in `package.json`'s `packageManager`), and a Rust toolchain with the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for Windows.

```bash
pnpm install                 # frontend dependencies
pnpm tauri dev               # run the app: Vite on :1420 plus the Rust backend
pnpm build                   # type-check (vue-tsc) and build the frontend
pnpm vitest run              # frontend tests
cd src-tauri && cargo test   # backend tests
```

Dev builds keep their data in a `dev` subfolder of the app data directory (`%APPDATA%\com.agentstudio.desktop\dev`), so they never share sessions with an installed copy. Delete it to start fresh.

The stack is Tauri 2 (Rust) with a Vue 3, Vite and Tailwind frontend, xterm.js and `portable-pty` for the terminals, Monaco for diffs, and SQLite for app state. Git is driven through the `git` CLI for reads and writes alike.

Before changing anything, read:

- [draft-design.md](draft-design.md): the module design, data models, IPC surface, roadmap and open questions.
- [CLAUDE.md](CLAUDE.md): the invariants the code depends on and the working agreement for changes.

Releases are cut by release-please from the Conventional Commits on `main`; see [CHANGELOG.md](CHANGELOG.md).
