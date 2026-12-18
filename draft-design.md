# Agent Studio — Design Document (Draft v2)

## 1. Overview

**Agent Studio** is a local-first desktop app for running several Claude Code agents in parallel, each in its own Git worktree, and reviewing their work the way you would a GitHub PR — without leaving your machine or creating remote PRs.

The app is built around one question: **"What needs me next?"** Every agent event that needs a human (a permission request, a question, a finished change set, an error) becomes an attention item, and the dashboard is ordered by those items.

### Goals

* **Isolated sessions:** each feature gets its own worktree, branch, and Claude session.
* **Attention-first dashboard:** sessions waiting on the user rise to the top; nothing blocks silently.
* **Nothing waits unseen:** when an agent waits on a permission, a question or a plan approval, the dashboard says so and the OS notifies; the user answers in the session's terminal.
* **Local PR review:** review the change set in a diff view, draft line comments, and submit them as one batched review.
* **Conversation with the session:** the real interactive Claude Code runs in a terminal inside the app, for planning a feature and discussing the change set as a whole.
* **No team contamination:** nothing the app needs is committed to the repository.

### Non-goals (for now)

* Dev-server port management (see §10). Interim workflow: run the dev server from whichever worktree you are testing.
* Remote GitHub PRs, CI integration, or multi-user collaboration.

---

## 2. Technical Stack

| Layer | Technology | Notes |
| --- | --- | --- |
| Desktop shell | **Tauri 2 (Rust)** | Small footprint; owns each session's pseudoterminal (`portable-pty`, ConPTY on Windows). |
| Frontend | **Vue 3 (Composition API, Vite)** | `shallowRef` for Monaco and xterm.js instances. |
| Styling | **Tailwind CSS** | Dark mode from the start. |
| Diff view | **Monaco Diff Editor** | One editor for the focused file; file tree for navigating the change set. |
| Git | **`git` CLI** for everything: worktrees, rebase, merge, and reading diffs, status and file contents | One tool for reads and writes, with git's own config, hooks and worktree handling; `git2` isn't used. |
| Agent | **Claude Code CLI**, interactive, in an embedded terminal (xterm.js) | One process per open terminal; hooks and the transcript tell the app what it's doing (§5.3). |
| Persistence | **SQLite** in the app data directory | Sessions, comments, reviews, attention items, copy manifests. |
| Notifications | **`tauri-plugin-notification`** | OS notifications for blocking attention items. |

---

## 3. Architecture

```
┌──────────────────────────── Vue 3 Frontend (WebView) ────────────────────────────┐
│  Attention Dashboard │ Session View: [Terminal + Plan/Info panels] [Review]       │
└───────────┬──────────────────────────┬───────────────────────────────────────────┘
            │        Tauri IPC (commands ↓ / events ↑)
┌───────────┴──────────────────────────┴───────────────────────────────────────────┐
│  Worktree Manager     Session Terminal          Attention Service    Store       │
│  (git CLI,            (PTY per session, hook    (queue, priority,   (SQLite)     │
│   include copying)     receiver, outbox)         OS notifications)               │
└───────────┬──────────────────────────┬───────────────────────────────────────────┘
            ▼                          ▼  ▲ hooks (HTTP to the app), transcript tail
   Repo + worktrees on disk    claude --session-id|--resume <uuid> --settings <hooks>
```

---

## 4. Core Concepts

* **Repository:** a local repo registered with the app. The dashboard can show sessions from several repos.
* **Session:** one feature = one worktree + one branch + one Claude session ID. The app generates the Claude session ID (a UUID) and passes it with `--session-id`, so it is known before the first message and survives app restarts.
* **Attention item:** something waiting on the user, tied to a session. Items are created by the backend and resolved by user action (or automatically, e.g. when the agent continues).
* **Review:** a batch of draft line comments plus an optional overall message, submitted to the agent as one message.

### Session status

| Status | Meaning |
| --- | --- |
| `PROVISIONING` | Worktree being created and include files copied. |
| `PLANNING` | Agent running in plan mode; the user and agent are shaping the feature. |
| `RUNNING` | Agent is working (editing mode). |
| `AWAITING_USER` | Waiting on a permission, a question or a plan approval in the terminal. |
| `NEEDS_REVIEW` | Agent finished a turn and the change set is ready to review. |
| `IDLE` | No turn running, nothing pending. |
| `IN_TERMINAL` | Not used since the terminal moved into the app (it meant an outside `claude` had the session open). |
| `MERGED` | Branch merged and worktree torn down (kept for history). |
| `ERROR` | A turn failed, the app closed mid-turn, a git operation failed, or a merge conflict. |

---

## 5. Modules

### 5.1 Attention Dashboard

The home screen lists sessions in **one fixed order: creation order, oldest first.** Rows never move. Branch names look alike (`feat/…`), so a list that reorders invites clicking the wrong session; grouping by what needs the user, then by recent use, was tried and dropped (Dec 2026). Each row shows its status and its open attention items, most urgent first.

* **Attention priority (highest first):**
  1. Permission request (agent is blocked)
  2. Agent question (agent ended its turn asking something)
  3. Error / merge conflict
  4. Ready for review
* **Notifications:** while the app window is not focused, blocking items (1–3) raise an OS notification, and so does the end of every turn ("Changes ready to review", or "The agent finished its turn" when nothing changed). A badge/count shows the open items across all sessions.
* Clicking an item opens the session at the right place: its terminal (to answer a permission, question or plan, or see an error) or the Review tab.

### 5.2 Worktree Manager

* **New Feature dialog:**
  * Inputs: feature/branch name, base branch (default `main`), the initial prompt, and the initial prompt is typically a planning skill invocation (see §5.3, Planning).
  * **Copy preview:** before anything is created, shows the exact list of files that will be copied into the worktree (from `.worktreeinclude`), so you can see what `.claude/` content, env files, etc. the session will receive.
  * **Session preview:** a "this session will have…" panel built by reading the files on disk (§5.6).
* **Provisioning:**
  * `git worktree add -b <branch> <path> <base>`; default path `<repo>/.claude/worktrees/<branch with "/" → "-">`, the same location Claude Code's own `--worktree` uses. Each repository can override the root (`worktreeRoot`).
  * If nothing already ignores the worktree folder, the app adds it to `.git/info/exclude`, so worktrees don't show up as untracked files in the main checkout. Git lists a nested worktree as a single `dir/` entry, so the include-file copy never picks up another session's files.
  * Copy files matching `.worktreeinclude` (gitignore syntax). Only files that are **also gitignored** are copied, matching Claude Code's own `--worktree` behavior (verified: a listed but untracked, non-ignored file is skipped).
  * Files are **copied, not symlinked.** Edits an agent makes to `.claude/` inside its worktree stay there. A "sync back" action may come later (§10).
  * The list of copied files is stored with the session and shown in its Info tab.
* **Keeping the repo clean:** the app keeps its own state in the app data directory. Local-only files the user doesn't want committed (`.worktreeinclude` itself, `.claude/`) go in `.git/info/exclude`, which is never committed and is shared by every worktree of the repo. The app can offer to add entries there.

### 5.3 Session Terminal

Each session's agent is the real interactive Claude Code, in a pseudoterminal the backend owns (`portable-pty`; ConPTY on Windows) and the frontend draws with xterm.js. It runs only while the session's terminal is open:

```
claude --permission-mode <manual|auto|acceptEdits|…> (--session-id <uuid> | --resume <uuid>) \
       --settings <per-launch hooks file> --append-system-prompt-file <per-launch prompt file> \
       [--plugin-dir <app data>/plugin/agent-studio]
```

* **Launch:** in the worktree, with the app's own environment (on Windows the PTY would otherwise start from the registry's, whose `PATH` lacks per-shell additions that hooks need). `--session-id` on the first launch, `--resume` once the conversation exists (its transcript file is on disk). The app always passes `--permission-mode`, so it knows the starting mode. Permission mode names: the flag takes `manual` (there is no `default`), but hooks report that mode as `"default"`; the others are `acceptEdits`, `auto`, `bypassPermissions`, `dontAsk`, `plan`.
* **`--append-system-prompt-file`** (checked against CLI 2.1.346) adds the app's text to the system prompt, from a file written per launch beside the hooks file. For a feature session that's the review and thread messages and answering them with the `reply_to_review` tool (`reviews::SYSTEM_PROMPT`), where plans go and to plan with `agent-studio:plan` first (`specs::SYSTEM_PROMPT`), and the scratchpad. The project manager gets its role (`pm::SYSTEM_PROMPT`) and the scratchpad. A file rather than the text, so it reaches the CLI intact through an npm `.cmd` shim, where `cmd` would mangle a quoted argument. The CLI records a conversation's system prompt on its first request and reuses it until the conversation is compacted, so the text reaches conversations started after it changed.
* **`--plugin-dir`** loads the app's planning skills (`agent-studio:plan`, `build-slice`, `review-slice`, `ship-slice`) into feature sessions, not the project manager's. The app installs them into its data folder at startup and keeps the user's edits across updates (`plugin.rs`). An edit reaches an open session after `/reload-plugins` there.
* **Hooks tell the app what the agent is doing.** The `--settings` file adds `http` hooks (posting to a small server in the app, one URL per session) for `UserPromptSubmit`, `PermissionRequest`, `PostToolUse`, `PostToolUseFailure`, `PermissionDenied`, `Stop`, `StopFailure` and `SessionEnd`; `SessionStart` doesn't allow `http` hooks, so it gets a command hook that posts with `curl`. They add to the user's own hooks. Every response is empty ("no decision") and a failed delivery doesn't block the agent: **the user answers permissions, questions and plans in the terminal**, and the app only reports them.
  * `UserPromptSubmit` starts a turn (`RUNNING`); `Stop` ends it with the final reply (`NEEDS_REVIEW` if the worktree has changes, else `IDLE`); `StopFailure` ends it as `ERROR` with an attention item.
  * `PermissionRequest` (permissions, `AskUserQuestion`, `ExitPlanMode`) opens a `PERMISSION` or `QUESTION` attention item and sets `AWAITING_USER`. It has no `tool_use_id`, so it's resolved by the next `PostToolUse`, `PostToolUseFailure` or `PermissionDenied` for the same tool (same input preferred, else the oldest), and by any turn boundary.
  * The reported `permission_mode` keeps the session's current mode up to date.
* **The transcript fills the gaps hooks leave.** An interrupt (Esc) and a rejected prompt fire no hook. The app tails the session's transcript (`transcript_path` from the hooks) and, while a turn is running, treats a user line starting `[Request interrupted by user` as the turn's end and a `tool_result` with `toolDenialKind` as a rejected request.
* **One writer per session.** The backend is the PTY's only writer: xterm.js forwards keystrokes through it. A session has at most one terminal, so only one process talks to the conversation.
* **The outbox** sends reviews and thread replies into the terminal (§5.5, §7) only when it can't mix with the user's own input: the agent is ready (`SessionStart` seen), no turn is running, and the input is clean (nothing typed since the last Enter; Ctrl+C clears it only between turns; escape sequences such as arrows don't count, history recall does). It waits 400 ms and checks again, pastes the message with bracketed paste (`ESC[200~` … `ESC[201~`, newlines as `\r`, any `ESC[201~` in it stripped), waits 400 ms, and presses Enter. A `UserPromptSubmit` carrying the message within 8 s confirms it; otherwise it's an `ERROR` attention item. A waiting message shows above the terminal with **Put it in the input box** (paste without Enter, for the user to send). Messages wait for a closed terminal to be opened. The outbox lives in memory: messages still waiting when the app closes are lost.
* **Planning** is not Claude Code's plan mode. The user plans with a skill in the conversation: it writes a spec to `.claude/specs/<task#>-<slug>.md` in the worktree (often gitignored, so it lives and dies with the worktree, but that's up to the repository and the user; the app doesn't change it), split into small committable slices, and the agent works through it. The terminal view shows the spec in a **Plan panel** (§5.6). If the agent enters plan mode itself, its plan approval is an `ExitPlanMode` permission request, answered in the terminal like any other.
* **Stopping:** closing the terminal ends the agent (closing a ConPTY ends the processes attached to it). Removing a session closes its terminal and waits for the agent to end, killing it if closing didn't, before deleting the worktree.
* **Switching conversations:** `/clear` and an in-terminal `/resume` move the terminal to another conversation: `SessionEnd` (`reason` `clear` or `resume`) then at once `SessionStart` (`source` `clear` or `resume`) carrying the new `session_id` and `transcript_path` (CLI 2.1.346, `tests/fixtures/hooks/clear-and-resume.jsonl`). The app follows: it reads the new transcript and saves the new ID, so the next launch resumes the conversation the terminal was last in. `/resume`'s list includes other sessions' conversations; one another session owns is never taken over (two writers would corrupt it). The session keeps its own ID, a `FOREIGN_CONVERSATION` item opens, the backend drops the terminal's input and holds its outbox, and the terminal view is covered by a panel whose only action restarts the agent on its own conversation. Hooks can't refuse the switch, so it's caught after the fact, before the user can type.
* **Crash recovery:** on app start, sessions that were live are marked `ERROR` ("Interrupted when the app closed. Start the agent to resume."), and open permission, question and foreign-conversation items are resolved. Opening the terminal resumes the conversation.
* **Windows:** resolve the actual `claude` executable (the native install is `%USERPROFILE%\.local\bin\claude.exe`; an npm install would be a `.cmd` shim) before spawning; watch for long-path issues in worktree paths. A folder Claude hasn't seen shows its trust dialog first; the user answers it in the terminal.

### 5.4 Approval Cards (replaced)

Built in Phase 2 on the headless stream (`can_use_tool` requests answered from the app: allow once, allow for the session, deny with a message) and removed with it in the terminal phase. Permissions, questions and plan approvals are now answered in the session's terminal; the app's part is the attention item and the notification (§5.3). The Phase 0 findings about the stream's permission protocol are kept in §9 for reference.

### 5.5 Review Studio (Diff & Comments)

* **Change set:** `git diff <merge-base>` against the worktree, including uncommitted and untracked files, so the diff contains only the agent's work, not changes made on `main` since the branch was created.
* **Ranges:** the view can be narrowed to part of the change set, like a PR's commit picker: the uncommitted changes (HEAD against the worktree, untracked files included), or one commit on the branch against its first parent. Only the branch's own commits (first parents since the merge base) can be picked. Fits the change → review → commit loop: once a batch is committed, the next review is of what's uncommitted. Until the user picks one, the view opens on the uncommitted changes if there are any, else all of them. Comments work in every range: one written where a side shows other text than all the changes do (the uncommitted view's left side, either side of a commit) records that commit and its path there, keeps that commit's line numbers, and is never outdated by later changes. Every comment is shown in the range being viewed wherever its code is found there (§5.5 anchoring), and only there.
* **Layout:** file tree with per-file change counts on the left; Monaco diff editor for the selected file (side-by-side or inline). Monaco instances held in `shallowRef`.
* **Drafting comments:** click a gutter line or select a range to open a comment box. Comments are **drafts** until the review is submitted.
* **Anchoring:** each comment stores the file, line range, side, the code snippet, a few lines of surrounding context, and the commit/content hash it was written against. When the diff refreshes, comments are re-located by snippet + context. Comments that can't be placed are marked **outdated** (shown in the Conversation view, not on a line). Placement is worked out each time comments are listed and isn't written back, so a comment whose code returns is placed again.
* **Submit review:** sends all draft comments plus an optional overall message as **one** message to the session (format in §7). The review then shows as submitted, and the session's next turn is linked to it.
* **Approve:** like approving a PR. Sends an approval with an optional comment, with or without drafts (drafts go with it as suggestions that don't block it, and are answered with the reply tool as usual). The agent decides the next step itself, e.g. committing. The app then switches to the session's terminal. Not tied to merging (§5.7).
* **Threads:** once the agent has replied, a comment is a thread: the user can answer in it, and each answer is sent to the agent **on its own** (format in §7), through the outbox (§5.3). The first review is still one batched message; only follow-ups in a thread are sent singly. The agent answers with the reply tool, questions back included, and the answer joins the thread.
* **Comment lifecycle:** `draft` → `submitted` (waiting for a reply) → `addressed` (agent replied) → `resolved` (user) — or `outdated`. An answer in the thread puts it back to `submitted`, and reopening a resolved one puts it back to `addressed` if the agent has replied, else `submitted`. If a turn that was asked about a comment ends without answering it (no block for it, or the turn was interrupted or the agent exited), the comment is flagged and its thread points the user to the terminal rather than waiting for ever.
* **Conversation view:** a **Files | Conversation** toggle on the review screen, like a PR's Conversation tab. Each submitted review or approval in time order, with its summary, followed by the threads of the comments it carried; drafts not yet sent (outdated ones included) last. Each thread shows its file, lines and code snippet; Reply and Resolve work on every thread, outdated ones included, and a placed comment has **Show in diff**. An Open / All filter hides resolved threads (All shows them folded, with **Reopen**). Threads a turn ended without answering are badged and counted at the top and on the toggle, pointing to the terminal. The agent's answer to a review summary isn't captured (only its replies to comments are), so an entry shows what the user sent.

### 5.6 Terminal View & Session Info

* **Terminal:** the session's view. It opens the agent (resuming its conversation) and shows the real Claude Code interface; plugins, MCP logins, `/login` and settings commands all work there, so the app doesn't rebuild them. The outbox banner (§5.3) sits above it.
* **Plan panel:** a side panel beside the terminal (not in it) with the newest spec in the worktree's `.claude/specs/` (or the one picked), rendered as markdown with raw HTML disabled. It reloads when the session's status changes. Links open in the browser. A full-size toggle lays it over the terminal's area for long plans (the terminal keeps its size, so the agent isn't resized); Esc puts it back.
* **Resizable panels:** the Plan and Info panels, the backlog's task details, the review's file list and the repository sidebar each have a drag handle on their inner edge (double-click resets). Each width is remembered in the webview's storage.
* **Info panel:** a side panel beside the terminal.
  * **Session details** and the **copied files** manifest recorded at provisioning time.
  * **Rename branch:** `git branch -m` between turns, optionally with a note to the agent (`[NOTE from Agent Studio]`, through the outbox) giving the new name. The worktree folder keeps its name: Claude keeps a conversation's transcript under its folder's path, so moving the folder would lose it on `--resume`.
  * **Settings:** the settings files that apply to the session (`~/.claude/settings.json`, the worktree's `.claude/settings.json` and `.claude/settings.local.json`, and `.mcp.json`), whether each exists, **Open** (default editor) and **Create** for local settings. The CLI reads settings at start, so changes apply the next time the terminal is opened.
  * The live model, tools, MCP servers, cost and context the headless stream used to report are gone for now; a `statusLine` command in the per-launch settings can bring cost and context back (§10).

### 5.7 Merge & Teardown

1. **Pre-checks:** the session is idle, the worktree has no uncommitted changes (or the user commits them, possibly by asking the agent), and the main checkout is clean.
2. **Update branch:** rebase the feature branch onto the current base in its worktree.
   * **On conflict:** abort the rebase, create an `ERROR` attention item, and offer **"Ask agent to rebase and resolve"** (sent into the session's terminal through the outbox).
3. **Merge:** `git merge --ff-only <branch>` in the main checkout. Merge commits / squash can be a per-repo setting later.
4. **Teardown:** `git worktree remove <path>`, `git worktree prune`, optionally delete the branch. The session record is kept as `MERGED`.

A **Discard** action does the teardown without merging, after confirmation.

### 5.8 Backlog

Each repository's backlog is the drbacklog file the user already keeps, read and edited through drbacklog's MCP tools rather than a parser of the app's own, so drbacklog alone owns the file's format.

* **How it's reached:** for each operation the app starts the installed `drbacklog` (found on `PATH`; through `cmd /C` when it's an npm `.cmd` shim) in the repository's main checkout, with `CLAUDE_PROJECT_DIR` set to it. It does the MCP handshake over stdio (one JSON-RPC message per line), calls the tools and closes its input, which ends it. Each request waits at most 15 s.
* **Reading:** `get_backlog_data` (drbacklog 0.9.0) returns the file's path, title, tasks in file order and epics as structured content. A task or epic that doesn't parse is skipped. Older drbacklog lacks the tool; the app says to run `drbacklog update`.
* **When drbacklog won't pick a file:** several backlogs and none configured, or the resolved file is missing. `get_backlog_data` then fails, and the app asks `list_backlog_files` for the active path (none when ambiguous) and the candidates. Candidates only include files with tasks, so an empty backlog may be active without being listed. Choosing one is `set_backlog_file`, which drbacklog records in `.drbacklog.json`.
* **The view:** a selected repository has **Sessions | Backlog** tabs. The backlog is a list beside a details panel. The list groups tasks **by status** (To do open; Done and Closed folded) or **by epic** (in the epics' order, To do first, with how many are done; Closed tasks don't count), remembered across restarts. A row shows the task's number, title, the first line of its description and, by status, its epic; priority is a bar on its left edge (none when untriaged). Selecting a task (click, or the arrow keys; Esc closes) opens it in the panel: number and title, priority, epic and created date, then the description and resolution rendered as markdown (raw HTML off, links open in the browser). **Refresh** reads the file again. When drbacklog won't pick a file, the view lists the candidates (**Use this**) and, for a missing file, offers **Start a new backlog at …**; drbacklog's own message is kept under a fold, since it's written for an agent.
* **Edits** change the backlog file in the main checkout and leave it uncommitted; committing is the user's (or later the PM agent's).
* **Starting a task (the intake):** a To do task's panel has **Start feature**, which opens the New feature form for that task. In the background a one-shot `claude -p` (Haiku, structured output, no tools, no MCP servers, no saved session, at most 60 s) in the main checkout is given the task (number and title, epic, priority, description) and drafts the branch name (`feat/` or `fix/`, then the task number) and a few sentences of notes: where to begin, or what to settle with the user first. The first message is "/agent-studio:plan #N" and then the notes, which reach the planning skill as the rest of its request (multi-line arguments verified on CLI 2.1.346); the agent reads the task from the backlog itself rather than getting it pasted in. A New feature form without a task starts its first message with "/agent-studio:plan " for the user to finish; that alone doesn't count as unsaved work. When Claude can't draft (no native `claude`, an error, too slow), a template fills the branch name (`feat/<number>-<slug>`) and the opening line alone, and the form says why. The branch name and message are locked until the draft is in. The first message is optional on any New feature form; with one, the button reads **Create and start**, and the new session opens on its agent, which gets the message as the CLI's startup prompt (`claude [prompt]`) on its conversation's first launch, never on a resume. The session records the task number and the message (its row shows `#12`; the Info panel shows both). An npm `.cmd` install can't take the message through `cmd`, so there it starts without it and the user pastes it from the Info panel. The message is capped at 16,000 characters, since it goes on the command line.
* Recorded exchanges with drbacklog 0.9.0 are in `src-tauri/tests/fixtures/drbacklog/`.


### 5.9 Project manager

One agent per repository for the big picture (the backlog, planning and breaking down features, docs) so that work needs neither a terminal outside the app nor a feature session. It's a session of kind `pm`, so it has the same terminal, hooks, status, attention items, notifications and outbox as any session.

* **Where it runs:** the repository's main checkout, not a worktree. The app never removes that folder or renames its branch: Remove and Rename branch are refused for it (in the backend, before its agent is ended), and the UI doesn't offer them.
* **One per repository,** recorded when the repository is added and, for repositories added earlier, when the app starts. A unique index allows at most one. The agent starts when its terminal is first opened, like any session.
* **No review:** its uncommitted edits on the main checkout aren't a change set, so it has no Review tab and its turns never mark it ready for review; a finished turn just notifies.
* **Role prompt,** appended at launch in place of the review conventions feature sessions get (`pm::SYSTEM_PROMPT`): it's the project manager, works on the backlog (through drbacklog), planning and docs, doesn't implement features, and doesn't commit, switch branches, rebase or merge unless asked, listing the files it changed instead. Merging a feature needs a clean main checkout, so its uncommitted edits block merges until they're committed.
* **In the UI:** a **Project manager** button beside a repository's Sessions | Backlog tabs opens its Agent view, and it's pinned at the top of the dashboard so what it's waiting on shows like any session's.

---

## 6. Data Models

```typescript
type SessionStatus =
  | 'PROVISIONING' | 'PLANNING' | 'RUNNING' | 'AWAITING_USER'
  | 'NEEDS_REVIEW' | 'IDLE' | 'IN_TERMINAL' | 'MERGED' | 'ERROR';

// CLI names. 'default' is reported by the CLI but passed as --permission-mode manual.
type PermissionMode = 'auto' | 'default' | 'acceptEdits' | 'dontAsk' | 'bypassPermissions';

interface Repository {
  id: string;
  path: string;              // main checkout
  defaultBase: string;       // e.g. "main"
  defaultPermissionMode?: PermissionMode; // falls back to the user's defaultMode setting
  worktreeRoot?: string;     // override for where worktrees are created
}

interface Session {
  id: string;
  repoId: string;
  title: string;
  branchName: string;
  baseBranch: string;
  worktreePath: string;
  claudeSessionId: string;   // UUID generated by the app, passed via --session-id; follows /clear and /resume (§5.3)
  status: SessionStatus;
  workingMode: PermissionMode;   // the mode to run in outside of planning
  currentMode: PermissionMode | 'plan'; // as last reported by the CLI
  copiedFiles: string[];     // manifest from .worktreeinclude
  assignedPort?: number;     // reserved; not used yet (see §10)
  kind: 'feature' | 'pm';    // pm: the repository's project manager (§5.9)
  createdAt: string;
  updatedAt: string;
}

type AttentionKind = 'PERMISSION' | 'QUESTION' | 'ERROR' | 'FOREIGN_CONVERSATION' | 'REVIEW_READY';

interface AttentionItem {
  id: string;
  sessionId: string;
  kind: AttentionKind;
  priority: number;          // derived from kind
  summary: string;
  payload: unknown;          // e.g. the permission request
  createdAt: string;
  resolvedAt?: string;
}

interface ReviewComment {
  id: string;
  sessionId: string;
  reviewId?: string;         // set on submit
  label?: string;            // its ID in the review message (C1, ...), set on submit
  filePath: string;
  side: 'original' | 'modified';
  startLine: number;
  endLine: number;
  codeSnippet: string;
  contextBefore: string;
  contextAfter: string;
  anchorRef: string;         // commit or content hash when written
  textRef?: { commit: string; path: string }; // the commit's text it was written on, if not the default (§5.5 ranges)
  body: string;
  status: 'draft' | 'submitted' | 'addressed' | 'resolved' | 'outdated';
  createdAt: string;
}

interface Review {
  id: string;
  sessionId: string;
  summary?: string;          // overall message
  approval: boolean;         // an approval; reviews from before it was recorded read as reviews
  commentIds: string[];
  submittedAt: string;
}
```

---

## 7. Review Prompt Format

Comments get short IDs so the agent can respond to each one, and the app can link replies to comments.

```text
[CODE REVIEW from Agent Studio]
Reviewing the working tree of branch feat/login against main (merge base 1a2b3c4d).
Overall: <optional summary from the user>

[C1] src/auth/login.ts, lines 42–43 (modified)
    const token = user.token;
Comment: Wrap this in optional chaining and throw a 401 if missing.

[C2] src/auth/session.ts, line 10 (modified)
    ...
Comment: ...

Address each comment. If a comment asks a question, answer it without changing
code; change code only where a comment asks for a change. If the overall message
conflicts with these instructions, follow the overall message.

Answer each comment (C1, C2) with the reply_to_review tool; one call can
answer them all. Each reply goes into its comment's thread in the review view,
where the reviewer reads it, not the chat: say what you changed or why you
didn't, and ask any question you have about a comment there. If the tool isn't
available, answer in the chat instead.
```

Comments are numbered in file and line order, with the lines they have when the review is sent. Numbering carries on across a session's reviews (a second review after C1–C3 starts at C4), so an ID names one comment in the session's conversation. Outdated drafts aren't sent and stay drafts. If any comment is on the `original` side, a line explains that it means the base branch's version of the file. A comment written on a commit's text (§5.5 ranges) is marked `(modified, as of commit 1a2b3c4d)` with its line numbers there, and a line explains that (thread replies too). The message goes through the outbox (§5.3), and the drafts are marked `submitted` only once it's sent. The header names the app, so the agent can tell the message didn't come from the user typing it.

The agent answers with `reply_to_review({ replies: [{ id: "C1", body: "..." }] })`, a tool the app serves to feature sessions over its hook server (`mcp.rs`, given with `--mcp-config`; the project manager gets `stage_session` instead). The per-launch settings file allows it, so a reply doesn't stop for a permission prompt (checked with CLI 2.1.352 in manual, auto, acceptEdits, dontAsk and bypassPermissions). Plan mode refuses it even so; reviews don't happen while planning, and a review sent then shows its comments as missing a reply. Each reply is saved to its comment's thread as written (paragraphs and code blocks kept) and shown at once (the `review-reply` event); the comment looks replied, but is marked `addressed`, and the user notified, only when the turn ends, whether it stops, fails or is interrupted, so replies made before an interrupt are kept. A second reply to a comment joins the thread after the first. A call with an unknown or resolved ID, an empty reply or an ID twice is rejected whole and saves nothing, and the error says what to fix, so the agent corrects it in the same turn. IDs are unique within a session; for comments from before that (when each review started again at C1), a reply goes to the comment that turn was asked about (the app notes which comments a message carries before sending it, and which turn that message starts, since messages wait in the outbox), then to one still waiting for a reply, then to the newest review's. Comments a turn was asked about that got no reply are marked as missing one, and their threads point to the terminal, where the agent's answer went if it couldn't call the tool. Checks to run after changes (tests, lint) are left to the repository's own instructions, not this message.

An approval has the header `[REVIEW APPROVED from Agent Studio]`, the same "Reviewing…" line and optional `Overall:` line, then:

```text
The reviewer approved these changes. Decide what to do next (for example, commit,
or carry on with the next step of your plan), following the user's and the
repository's instructions.
```

Draft comments sent with an approval are listed as in a review, followed by a variant of that paragraph saying they're suggestions that don't block the approval, and the request to answer with the tool.

An answer in a comment's thread is sent as its own message:

```text
[REVIEW THREAD from Agent Studio]
More on review comment C2: src/auth/session.ts, line 10 (modified)
    const session = load(id);
Comment: Why load it twice?
You: The second load picks up the refreshed token.
Reviewer, now: Can the refresh return it instead?

Answer with the reply_to_review tool, for C2: your reply goes into the review
thread, where the reviewer reads and answers it, not the chat. Put your whole
answer there, even if it's a question back to the reviewer. Change code only if
the reviewer asks for a change. If the tool isn't available, answer in the chat
instead.
```

The thread so far is included, since the agent may have moved on since.

---

## 8. IPC Commands & Events

| Type | Name | Payload | Description |
| --- | --- | --- | --- |
| Command | `add_repository` | `{ path }` | Register a repo. |
| Command | `preview_worktree` | `{ repoId, branchName }` | Returns the copy list and the session preview. |
| Command | `create_session` | `{ repoId, branchName, baseBranch, workingMode, taskId?, firstMessage? }` | Provision the worktree; the agent starts when its terminal is opened, with the first message as its startup prompt. |
| Command | `get_diff` | `{ sessionId, filePath?, range? }` | Change set file list or one file's original/modified text, for all the changes or a range (uncommitted, or one commit). Built as `list_changes` and `file_diff`. |
| Command | `list_commits` | `{ sessionId }` | The branch's commits since the merge base, newest first, for the range picker. |
| Command | `save_draft_comment` / `delete_draft_comment` | `ReviewComment` / `{ id }` | Draft management. |
| Command | `submit_review` | `{ sessionId, summary?, approve }` | Batch the drafts into one message (§7) for the outbox; with `approve`, an approval, which needs no drafts. Returns the review and the message text. |
| Command | `resolve_comment` | `{ id }` | Mark a submitted or addressed comment resolved. |
| Command | `reopen_comment` | `{ id }` | Open a resolved comment again: addressed if the agent has replied in its thread, else submitted. |
| Command | `list_reviews` | `{ sessionId }` | The session's submitted reviews and approvals, oldest first. |
| Command | `reply_to_comment` | `{ sessionId, commentId, body }` | Add an answer to a comment's thread and queue it for the agent on its own (§7). Returns the comment and the message text. |
| Command | `merge_session` / `discard_session` | `{ sessionId }` | §5.7. |
| Command | `open_terminal` | `{ sessionId, cols, rows }` | Start the session's agent in its terminal (resuming the conversation if there is one); does nothing if it's open. |
| Command | `write_terminal` / `resize_terminal` / `close_terminal` | `{ sessionId, data }` / `{ sessionId, cols, rows }` / `{ sessionId }` | Keystrokes from xterm.js (also feed the outbox's dirty tracking) / resize / close, which ends the agent. |
| Command | `terminal_outbox` / `put_in_terminal_input` | `{ sessionId }` / `{ sessionId, id }` | What's waiting to be sent and why / paste that waiting message without Enter. |
| Command | `rename_branch` | `{ sessionId, newName, tellAgent }` | Rename the session's branch (not its folder), only between turns; with `tellAgent`, queue a note to the agent. Returns the session. |
| Event | `session-branch` | `{ sessionId, branchName, title }` | A session's branch was renamed. |
| Command | `load_backlog` | `{ repoId }` | Read the repository's backlog through drbacklog (§5.8): the tasks and epics, or the active path and candidates when drbacklog won't pick a file. |
| Command | `choose_backlog_file` | `{ repoId, file, create }` | Make `file` the repository's backlog (`set_backlog_file`; with `create`, start it empty) and read it. |
| Command | `draft_feature` | `{ repoId, task, epic }` | Draft a feature session's branch name and first message from a backlog task with a one-shot `claude -p`; the template from the task, with the reason, when that fails (§5.8). |
| Command | `open_shell` | `{ sessionId }` | Open Windows Terminal (`wt -d`) in the worktree, for the user's own commands. |
| Command | `list_run_configurations` / `set_run_configurations` | `{ repoId }` / `{ repoId, configurations }` | The repository's run configurations (#45): each a name, whether it's the default, and its own dev commands (name, folder relative to the worktree, command), stored in the app's database. |
| Command | `list_runs` | `{ sessionId }` | The session's run commands started inside the app (#27), each known by its configuration and name (#45), with its status (`running`, `stopped`, `exited`) and exit code. |
| Command | `start_runs` | `{ sessionId, configuration, cols, rows }` | Start the commands of the named run configuration in the session's worktree, inside the app: each in PowerShell in a pseudoterminal and a Job Object, so stopping it ends everything it started. Those already running are left alone. |
| Command | `restart_run` / `stop_run` | `{ sessionId, configuration, name, cols, rows }` / `{ sessionId, configuration, name }` | Stop one command (Ctrl+C, then the job is closed after 5 s, or as soon as only a batch file's `cmd.exe` is left at its "Terminate batch job" prompt) and, for restart, start it again with its current definition. |
| Command | `write_run` / `resize_run` | `{ sessionId, configuration, name, data }` / `{ sessionId, configuration, name, cols, rows }` | Keystrokes to a running command / its terminal's size. |
| Event | `run-output` / `run-status` | `{ sessionId, configuration, name, data }` / `{ sessionId, configuration, name, status, code }` | A run command's output / it started, was stopped or exited on its own. |
| Command | `remove_session` | `{ sessionId, force, deleteBranch }` | Stop the session's run commands, close the terminal and wait for the agent to end, then remove the worktree (and branch). |
| Event | `terminal-output` / `terminal-exited` | `{ sessionId, data }` / `{ sessionId, code }` | Terminal output / the agent's process ended. |
| Event | `terminal-outbox` | `{ sessionId, outbox }` | The session's outbox changed (waiting, why, sent, failed). |
| Event | `session-turn` | `{ sessionId }` | A turn ended; its review replies are already saved. |
| Event | `session-status` | `{ sessionId, status }` | Status changes. |
| Event | `session-mode` | `{ sessionId, mode }` | A hook reported a new permission mode. |
| Command | `list_specs` / `read_spec` | `{ sessionId }` / `{ sessionId, name }` | Spec files (markdown plans) in the worktree's `.claude/specs/`, newest first / one spec's text. Only files directly in that folder can be read. |
| Command | `list_attention` | — | Open attention items across all sessions, most urgent first. |
| Command | `list_settings_files` / `open_settings_file` / `create_local_settings` | `{ sessionId }` / `{ sessionId, kind }` / `{ sessionId }` | The settings files that apply to a session (`user`, `project`, `local`, `mcp`) / open one in the default editor / create `.claude/settings.local.json`, kept out of git. |
| Event | `attention-changed` | `{ sessionId, item }` | Item created or resolved (`resolvedAt` set). |
| Event | `diff-changed` | `{ sessionId }` | Worktree changed; frontend refreshes the diff and re-anchors comments. |

---

## 9. Roadmap

### Phase 0: CLI Spike (de-risk) — done; headless findings superseded
Verified on Windows against CLI 2.1.322 with a throwaway Node script and sandbox repo. The stream-json findings below describe the headless path the app used until the terminal phase; they're kept for reference, not relied on. Summary:
1. Stream-json in/out works end to end; one long-lived process handles several turns.
2. Approval cards need `--permission-prompt-tool stdio`; allow responses verified.
3. `system/init` arrives only after the first message, but the `initialize` handshake response already lists commands and skills.
4. Plan approval is the `ExitPlanMode` permission request; `set_permission_mode` and `interrupt` control requests both work.
5. `.worktreeinclude` copies only files that are also gitignored.

6. `auto` mode works headless; decisions are reported per tool result (mode vs. classifier).

Re-checked against CLI 2.1.334 while recording fixtures (the recording script and fixtures were removed with the headless path); everything above still holds, and `--permission-prompt-tool` is still missing from `--help`. Also verified there:

7. **Deny with message:** the agent receives a `tool_result` with `is_error: true` whose content is the message, and the turn's `result.permission_denials` lists the call.
8. **"Allow for this session":** returning the request's `permission_suggestions` as `updatedPermissions` in the allow response applies them. A Write's `setMode acceptEdits` suggestion switched the session (a `system/status` event reports the new `permissionMode`), and the next Write did not prompt.
9. **Interrupt:** the `control_response` carries `still_queued: []`. The interrupted turn's `result` has no `result` text; it has an `errors` array instead.
10. **Plan mode:** `ExitPlanMode` is a deferred tool (the agent loads it with `ToolSearch` first), and the agent writes its plan to `~/.claude/plans/`, outside the worktree. Sending `set_permission_mode` right after allowing `ExitPlanMode` works.
11. **`total_cost_usd` is a running total for the CLI process**, not the turn's cost, and starts again from zero when the process restarts (including `--resume`). Per-session cost tracking adds up the differences between results and handles restarts.
12. **`set_permission_mode` takes the reported names** (`default`, `auto`, `acceptEdits`, `plan`, ...); `manual` is accepted as an alias and reported back as `default`. Unknown names get an error response listing the valid modes. Needs no model call, so `real_cli_set_permission_mode_names` re-checks it for free.
13. **The `initialize` response includes the user's account** (email, organization). Don't put it in logs or anything shared; the recording script redacts it.
14. **Agent questions** (CLI 2.1.335, `question` fixture): `AskUserQuestion` arrives as a `can_use_tool` request with `input.questions` (each with `question`, `header`, `options[{label, description}]`, `multiSelect`) and `requires_user_interaction: true`. Allowing it with `updatedInput` set to the input plus `answers: { "<question text>": "<label>" }` answers it: the agent's tool result reads `"Which color do you prefer?"="Blue"`. The app files these as `QUESTION` attention items.

Still unverified: whether `auto`'s classifier ever escalates to the host, rewriting a suggestion's `destination` to `session` (see §5.4), and whether the CLI accepts the app's error response to a control request it doesn't support.

### Terminal spike (Dec 2026) — done, decision: terminal
Question: can the app run the real interactive `claude` in an embedded terminal, instead of rebuilding Claude Code's interface on the headless stream, and still keep its own layer (attention items, reviews, replies)? Verified on Windows against CLI 2.1.339 with a throwaway Rust harness (`portable-pty`, which uses ConPTY, plus a `vt100` screen model) in a sandbox repo, about 12 real turns on Haiku. Hooks were supplied per launch with `--settings <file>`; each hook appended its stdin JSON to a log. Scrubbed captures are in `src-tauri/tests/fixtures/hooks/` (`hook-inputs.jsonl`: the first input of each kind; `transcript-excerpt.jsonl`: the conversation lines of the same session).

1. **ConPTY launch works.** `claude.exe` runs, draws its full interface at the requested size, and takes keystrokes. The harness answers the one cursor-position query (`ESC[6n`) sent at startup. Killing the host process closes the ConPTY and `claude.exe` exits with it: no stray processes. Not yet verified: rendering in xterm.js (the user's Windows Terminal is also ConPTY, but draws with its own renderer).
2. **A folder Claude hasn't seen shows a trust dialog** ("Is this a project you created or one you trust?", default "No, exit") before anything else. It's remembered per folder. New worktrees will probably show it; whether trusting the main repo covers worktrees next to it is unverified.
3. **`--settings` hooks are added to the user's own hooks and plugin hooks**, not replacing them: both ran on every event. Hook commands run in Git Bash by default, where `node` from fnm is not on `PATH`; an absolute path to the executable worked. An `http` hook type exists (docs) and would avoid the shell entirely; untested.
4. **Every way the agent waits on the user fires `PermissionRequest` immediately** (about 0.1 s after `PreToolUse`), with `tool_name` and the full `tool_input`:
   - tool permission (`Edit`, with `permission_suggestions`);
   - `AskUserQuestion`, with `questions[{question, header, options[{label, description}], multiSelect}]`;
   - plan approval, as `ExitPlanMode` with the full `plan` text.

   `Notification` (`notification_type: "permission_prompt"`) follows about 6 s later. `idle_prompt` fires 60 s after a turn ends ("Claude is waiting for your input"). Not tried: answering a `PermissionRequest` from the hook's output. Not needed: the user answers permissions, questions and plans in the terminal, and wants the app only to notify.
5. **How a prompt resolves:** an approval shows as `PostToolUse` (and later `Stop`). A rejection (Esc on the prompt) fires no hook; the transcript gets a `tool_result` ("The user doesn't want to proceed with this tool use…") and a user line `[Request interrupted by user for tool use]`.
6. **Turn ends:** `Stop` fires about 0.5 s after the last output with `last_assistant_message`, the final reply's full markdown. A review reply came back with its `[REVIEW REPLY]` block intact, so replies don't need the transcript. `Stop` does not fire on an interrupt (Esc): the transcript records the partial assistant line with `isAbortedMidStream: true` and a user line `[Request interrupted by user]` with `interruptedMessageId`. API errors fire `StopFailure` (docs; not triggered here).
7. **`SubagentStop` also fires for internal agents** with `agent_type: ""`, one to two after each turn. One's `last_assistant_message` was the suggestion shown greyed in the input ("commit this"). The app must ignore it, or at least the ones with an empty `agent_type`.
8. **Sending a message:** bracketed paste (`ESC[200~ … ESC[201~`, lines separated by `\r`) puts a multi-line message in the input as one `[Pasted text #1 +17 lines]` placeholder without submitting; `\r` then submits. `UserPromptSubmit.prompt` has the text wrapped in `<pasted_content id="…">` … `</pasted_content id="…">` lines (short pastes arrive bare). A bare Enter on an empty input does not submit the greyed suggestion.
9. **Hazards when the app types for the user:**
   - Text the user typed but didn't send is joined onto the front of the paste (`half-typed note[REVIEW THREAD…`).
   - Ctrl+U clears only the current line. Ctrl+C clears the whole input when idle, but interrupts a running turn and, on an empty input, starts the exit sequence.
   - A message sent mid-turn is queued and answered as its own turn (its own `Stop`). Its `UserPromptSubmit` fires immediately and carries the running turn's `prompt_id`, so `prompt_id` can't pair a queued message with its reply.

   So the app should only submit when no turn is running and the user hasn't typed since the last submit (it sees every keystroke on its way to the PTY). Otherwise it pastes without Enter, or holds the message.
10. **Session identity:** interactive `--session-id <uuid>` and `--resume <uuid>` both work. Every hook input carries `session_id` and `transcript_path` (`~/.claude/projects/<cwd with separators as ->/<session>.jsonl`); the resumed session appends to the same file. `SessionStart` has `source` (`startup`, `resume`, …) and on resume `context_tokens` and `estimated_cache_write_usd`. `/exit` fires `SessionEnd` with `reason: "prompt_input_exit"` and prints the resume command.
11. **Status:** a `statusLine` command in the same `--settings` file receives, on every update: `cost.total_cost_usd`, `cost.total_duration_ms`, lines added and removed, `context_window` (tokens, `used_percentage`), `model`, `session_name` and `version`. That covers the Info tab's live numbers. Plan mode switched the model (the `ExitPlanMode` turn was `claude-sonnet-5-5` under `--model haiku`).
12. **Channels are blocked by the user's org.** A minimal channel server (newline-delimited JSON-RPC over stdio, declaring `experimental['claude/channel']`) started on Windows, loaded with `--mcp-config` and `--dangerously-load-development-channels server:<name>`, and Claude Code connected to it. But the session reported "blocked by org policy … Have an administrator set channelsEnabled: true", and a pushed `notifications/claude/channel` event was silently dropped. Not an option unless the org enables channels.
13. **The session inbox works, but the app can't use it.** Each interactive session listens on a named pipe (`\\.\pipe\LOCAL\cc-msg-…`, shown in `/status` and in `~/.claude/sessions/<pid>.json`; hooks get `CLAUDE_CODE_MESSAGING_SOCKET` and `CLAUDE_CODE_MESSAGING_TOKEN`). A message sent from another Claude session woke the idle session at once (no approval dialog when both are in the same mode), arrived as `<cross-session-message from="…" from-name="…" from-mode="prompting">`, was acted on, and its `[REVIEW REPLY]` came back in `Stop`. But the wire format after the `{"type":"auth","token":…}` line isn't documented, the pipe silently ignored a guessed message, and intercepting a real send to learn it was rightly refused. Revisit if the format gets documented.

**Decision: terminal.** The questions that had to hold (2–5 in the spike plan) do: waiting states are reported immediately with full data, turn ends carry the reply text, and a review can be submitted by pasting. The costs are the trust dialog, the "has the user typed" guard, and reading the transcript for interrupts and rejections. The app becomes a dashboard and review tool around the real Claude Code rather than a second interface to it. Sending a review as the user's own input isn't new: the headless stream also only takes user messages.

**How a review is sent into the terminal.** The backend owns each session's PTY and is its only writer; xterm.js forwards keystrokes through it, so the backend sees every key. It tracks, per session, whether a turn is running (`UserPromptSubmit` until `Stop`, `StopFailure` or an interrupt line in the transcript) and whether the input is dirty (any text typed since the last submit; escape sequences such as arrows and mouse reports don't count, history recall does). On "Submit review", if Claude is idle and the input is clean, it writes `ESC[200~` + the message (any `ESC[201~` in it stripped, newlines as `\r`) + `ESC[201~`, waits for the paste to land, then writes `\r`. Otherwise the review waits, shown as ready to send, and goes when both hold; a button puts it in the input box for the user to send instead. It never sends Ctrl+C or Esc to clear the input. The clipboard isn't involved: these are bytes on the PTY's input. A `UserPromptSubmit` containing the review header confirms the send (and marks the comments sent and in this turn); none within a few seconds is reported as a failed send. The reply is read from `Stop` as now. To test in that slice: the delay before Enter, large reviews, and the dirty tracking's edge cases.

### Terminal phase — done
How it works now is in §5.3 and §5.6.
1. Terminal tab: xterm.js plus `portable-pty`, one PTY per session, launched with `--session-id`/`--resume` and a per-launch `--settings` file. Renders correctly in xterm.js. The PTY gets the app's environment (the registry's lacked per-shell `PATH` entries, and hooks failed).
2. Hooks drive status, attention items and notifications: `http` hooks to a server in the app (a `curl` command hook for `SessionStart`, which doesn't allow `http`); the transcript tail adds interrupts and rejections. `Notification` wasn't needed: `PermissionRequest` is immediate.
3. Reviews and thread replies sent into the terminal through the outbox; replies read from `Stop`.
4. Retired the headless chat, approval cards, stream-json session controller and chat history (its table is dropped). Cost, MCP status and the dashboard's activity line went with them. The Plan and Info panels moved beside the terminal.

### Backlog phase — in progress
The road to starting feature sessions from the backlog (§5.8).
1. Done. drbacklog client in the backend: start, handshake, tool calls; `load_backlog`. Tests replay recorded exchanges.
2. Read-only Backlog view per repository: tasks by status with priority and epic, task details, and the file picker when drbacklog won't pick one.
3. Editing: add a task; edit title and description; move between TODO, DONE and CLOSED; priority and epic.
4. Done. Intake form: from a task, a headless one-shot `claude -p` proposes the branch name and the first message; the session starts with that message as the CLI's startup prompt.
5. Done: a PM terminal agent per repository in the main checkout (§5.9).
6. The PM agent starting feature sessions.

### Planning plugin spike (Dec 2026)
Question (backlog #23, slice 1): can the app ship its planning skills as a plugin passed with `--plugin-dir`? Verified on Windows against CLI 2.1.346 (native `claude.exe`) with a hand-made plugin holding two skills (`plan`, `build-slice`) whose bodies only print a marker. Runs were `claude -p` with `--output-format stream-json` on Haiku, Sonnet and Opus, from a folder inside this repository.

1. **Layout:** `<dir>/.claude-plugin/plugin.json` with `name`, `version` and `description`, plus `<dir>/skills/<skill>/SKILL.md` (frontmatter `name`, `description`). `claude plugin validate <dir>` passes, with a warning for the missing `author`. It lists what the plugin provides and fails under `--strict` only on that warning. The license and icon checks are for directory submissions and don't apply here.
2. **Naming:** skills are `agent-studio:plan` and `agent-studio:build-slice`, taken from the manifest's `name`. `system/init` lists them under both `skills` and `slash_commands`, and the plugin under `plugins` with `source: "agent-studio@inline"` and its real path. The CLI reads the folder in place and doesn't copy it to its plugin cache, so the files in app data are the ones that run.
3. **`--plugin-dir` forms:** a plugin folder, a folder holding plugin folders (each child loads), and a path containing a space all worked. Through a `.cmd` shim (`cmd /D /C shim.cmd … --plugin-dir "<path with space>"`) it also worked, so the existing `CMD_SPECIAL` guard on paths is enough. **But** `launch::interactive_command` doesn't pass `--append-system-prompt` to a shim at all, so a shim install gets the skills without the sentence that points the model at them (finding 5).
4. **Explicit invocation:** `/agent-studio:plan` as the prompt runs the skill (marker returned, Haiku, $0.006).
5. **The model invokes `plan` on its own only with the system-prompt sentence.** With `--append-system-prompt "Plans go in .claude/specs/<task#>-<slug>.md. Use the agent-studio:plan skill unless this repository defines its own planning flow."`, a first message of "I want to add a dark mode toggle…" or "Let's start on backlog task #7" led Sonnet and Opus to call `Skill` with `agent-studio:plan`. Given a task number, Sonnet first read the task from drbacklog and then called `plan`. Without the sentence, Opus started exploring the code instead. The skill's description alone isn't enough, so the sentence is required, and shim installs need another route for it (finding 3).
6. **Editing a skill during a session:** in a `-p --input-format stream-json` session, `SKILL.md` was edited between two `/agent-studio:plan` invocations. The transcript shows the old text injected both times, so headless sessions read a skill once. In an interactive session (checked by hand, 2026-12-14), an edit didn't apply by itself, but applied after `/reload-plugins`. So the Settings editor must tell the user that open sessions need `/reload-plugins` or a relaunch.
7. **Interactive auto-invocation is not reliable with the current sentence.** In a real interactive launch with the sentence, `/agent-studio:plan` showed in the menu and ran. But "I want to add a dark mode toggle to the settings page" (after `/clear`) went straight to code. Asked afterwards, the agent said it judged the change too small for a plan, although the instructions told it to use the skill. The headless runs in finding 5 did call it, so the "unless" wording leaves the model room to skip it.

Not checked: what happens when the user also has a plugin named `agent-studio` installed.

**Decided (2026-12-11):**
- **An app update keeps the user's edits.** On install, the app records a hash of each default file it writes, in a manifest in app data. When a new app version ships different defaults, each file that still matches its recorded hash is replaced, and its hash updated. An edited file is left alone, and Settings shows "a newer default is available" for it, with a diff and Reset to default. A file the user deleted stays deleted until Reset.
- **The scratchpad sentence says plans don't go there.** It gets a clause sending plans to `.claude/specs/` instead, so "working notes" doesn't draw specs away from the Plan panel.

### Phase 1: Foundation
1. Scaffold Tauri 2 + Vue 3 + Tailwind; SQLite store.
2. Repository registration; worktree create/list/remove through the git CLI.
3. `.worktreeinclude` resolution, copy preview, and copy manifest.
4. Basic dashboard listing sessions.

### Phase 2: Sessions & Attention
Built on the headless stream; items 1, 2, 3 (approval cards) and 6 were replaced in the terminal phase.
1. Session controller: long-lived process, message queue, interrupt/stop, crash recovery.
2. Chat tab with streaming text and tool calls.
3. Approval cards and the attention service; dashboard ordering; OS notifications.
4. Plan panel: the spec a planning skill writes to `.claude/specs/` (replaces the plan-mode flow). Now beside the terminal.
5. Info tab (settings files). Now a panel beside the terminal. "Continue in terminal" was dropped: the terminal is in the app.
6. Chat history saved by the app and replayed when a chat is reopened.

### Phase 3: Review Studio
1. Merge-base change set, file tree, Monaco diff.
2. Draft comments with anchoring and outdated detection.
3. Submit review, reply parsing, comment lifecycle.
4. "Ask about this" from the diff into chat — dropped with the chat; could come back as a reference pasted into the terminal's input.

### Phase 4: Merge & Teardown
1. Pre-checks, rebase, fast-forward merge, conflict handling with "Ask agent to resolve".
2. Teardown and discard.

---

## 10. Open Questions & Deferred Work

* **Dev-server ports:** depends heavily on project type (env var, framework config, Docker Compose, etc.). Deferred; `assignedPort` is reserved in the model. Options to explore later: per-repo "port strategy" plugins, or a single "active worktree" switch that points one dev server at the chosen worktree.
* **Environments (dropped, Dec 2026).** Running repositories inside a long-lived dev container (sessions, git and files all reached through `docker exec`) was considered and dropped: working in the container was too painful in practice. Agents, git and files run on the host. If it comes back, the shape was a small `run(command, args, cwd)` layer that `git`, `worktree`, `specs` and the launcher go through, with repository paths stored as strings in the environment's style.
* **Push gate (idea):** an `ask` permission rule on `git push` would turn each push into a permission prompt (and an attention item), answered after reviewing the diff. To verify: that `ask` rules still prompt in `auto` mode, and whether a `pre-push` hook is needed to make the gate hard.
* **Syncing `.claude/` changes back:** copies diverge by design. Possibly a "sync back" diff/apply action for changes an agent makes to skills or rules.
* **Comment reply parsing** relies on the agent following the `C<n>:` convention; consider a structured-output turn if it's unreliable.
* **Background agents:** the CLI has `claude agents` / background sessions and a `--worktree` flag. The app manages worktrees itself for control over include copying and future port handling, but this is worth revisiting.
* **Merge strategy** settings (squash, merge commit) per repo.
* **Specs folder setting:** `.claude/specs` is fixed; a per-repo override if another layout is needed.
* **Shell choice for other users:** the Shell button always runs Windows Terminal (`wt -d`); its default profile picks the shell. If others use the app (a team demo came up: half use PowerShell, some cmd, mostly not through Windows Terminal), add a fallback when `wt` is missing (PowerShell in a new console in the worktree) or a setting: Windows Terminal, PowerShell or cmd.
* **Status line (not planned):** a `statusLine` command in the per-launch settings gets cost, duration, lines changed, context use and model on every update (terminal spike, finding 11). Skipped (Dec 2026): not needed for the workflow; `/usage` in the terminal, or the user's own `statusLine` in `~/.claude/settings.json` (which the app's terminals show), covers it. Worth revisiting only for cross-session numbers on the dashboard.
* **Terminal-path gaps:** the outbox counts typed and erased characters, but after an edit it can't follow (a paste, history recall, Tab, a cursor move, a word or line delete) it waits until Enter or Ctrl+C, or until the user presses "Send anyway"; the outbox is in memory only; the input shapes of `StopFailure`, `PostToolUseFailure` and `PermissionDenied` are from the docs, not captured; the terminal is always dark.
* **Activity log of automatic approvals (dropped with the stream):** the headless stream reported each tool's permission decision (mode vs. classifier). Whether hooks carry it is unverified.
* **Backlog view and a project manager agent:** read and edit the repo's drbacklog backlog in the app (by running the drbacklog server and calling its tools), and a per-repo terminal agent in the main checkout for docs and backlog work. The app must never remove that checkout or its branch.

---

## 11. Releases and updates

* **Releases:** release-please (`.github/workflows/release.yml`) keeps a release PR open from the Conventional Commits on `main`. Merging it tags the release; a Windows job then builds the NSIS installer with `tauri-action` and attaches it, with the signed `latest.json`. The version lives only in `package.json` (`tauri.conf.json` points at it). Windows only; the installer installs per user.
* **Signing:** updates are signed with the user's minisign key; CI has the private key as the `TAURI_SIGNING_PRIVATE_KEY` (and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`) secrets, and the public key is in `tauri.conf.json`. A local `pnpm tauri build` needs the private key in the environment. A lost key means a new pair, and copies installed before it must be reinstalled by hand once.
* **Updating:** at startup (not in dev builds) the app asks the updater for `releases/latest/download/latest.json` on GitHub. A newer version shows a banner; **Install and restart** downloads it with progress, runs the installer (passive mode) and relaunches. It never installs on its own, since restarting ends the agents running in the app (their conversations resume). A failed check at startup (offline, no release yet) shows nothing.
* **Settings:** a gear beside **Add repository…** opens app-wide settings. It shows the installed version and **Check for updates**, which checks again without restarting: it reports up to date, the newer version (and shows the banner again if it was closed with **Later**) or why the check failed. The app doesn't check on its own after startup. Dev builds check but don't install, since the installer would replace the installed app.
