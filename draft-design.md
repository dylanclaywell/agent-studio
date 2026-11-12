# Agent Studio — Design Document (Draft v2)

## 1. Overview

**Agent Studio** is a local-first desktop app for running several Claude Code agents in parallel, each in its own Git worktree, and reviewing their work the way you would a GitHub PR — without leaving your machine or creating remote PRs.

The app is built around one question: **"What needs me next?"** Every agent event that needs a human (a permission request, a question, a finished change set, an error) becomes an attention item, and the dashboard is ordered by those items.

### Goals

* **Isolated sessions:** each feature gets its own worktree, branch, and Claude session.
* **Attention-first dashboard:** sessions waiting on the user rise to the top; nothing blocks silently.
* **Approval cards:** agent permission prompts surface in the app instead of stalling a headless process.
* **Local PR review:** review the change set in a diff view, draft line comments, and submit them as one batched review.
* **Conversation with the session:** plan a feature with the agent before it writes code, and discuss the change set as a whole, from inside the app or in a terminal.
* **No team contamination:** nothing the app needs is committed to the repository.

### Non-goals (for now)

* Dev-server port management (see §10). Interim workflow: run the dev server from whichever worktree you are testing.
* Remote GitHub PRs, CI integration, or multi-user collaboration.

---

## 2. Technical Stack

| Layer | Technology | Notes |
| --- | --- | --- |
| Desktop shell | **Tauri 2 (Rust)** | Small footprint; native process control for long-lived CLI children. |
| Frontend | **Vue 3 (Composition API, Vite)** | `shallowRef` for Monaco instances and high-frequency stream buffers. |
| Styling | **Tailwind CSS** | Dark mode from the start. |
| Diff view | **Monaco Diff Editor** | One editor for the focused file; file tree for navigating the change set. |
| Git | **`git` CLI** for worktree, rebase, merge, prune; **`git2`** for reading diffs/status if it proves faster | `git2`'s worktree support is limited; the CLI is the source of truth for mutations. |
| Agent | **Claude Code CLI** in streaming mode | Long-lived process per active session, JSON over stdin/stdout (§5.3). |
| Persistence | **SQLite** in the app data directory | Sessions, comments, reviews, attention items, copy manifests. |
| Notifications | **`tauri-plugin-notification`** | OS notifications for blocking attention items. |

---

## 3. Architecture

```
┌──────────────────────────── Vue 3 Frontend (WebView) ────────────────────────────┐
│  Attention Dashboard │ Session View: [Chat] [Review] [Info]  │ Approval Cards    │
└───────────┬──────────────────────────┬───────────────────────────────┬───────────┘
            │        Tauri IPC (commands ↓ / events ↑)                 │
┌───────────┴──────────────────────────┴───────────────────────────────┴───────────┐
│  Worktree Manager     Session Controller        Attention Service    Store       │
│  (git CLI / git2,     (one claude process per   (queue, priority,   (SQLite)     │
│   include copying)     active session; locks)    OS notifications)               │
└───────────┬──────────────────────────┬───────────────────────────────────────────┘
            ▼                          ▼
   Repo + worktrees on disk    claude -p --input-format stream-json
   (../<repo>-<feature>)                --output-format stream-json ...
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
| `AWAITING_USER` | Blocked on an approval card or a question from the agent. |
| `NEEDS_REVIEW` | Agent finished a turn and the change set is ready to review. |
| `IDLE` | No process running, nothing pending. |
| `IN_TERMINAL` | Handed off to an external terminal; the app does not write to this session. |
| `MERGED` | Branch merged and worktree torn down (kept for history). |
| `ERROR` | Process crashed, git operation failed, or merge conflict. |

---

## 5. Modules

### 5.1 Attention Dashboard

The home screen is a prioritized list of sessions.

* **Grouping, top to bottom:**
  1. **Needs you:** sessions with open attention items, ordered by item priority, then age.
  2. **Working:** `RUNNING` / `PLANNING` sessions, with a one-line summary of the latest activity.
  3. **Idle & done:** everything else, most recent first.
* **Attention priority (highest first):**
  1. Permission request (agent is blocked)
  2. Agent question (agent ended its turn asking something)
  3. Error / merge conflict
  4. Ready for review
* **Notifications:** blocking items (1–3) raise an OS notification when the app window is not focused. A badge/count shows the open items across all sessions.
* Clicking an item opens the session at the right place: the approval card, the chat, or the Review tab.

### 5.2 Worktree Manager

* **New Feature dialog:**
  * Inputs: feature/branch name, base branch (default `main`), the initial prompt, and whether to start in plan mode (default on).
  * **Copy preview:** before anything is created, shows the exact list of files that will be copied into the worktree (from `.worktreeinclude`), so you can see what `.claude/` content, env files, etc. the session will receive.
  * **Session preview:** a "this session will have…" panel built by reading the files on disk (§5.6).
* **Provisioning:**
  * `git worktree add -b <branch> <path> <base>`; default path `../<repo>-<sanitized-feature>`, configurable.
  * Copy files matching `.worktreeinclude` (gitignore syntax; only files that are also gitignored, the same semantics as Claude Code's own worktree support).
  * Files are **copied, not symlinked.** Edits an agent makes to `.claude/` inside its worktree stay there. A "sync back" action may come later (§10).
  * The list of copied files is stored with the session and shown in its Info tab.
* **Keeping the repo clean:** the app keeps its own state in the app data directory. Local-only files the user doesn't want committed (`.worktreeinclude` itself, `.claude/`) go in `.git/info/exclude`, which is never committed and is shared by every worktree of the repo. The app can offer to add entries there.

### 5.3 Session Controller

One long-lived CLI process per active session:

```
claude -p --input-format stream-json --output-format stream-json --verbose \
       --include-partial-messages --permission-prompts host \
       --permission-mode <plan|default|acceptEdits> \
       (--session-id <uuid> | --resume <uuid>)
```

* Runs with the worktree as its working directory.
* User messages (chat, reviews) are written to stdin as JSON messages. Output events are parsed and forwarded to the frontend:
  * the `system` init event → session info (§5.6)
  * partial text and tool-use events → chat stream
  * permission requests → approval cards (§5.4)
  * the result event → turn complete; status → `NEEDS_REVIEW`, `AWAITING_USER`, or `IDLE`
* **One writer per session.** The controller is the only thing allowed to send to a session. Reviews and chat messages sent while the agent is mid-turn are queued and sent in order.
* **Plan mode:** new features start in plan mode by default. The user refines the plan in chat, then clicks **Approve plan & start**, which switches the permission mode and tells the agent to proceed.
* **Stop / interrupt:** the user can interrupt the current turn or stop the process. Idle processes may be shut down after a timeout and restarted with `--resume` on the next message.
* **Crash recovery:** on app start, sessions that were `RUNNING` are marked `ERROR` with a "Resume" action. The session ID is stable, so resuming is just restarting the process with `--resume`.
* **Windows:** resolve the actual `claude` executable (native install vs. an npm `.cmd` shim) before spawning; watch for long-path issues in worktree paths.

### 5.4 Approval Cards

* Permission requests from the CLI become attention items and render as cards: the tool, its input (a command, a file path plus a diff preview for edits), and the agent's stated reason if there is one.
* Actions: **Allow once**, **Allow for this session** (e.g. this command prefix), **Deny**, **Deny with message** (the message is sent back to the agent).
* Cards appear inline in the session's chat and in the dashboard's "Needs you" group.
* Per-repo defaults (pre-allowed tools) can be configured to cut down on routine prompts.

### 5.5 Review Studio (Diff & Comments)

* **Change set:** `git diff <merge-base>` against the worktree, including uncommitted and untracked files, so the diff contains only the agent's work, not changes made on `main` since the branch was created.
* **Layout:** file tree with per-file change counts on the left; Monaco diff editor for the selected file (side-by-side or inline). Monaco instances held in `shallowRef`.
* **Drafting comments:** click a gutter line or select a range to open a comment box. Comments are **drafts** until the review is submitted.
* **Anchoring:** each comment stores the file, line range, side, the code snippet, a few lines of surrounding context, and the commit/content hash it was written against. When the diff refreshes, comments are re-located by snippet + context. Comments that can't be placed are marked **outdated** (shown in a list, not on a line).
* **Submit review:** sends all draft comments plus an optional overall message as **one** message to the session (format in §7). The review then shows as submitted, and the session's next turn is linked to it.
* **Ask about this:** from any file or hunk, a quick action inserts a reference into the chat composer for open-ended discussion.
* **Comment lifecycle:** `draft` → `submitted` → `addressed` (agent replied to it) → `resolved` (user) — or `outdated`.

### 5.6 Chat Panel & Session Info

* **Chat tab:** the full conversation with the session, with streaming text, collapsible tool calls, inline approval cards, and submitted reviews shown as a single entry. Used for planning a feature, follow-ups, and discussing the change set as a whole.
* **Open in terminal:** an escape hatch for the full interactive CLI.
  * The controller first stops its own process for the session, then opens a terminal in the worktree running `claude --resume <uuid>` (Windows Terminal via `wt -d <path> ...` when available; terminal is configurable).
  * Status becomes `IN_TERMINAL`; chat and review submission are disabled for this session.
  * Returning: a **"Done in terminal"** action (plus best-effort process detection) releases the lock. The app re-reads the session and continues with `--resume`.
* **Info tab:**
  * **Live:** from the CLI's init event: model, permission mode, tools, MCP servers, slash commands, agents, skills.
  * **Pre-launch:** from files on disk: `.claude/` (skills, agents, commands, `settings.json`), `.mcp.json`, and the user-level `~/.claude`.
  * **Copied files:** the manifest recorded at provisioning time.

### 5.7 Merge & Teardown

1. **Pre-checks:** the session is idle, the worktree has no uncommitted changes (or the user commits them, possibly by asking the agent), and the main checkout is clean.
2. **Update branch:** rebase the feature branch onto the current base in its worktree.
   * **On conflict:** abort the rebase, create an `ERROR` attention item, and offer **"Ask agent to rebase and resolve"** (sent as a chat message) or "Open in terminal".
3. **Merge:** `git merge --ff-only <branch>` in the main checkout. Merge commits / squash can be a per-repo setting later.
4. **Teardown:** `git worktree remove <path>`, `git worktree prune`, optionally delete the branch. The session record is kept as `MERGED`.

A **Discard** action does the teardown without merging, after confirmation.

---

## 6. Data Models

```typescript
type SessionStatus =
  | 'PROVISIONING' | 'PLANNING' | 'RUNNING' | 'AWAITING_USER'
  | 'NEEDS_REVIEW' | 'IDLE' | 'IN_TERMINAL' | 'MERGED' | 'ERROR';

interface Repository {
  id: string;
  path: string;              // main checkout
  defaultBase: string;       // e.g. "main"
  worktreeRoot?: string;     // override for where worktrees are created
}

interface Session {
  id: string;
  repoId: string;
  title: string;
  branchName: string;
  baseBranch: string;
  worktreePath: string;
  claudeSessionId: string;   // UUID generated by the app, passed via --session-id
  status: SessionStatus;
  permissionMode: 'plan' | 'default' | 'acceptEdits';
  copiedFiles: string[];     // manifest from .worktreeinclude
  assignedPort?: number;     // reserved; not used yet (see §10)
  createdAt: string;
  updatedAt: string;
}

type AttentionKind = 'PERMISSION' | 'QUESTION' | 'ERROR' | 'REVIEW_READY';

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
  filePath: string;
  side: 'original' | 'modified';
  startLine: number;
  endLine: number;
  codeSnippet: string;
  contextBefore: string;
  contextAfter: string;
  anchorRef: string;         // commit or content hash when written
  body: string;
  status: 'draft' | 'submitted' | 'addressed' | 'resolved' | 'outdated';
  createdAt: string;
}

interface Review {
  id: string;
  sessionId: string;
  summary?: string;          // overall message
  commentIds: string[];
  submittedAt: string;
}
```

---

## 7. Review Prompt Format

Comments get short IDs so the agent can respond to each one, and the app can link replies to comments.

```text
[CODE REVIEW]
Overall: <optional summary from the user>

[C1] src/auth/login.ts, lines 42–43 (modified)
    const token = user.token;
Comment: Wrap this in optional chaining and throw a 401 if missing.

[C2] src/auth/session.ts, line 10 (modified)
    ...
Comment: ...

Address each comment. When done, reply with one line per comment
starting with its ID (e.g. "C1: ...") describing what you changed,
or why you didn't.
```

The app parses `C<n>:` lines from the final response to mark comments `addressed` and attach the reply. If parsing fails, the full response still appears in chat.

---

## 8. IPC Commands & Events

| Type | Name | Payload | Description |
| --- | --- | --- | --- |
| Command | `add_repository` | `{ path }` | Register a repo. |
| Command | `preview_worktree` | `{ repoId, branchName }` | Returns the copy list and the session preview. |
| Command | `create_session` | `{ repoId, branchName, baseBranch, prompt, planMode }` | Provision the worktree, start the agent. |
| Command | `send_message` | `{ sessionId, text }` | Chat message (queued if the agent is mid-turn). |
| Command | `approve_plan` | `{ sessionId }` | Leave plan mode and start implementing. |
| Command | `respond_permission` | `{ itemId, decision, scope?, message? }` | Answer an approval card. |
| Command | `get_diff` | `{ sessionId, filePath? }` | Change set file list or one file's original/modified text. |
| Command | `save_draft_comment` / `delete_draft_comment` | `ReviewComment` / `{ id }` | Draft management. |
| Command | `submit_review` | `{ sessionId, summary? }` | Batch the drafts into one message. |
| Command | `interrupt_session` / `stop_session` | `{ sessionId }` | Interrupt the turn / stop the process. |
| Command | `open_in_terminal` / `release_terminal` | `{ sessionId }` | Terminal handoff and return. |
| Command | `merge_session` / `discard_session` | `{ sessionId }` | §5.7. |
| Event | `session-stream` | `{ sessionId, event }` | Normalized chat stream events (text delta, tool use, result). |
| Event | `session-status` | `{ sessionId, status }` | Status changes. |
| Event | `session-info` | `{ sessionId, info }` | Parsed init event. |
| Event | `attention-changed` | `{ item }` | Item created or resolved. |
| Event | `diff-changed` | `{ sessionId }` | Worktree changed; frontend refreshes the diff and re-anchors comments. |

---

## 9. Roadmap

### Phase 0: CLI Spike (de-risk)
1. Confirm the stream-json input/output protocol end to end on Windows: spawning, sending messages, the partial-message event shape.
2. Confirm the host permission protocol (`--permission-prompts host`): request shape and how responses are sent.
3. Check when the init event arrives (at process start, or only after the first message).
4. Confirm mid-session permission-mode switching (plan → edit) or the fallback (restart with `--resume`).

### Phase 1: Foundation
1. Scaffold Tauri 2 + Vue 3 + Tailwind; SQLite store.
2. Repository registration; worktree create/list/remove through the git CLI.
3. `.worktreeinclude` resolution, copy preview, and copy manifest.
4. Basic dashboard listing sessions.

### Phase 2: Sessions & Attention
1. Session controller: long-lived process, message queue, interrupt/stop, crash recovery.
2. Chat tab with streaming text and tool calls.
3. Approval cards and the attention service; dashboard ordering; OS notifications.
4. Plan mode flow with "Approve plan & start".
5. Info tab (live and pre-launch); Open in terminal handoff.

### Phase 3: Review Studio
1. Merge-base change set, file tree, Monaco diff.
2. Draft comments with anchoring and outdated detection.
3. Submit review, reply parsing, comment lifecycle.
4. "Ask about this" from the diff into chat.

### Phase 4: Merge & Teardown
1. Pre-checks, rebase, fast-forward merge, conflict handling with "Ask agent to resolve".
2. Teardown and discard.

---

## 10. Open Questions & Deferred Work

* **Dev-server ports:** depends heavily on project type (env var, framework config, Docker Compose, etc.). Deferred; `assignedPort` is reserved in the model. Options to explore later: per-repo "port strategy" plugins, or a single "active worktree" switch that points one dev server at the chosen worktree.
* **Syncing `.claude/` changes back:** copies diverge by design. Possibly a "sync back" diff/apply action for changes an agent makes to skills or rules.
* **Terminal-close detection:** `wt` hands the process off, so the app may not be able to watch it directly. The "Done in terminal" button is the reliable path.
* **Comment reply parsing** relies on the agent following the `C<n>:` convention; consider a structured-output turn if it's unreliable.
* **Background agents:** the CLI has `claude agents` / background sessions and a `--worktree` flag. The app manages worktrees itself for control over include copying and future port handling, but this is worth revisiting.
* **Merge strategy** settings (squash, merge commit) per repo.
