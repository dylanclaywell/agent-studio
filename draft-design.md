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
| Git | **`git` CLI** for everything: worktrees, rebase, merge, and reading diffs, status and file contents | One tool for reads and writes, with git's own config, hooks and worktree handling; `git2` isn't used. |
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
│  (git CLI,            (one claude process per   (queue, priority,   (SQLite)     │
│   include copying)     active session; locks)    OS notifications)               │
└───────────┬──────────────────────────┬───────────────────────────────────────────┘
            ▼                          ▼
   Repo + worktrees on disk    claude -p --input-format stream-json
   (.claude/worktrees/<feature>)        --output-format stream-json ...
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
| `IN_TERMINAL` | Another `claude` process (normally "Continue in terminal") has the session open; the app won't start one until it's gone. |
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

### 5.3 Session Controller

One long-lived CLI process per active session:

```
claude -p --input-format stream-json --output-format stream-json --verbose \
       --include-partial-messages --permission-prompt-tool stdio \
       --permission-mode <plan|manual|acceptEdits> \
       (--session-id <uuid> | --resume <uuid>) \
       --append-system-prompt <review conventions>
```

`--append-system-prompt` (checked against CLI 2.1.339) adds one line to the default system prompt describing the review and thread messages and their `[REVIEW REPLY]` block (`reviews::SYSTEM_PROMPT`), so the agent knows them from a session's start. The CLI records a conversation's system prompt on its first request and reuses it on every request and resume until the conversation is compacted (`--system-prompt-snapshot`, on by default), so the text reaches conversations started after it was added or changed. It's only passed when the CLI is a native executable: through an npm `.cmd` shim, `cmd` can mangle a quoted argument, and each message carries its own instructions anyway.

Verified against CLI 2.1.322 in the Phase 0 spike (§9):

* **`--permission-prompt-tool stdio` is required** for approval cards. It is not listed in `--help`. Without it, prompts are denied automatically (`system/permission_denied`, decision source `config`) and nothing reaches the host, even with `--permission-prompts host` and an `initialize` handshake.
* **Permission mode names:** the flag accepts `manual` (there is no `default`), but events report that mode as `"default"`. Other values: `acceptEdits`, `auto`, `bypassPermissions`, `dontAsk`, `plan`.
* **Startup handshake:** the host sends `{"type":"control_request","request_id":…,"request":{"subtype":"initialize"}}` right after spawning. The `control_response` (≈1–2 s) already lists the session's slash commands and skills, before any user message. SessionStart hooks also run at startup (`system/hook_started`, `hook_response`).
* **The `system/init` event arrives only after the first user message**, and again at the start of every turn. It carries `tools`, `mcp_servers`, `slash_commands`, `agents`, `skills`, `plugins`, `model`, `permissionMode`, `claude_code_version`, `cwd`, and more.
* **User messages:** `{"type":"user","message":{"role":"user","content":"…"},"parent_tool_use_id":null,"session_id":"<uuid>"}`, one JSON object per line.
* **Output while a turn runs:** `stream_event` wrappers around the API stream (`text_delta`, `thinking_delta`, `input_json_delta` for tool input), plus complete `assistant` / `user` (tool results) messages, `system/status` (`"requesting"`, and `permissionMode` when it changes), and `rate_limit_event`. A turn ends with one `result` event (`success` or `error_during_execution`) carrying `result` text, `total_cost_usd`, usage, and `permission_denials`.
* **`--session-id` and `--resume`** both work as designed. A resumed process remembers earlier turns.

Behavior:

* Runs with the worktree as its working directory.
* User messages (chat, reviews) are written to stdin as JSON messages. Output events are parsed and forwarded to the frontend:
  * the `initialize` response and the `system/init` event → session info (§5.6)
  * partial text and tool-use events → chat stream
  * `can_use_tool` control requests → approval cards (§5.4)
  * the result event → turn complete; status → `NEEDS_REVIEW`, `AWAITING_USER`, or `IDLE`
  * the result event's `total_cost_usd` → per-session cost tracking (cheap to show; worth having)
* **One writer per session.** The controller is the only thing allowed to send to a session. Reviews and chat messages sent while the agent is mid-turn are queued and sent in order.
* **Permission mode per session:**
  * Each session has a **working mode** (`auto`, `manual`, `acceptEdits`, …). It defaults to the repository's setting if there is one, otherwise the user's `defaultMode` from `~/.claude/settings.json` (for most users of this app, `auto`). The New Feature dialog shows the default and lets you change it.
  * The session header has a mode switcher that changes the running session with a `set_permission_mode` control request. No restart needed.
  * The app always passes `--permission-mode` explicitly, so it knows the mode rather than inferring it from settings.
  * Verified: `auto` works headless. Routine edits are accepted by the mode (`reason_type: "mode"`), and Bash commands go through auto mode's classifier (`reason_type: "classifier"`). In the spike, an explicitly requested `git push --force` was accepted by the classifier with no card. Whether the classifier ever escalates to the host as a `can_use_tool` request, or only denies, is unverified.
* **Planning** is not Claude Code's plan mode. The user plans with a skill in the normal conversation: it writes a spec to `.claude/specs/<feature or ticket>.md` in the worktree (gitignored, so it lives and dies with the worktree), split into small committable slices, and the agent works through it. The chat shows the spec in a **Plan panel** (§5.6). The UI doesn't offer starting in plan mode, but the app still handles it if the agent enters plan mode itself: when the agent finishes planning it calls the `ExitPlanMode` tool, which arrives as a `can_use_tool` request whose `input.plan` holds the plan text. That request **is** the "Approve plan & start" card. Denying it with a message keeps the agent planning, with the message as feedback. Allowing it switches the session to `default` (manual), and the agent starts implementing in the same turn. So **on approval the app immediately sends `set_permission_mode` with the session's working mode**, so an `auto` session doesn't fall back to manual prompts.
* **Stop / interrupt:** the user can interrupt the current turn (control request `{"subtype":"interrupt"}`; the turn ends with a `result` of subtype `error_during_execution`, and the process keeps accepting messages) or stop the process. Idle processes may be shut down after a timeout and restarted with `--resume` on the next message.
* **Crash recovery:** on app start, sessions that were `RUNNING` are marked `ERROR` with a "Resume" action. The session ID is stable, so resuming is just restarting the process with `--resume`.
* **Windows:** resolve the actual `claude` executable (the native install is `%USERPROFILE%\.local\bin\claude.exe`; an npm install would be a `.cmd` shim) before spawning; watch for long-path issues in worktree paths.

### 5.4 Approval Cards

* Permission requests arrive as `{"type":"control_request","request_id":…,"request":{"subtype":"can_use_tool","tool_name","display_name","input","description","permission_suggestions","tool_use_id"}}`. They become attention items and render as cards: the tool, its input (a command, a file path plus a diff preview for edits), and the description.
* The host answers with `{"type":"control_response","response":{"subtype":"success","request_id":…,"response":{"behavior":"allow","updatedInput":{…}}}}`, or `{"behavior":"deny","message":"…"}`. Both verified.
* Actions: **Allow once**, **Allow for this session**, **Deny**, **Deny with message** (the message is sent back to the agent). "Allow for this session" returns the CLI's `permission_suggestions` as `updatedPermissions` in the allow response (verified with `{"type":"setMode","mode":"acceptEdits","destination":"session"}` for a file write).
* **Suggestions are not always session-scoped.** For Bash the CLI suggests `{"type":"addRules","rules":[{"toolName":"Bash","ruleContent":"git add *"}],"behavior":"allow","destination":"localSettings"}`, which would write a permanent rule into the worktree's `.claude/settings.local.json`. "Allow for this session" must rewrite each suggestion's `destination` to `session` before returning it (not yet verified that the CLI accepts this).
* Cards appear inline in the session's chat and in the dashboard's "Needs you" group.
* **Activity log of automatic approvals.** In `auto` (and `acceptEdits`), most actions are approved without a card, so the user would otherwise have no record of them. Each tool result carries `tool_result_meta[].permission_decision` (`decision`, `source`, `reason_type`). The app records these per session. The log is a filterable list in the session, and classifier-approved commands that look risky (force push, deletes, network calls) are flagged in the Review tab so they're seen before merging.
* Per-repo defaults (pre-allowed tools) can be configured to cut down on routine prompts.

### 5.5 Review Studio (Diff & Comments)

* **Change set:** `git diff <merge-base>` against the worktree, including uncommitted and untracked files, so the diff contains only the agent's work, not changes made on `main` since the branch was created.
* **Layout:** file tree with per-file change counts on the left; Monaco diff editor for the selected file (side-by-side or inline). Monaco instances held in `shallowRef`.
* **Drafting comments:** click a gutter line or select a range to open a comment box. Comments are **drafts** until the review is submitted.
* **Anchoring:** each comment stores the file, line range, side, the code snippet, a few lines of surrounding context, and the commit/content hash it was written against. When the diff refreshes, comments are re-located by snippet + context. Comments that can't be placed are marked **outdated** (shown in a list, not on a line). Placement is worked out each time comments are listed and isn't written back, so a comment whose code returns is placed again.
* **Submit review:** sends all draft comments plus an optional overall message as **one** message to the session (format in §7). The review then shows as submitted, and the session's next turn is linked to it.
* **Ask about this:** from any file or hunk, a quick action inserts a reference into the chat composer for open-ended discussion.
* **Threads:** once the agent has replied, a comment is a thread: the user can answer in it, and each answer is sent to the agent **at once, on its own** (format in §7), queued if the agent is mid-turn. The first review is still one batched message; only follow-ups in a thread are sent singly. The agent answers in the reply block, questions back included, and the answer joins the thread.
* **Comment lifecycle:** `draft` → `submitted` (waiting for a reply) → `addressed` (agent replied) → `resolved` (user) — or `outdated`. An answer in the thread puts it back to `submitted`. If a turn that was asked about a comment ends without answering it (no block for it, or the turn was interrupted or the process exited), the comment is flagged and its thread points the user to the chat rather than waiting for ever.

### 5.6 Chat Panel & Session Info

* **Plan panel:** beside the chat, the newest spec in the worktree's `.claude/specs/` (or the one picked), rendered as markdown with raw HTML disabled. It opens itself when a spec first appears and reloads when the agent writes the spec or a turn ends. Links open in the browser.
* **Chat tab:** the full conversation with the session, with streaming text, collapsible tool calls, inline approval cards, and submitted reviews shown as a single entry. Used for planning a feature, follow-ups, and discussing the change set as a whole.
* **Chat history:** the app saves the events a chat is rebuilt from (what the user sent, the agent's complete messages and tool results, turn endings, problems, exits with an error) to SQLite as it sends them, and a reopened chat replays them through the same reducer as live events. Streaming deltas and subagent messages aren't saved; very long strings (mostly tool output) are shortened. To avoid showing anything twice, the frontend asks for the newest saved row once it is listening, and loads only rows up to it. Turns taken outside the app (a terminal) aren't recorded, and the CLI's own transcript files aren't read: they're an internal format, outside the stream protocol the app verifies.
* **The terminal is the escape hatch for everything interactive** (plugins, MCP logins, `/login`, settings commands), so the app doesn't rebuild the CLI's settings workflows. Two actions, in Windows Terminal (`wt -d <worktree> ...`):
  * **Open a terminal:** a fresh `claude` in the worktree. It doesn't touch the session's conversation, so it needs no handoff and can be used at any time.
  * **Continue in terminal:** `claude --resume <uuid>`, to carry on this conversation interactively. Allowed only from rest: no turn running and no open permission or question. If the app's process is alive but idle, it is stopped first (the next message resumes it).
  * **One writer, checked before every start.** Before launching a CLI process for a session, the app looks for a running `claude` whose command line contains the session id (`Win32_Process` on Windows). If one exists, the start is refused ("open in a terminal or another program; close it there first") and the session shows as `IN_TERMINAL`. Coming back is just sending a message from the app; there is no "Done in terminal" button. This also catches a `claude --resume` started by hand. To verify before relying on it: that the command line seen through `Win32_Process` includes `--resume <uuid>` when launched via `wt`, and how long the lookup takes. Known gap: a conversation resumed with `/resume` inside an already-open `claude` has no id on its command line and can't be detected.
* **Info tab:**
  * **Live:** from the CLI's `initialize` response and init event: model, permission mode, tools, MCP servers, slash commands, agents, skills.
  * **Pre-launch:** from files on disk: `.claude/` (skills, agents, commands, `settings.json`), `.mcp.json`, and the user-level `~/.claude`.
  * **Copied files:** the manifest recorded at provisioning time.
  * **Settings:** the settings files that apply to the session (`~/.claude/settings.json`, the worktree's `.claude/settings.json` and `.claude/settings.local.json`, and `.mcp.json`), whether each exists, **Open** (default editor) and **Create** for local settings. The CLI reads settings at start, so **Restart to apply** stops a running agent; the next message resumes it. No structured settings screens: plugins and MCP management stay in the terminal.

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
  claudeSessionId: string;   // UUID generated by the app, passed via --session-id
  status: SessionStatus;
  workingMode: PermissionMode;   // the mode to run in outside of planning
  currentMode: PermissionMode | 'plan'; // as last reported by the CLI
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
  label?: string;            // its ID in the review message (C1, ...), set on submit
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

End your reply with this block, one line per comment, starting with its ID,
saying what you changed or why you didn't:
[REVIEW REPLY]
C1: ...
C2: ...
[/REVIEW REPLY]
Write anything else before the block.
```

Comments are numbered in file and line order, with the lines they have when the review is sent. Numbering carries on across a session's reviews (a second review after C1–C3 starts at C4), so an ID names one comment in the session's conversation. Outdated drafts aren't sent and stay drafts. If any comment is on the `original` side, a line explains that it means the base branch's version of the file. The message is sent like a chat message (queued if the agent is mid-turn), and the drafts are marked `submitted` only once it's sent. The header names the app, so the agent can tell the message didn't come from the user typing it.

The app reads the `C<n>:` lines inside the agent's last `[REVIEW REPLY]` block, and nothing outside it, to mark comments `addressed` and attach each reply; the agent can explain at length before the block. It's read from each turn's final response and added to the matching comments' threads before the turn's end is announced; a resolved comment takes no more replies. IDs are unique within a session; for comments from before that (when each review started again at C1), a reply goes to the comment that turn was asked about (the app notes which comments a message carries before sending it, and which turn that message starts, since messages queue), then to one still waiting for a reply, then to the newest review's. Parsing allows list markers and bold or code around the IDs, a missing end marker, and replies over several lines. If there's no block, or it can't be read, the full response still appears in chat. Checks to run after changes (tests, lint) are left to the repository's own instructions, not this message.

An answer in a comment's thread is sent as its own message:

```text
[REVIEW THREAD from Agent Studio]
More on review comment C2: src/auth/session.ts, line 10 (modified)
    const session = load(id);
Comment: Why load it twice?
You: The second load picks up the refreshed token.
Reviewer, now: Can the refresh return it instead?

Answer in the review thread, not the chat: put your whole answer in this block,
even if it's a question back to the reviewer, who reads and answers it in the
thread. Change code only if the reviewer asks for a change.
[REVIEW REPLY]
C2: ...
[/REVIEW REPLY]
```

The thread so far is included, since the agent may have moved on since.

---

## 8. IPC Commands & Events

| Type | Name | Payload | Description |
| --- | --- | --- | --- |
| Command | `add_repository` | `{ path }` | Register a repo. |
| Command | `preview_worktree` | `{ repoId, branchName }` | Returns the copy list and the session preview. |
| Command | `create_session` | `{ repoId, branchName, baseBranch, prompt }` | Provision the worktree, start the agent. |
| Command | `send_message` | `{ sessionId, text, plan? }` | Chat message (queued if the agent is mid-turn). Starts the process if it isn't running (`--resume` once the conversation exists); `plan` starts it in plan mode (kept for tests; not offered in the UI). |
| Command | `respond_permission` | `{ itemId, decision, message?, answers? }` | Answer the request behind a PERMISSION or QUESTION attention item: `decision` is `allowOnce`, `allowForSession` or `deny` for a permission (plan approval is the `ExitPlanMode` request), and `answer` (with `answers`: question text → label) or `deny` for a question. |
| Command | `set_permission_mode` | `{ sessionId, mode }` | Change the session's permission mode (`set_permission_mode` control request). |
| Command | `get_diff` | `{ sessionId, filePath? }` | Change set file list or one file's original/modified text. |
| Command | `save_draft_comment` / `delete_draft_comment` | `ReviewComment` / `{ id }` | Draft management. |
| Command | `submit_review` | `{ sessionId, summary? }` | Batch the drafts into one message (§7). Returns the review and the message text. |
| Command | `resolve_comment` | `{ id }` | Mark a submitted or addressed comment resolved. |
| Command | `reply_to_comment` | `{ sessionId, commentId, body }` | Send an answer in a comment's thread to the agent on its own (§7), then add it to the thread. Returns the comment and the message text. |
| Command | `interrupt_session` / `stop_session` | `{ sessionId }` | Interrupt the turn / stop the process. |
| Command | `open_terminal` / `continue_in_terminal` | `{ sessionId }` | A fresh `claude` in the worktree / resume this session there (only from rest). |
| Command | `merge_session` / `discard_session` | `{ sessionId }` | §5.7. |
| Event | `session-stream` | `{ sessionId, event }` | Parsed CLI events for the chat: stream deltas, complete messages, `system/init`, and unknown kinds. |
| Event | `session-turn` | `{ sessionId, result, costUsd }` | A turn ended; `costUsd` is that turn's cost. |
| Event | `session-status` | `{ sessionId, status }` | Status changes. |
| Event | `session-mode` | `{ sessionId, mode }` | The CLI reported a new permission mode. |
| Event | `session-problem` | `{ sessionId, message }` | Something failed but the session goes on (e.g. a refused control request). |
| Event | `session-exited` | `{ sessionId, error }` | The process ended; `error` is set if it wasn't asked to stop. |
| Event | `session-info` | `{ sessionId, info }` | The `initialize` handshake response (commands, skills, models), without the account. |
| Command | `list_specs` / `read_spec` | `{ sessionId }` / `{ sessionId, name }` | Spec files (markdown plans) in the worktree's `.claude/specs/`, newest first / one spec's text. Only files directly in that folder can be read. |
| Command | `list_attention` | — | Open attention items across all sessions, most urgent first. |
| Command | `list_settings_files` / `open_settings_file` / `create_local_settings` | `{ sessionId }` / `{ sessionId, kind }` / `{ sessionId }` | The settings files that apply to a session (`user`, `project`, `local`, `mcp`) / open one in the default editor / create `.claude/settings.local.json`, kept out of git. |
| Command | `chat_history_cutoff` / `chat_history` | — / `{ sessionId, upTo }` | The newest saved history row / a session's saved chat events up to it, oldest first. |
| Event | `attention-changed` | `{ sessionId, item }` | Item created or resolved (`resolvedAt` set). |
| Event | `diff-changed` | `{ sessionId }` | Worktree changed; frontend refreshes the diff and re-anchors comments. |

---

## 9. Roadmap

### Phase 0: CLI Spike (de-risk) — done
Verified on Windows against CLI 2.1.322 with a throwaway Node script and sandbox repo. Findings are in §5.2–5.4. Summary:
1. Stream-json in/out works end to end; one long-lived process handles several turns.
2. Approval cards need `--permission-prompt-tool stdio`; allow responses verified.
3. `system/init` arrives only after the first message, but the `initialize` handshake response already lists commands and skills.
4. Plan approval is the `ExitPlanMode` permission request; `set_permission_mode` and `interrupt` control requests both work.
5. `.worktreeinclude` copies only files that are also gitignored.

6. `auto` mode works headless; decisions are reported per tool result (mode vs. classifier).

Re-checked against CLI 2.1.334 while recording fixtures (`scripts/record-cli-fixtures.mjs`, output in `src-tauri/tests/fixtures/cli/`); everything above still holds, and `--permission-prompt-tool` is still missing from `--help`. Also verified there:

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

Proposed as a new phase, slices to be confirmed:
1. Terminal tab: xterm.js plus `portable-pty`, one PTY per session, launched with `--session-id`/`--resume` and a per-launch `--settings` file. First check: Claude's interface renders correctly in xterm.js.
2. Hook receiver (an `http` hook to the app, or a small command): `PermissionRequest`, `Stop` and `Notification` drive attention items, OS notifications and session status; the transcript tail adds interrupts and rejections. Permissions, questions and plans are answered in the terminal.
3. Reviews and thread replies sent into the terminal as described above; replies read from `Stop`.
4. Retire the headless chat panel, approval cards and stream-json session controller once the terminal path covers what they did.

### Phase 1: Foundation
1. Scaffold Tauri 2 + Vue 3 + Tailwind; SQLite store.
2. Repository registration; worktree create/list/remove through the git CLI.
3. `.worktreeinclude` resolution, copy preview, and copy manifest.
4. Basic dashboard listing sessions.

### Phase 2: Sessions & Attention
1. Session controller: long-lived process, message queue, interrupt/stop, crash recovery.
2. Chat tab with streaming text and tool calls.
3. Approval cards and the attention service; dashboard ordering; OS notifications.
4. Plan panel: the spec a planning skill writes to `.claude/specs/`, shown beside the chat (replaces the plan-mode flow).
5. Info tab (live, settings files) — done. Open a terminal; Continue in terminal with the check before every start — paused.
6. Chat history saved by the app and replayed when a chat is reopened.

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
* **Environments (dropped, Dec 2026).** Running repositories inside a long-lived dev container (sessions, git and files all reached through `docker exec`) was considered and dropped: working in the container was too painful in practice. Agents, git and files run on the host. If it comes back, the shape was a small `run(command, args, cwd)` layer that `git`, `worktree`, `specs` and the launcher go through, with repository paths stored as strings in the environment's style.
* **Push gate (idea):** an `ask` permission rule on `git push` would turn each push into an approval card, answered after reviewing the diff. To verify: that `ask` rules still prompt in `auto` mode, and whether a `pre-push` hook is needed to make the gate hard.
* **Syncing `.claude/` changes back:** copies diverge by design. Possibly a "sync back" diff/apply action for changes an agent makes to skills or rules.
* **Comment reply parsing** relies on the agent following the `C<n>:` convention; consider a structured-output turn if it's unreliable.
* **Background agents:** the CLI has `claude agents` / background sessions and a `--worktree` flag. The app manages worktrees itself for control over include copying and future port handling, but this is worth revisiting.
* **Merge strategy** settings (squash, merge commit) per repo.
* **Plan panel layout:** drag to resize, a full-size view, and a better place for the Plan toggle than the chat header.
* **Specs folder setting:** `.claude/specs` is fixed; a per-repo override if another layout is needed.
