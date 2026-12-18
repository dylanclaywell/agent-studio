# DrBacklog

## TODO
- [ ] [#2: Edit the backlog in the app](#task-2)
- [ ] [#3: Approve a change set from the review screen](#task-3)
- [ ] [#5: Fall back when the agent doesn't follow the C<n>: reply convention](#task-5)
- [ ] [#6: Don't count Backspace as unsent input](#task-6)
- [ ] [#7: Keep the outbox across restarts](#task-7)
- [ ] [#8: Capture real StopFailure, PostToolUseFailure and PermissionDenied hook inputs](#task-8)
- [ ] [#9: Light theme for the terminal](#task-9)
- [ ] [#10: Gate git push behind a permission prompt](#task-10)
- [ ] [#11: Revisit the CLI's background agents and --worktree flag](#task-11)
- [ ] [#12: Merge strategy setting per repository](#task-12)
- [ ] [#13: Sync .claude changes from a worktree back to the main checkout](#task-13)
- [ ] [#14: Specs folder setting per repository](#task-14)
- [ ] [#15: Dev-server ports for worktrees](#task-15)
- [ ] [#16: Let the Shell button use PowerShell or cmd](#task-16)
- [ ] [#17: Give agents the user's shell PATH when the app starts from the Start menu](#task-17)
- [ ] [#18: Start with the first message when Claude Code is an npm .cmd install](#task-18)
- [ ] [#19: Run tests and type-checks in CI](#task-19)
- [ ] [#20: Confirm auto-update from 0.3.0](#task-20)
- [ ] [#21: Keep Vitest out of worktrees inside the repository](#task-21)
- [ ] [#24: Don't leave a stuck "Interrupted" error after closing the app](#task-24)
- [ ] [#26: Mark files as reviewed, and show only what changed since](#task-26)
- [ ] [#33: macOS: build on a Mac, and give the app the login shell's PATH](#task-33)
- [ ] [#34: macOS: run commands in the user's shell, stopped as a process group](#task-34)
- [ ] [#35: macOS: Shell button opens Terminal (or a chosen terminal app)](#task-35)
- [ ] [#36: macOS: Cmd keys, Edit menu and copy that names Windows](#task-36)
- [ ] [#37: macOS: list installed fonts with Core Text, with Mac monospace fallbacks](#task-37)
- [ ] [#38: macOS: bundle a .app/.dmg and build it in the release workflow](#task-38)
- [ ] [#39: Change a session's permission mode from the app, and keep it on reopen](#task-39)
- [ ] [#41: Edit a repository's default permission mode](#task-41)
- [ ] [#42: Make separate reviews easy to tell apart](#task-42)
- [ ] [#47: Let agents run the repository's run configurations through the app](#task-47)
- [ ] [#49: Let a server started with pnpm finish shutting down when its run command is stopped](#task-49)
- [ ] [#50: Let the agent annotate its changes for review through MCP tools](#task-50)
- [ ] [#53: Merge a session's branch into main from the app](#task-53)
- [ ] [#54: Have the agent fetch reviews through an MCP tool instead of pasting them](#task-54)
- [ ] [#55: Spike: a read-only forked session for quick review questions](#task-55)
- [ ] [#56: Quick-ask assistant panel on the review screen](#task-56)
- [ ] [#57: Ask threads on diff lines, with Turn into comment](#task-57)
- [ ] [#58: Unread replies: attention item when a turn ends without changes](#task-58)
- [ ] [#60: Theme customizer](#task-60)

## DONE
- [x] [#1: Let the project manager start feature sessions](#task-1)
- [x] [#4: Resize the plan panel and give it a full-size view](#task-4)
- [x] [#22: Run a repository's dev commands from a session](#task-22)
- [x] [#23: Ship a generic, editable planning flow to feature sessions as an app plugin](#task-23)
- [x] [#27: Run dev commands inside the app, with stop and restart](#task-27)
- [x] [#28: Open a file from the review screen in VS Code](#task-28)
- [x] [#29: Conversation view of a session's reviews and comment threads](#task-29)
- [x] [#25: Don't close a dialog when a text selection drag ends outside it](#task-25)
- [x] [#30: Don't hold reviews for input that was erased with Backspace](#task-30)
- [x] [#31: Resume the conversation the terminal was last in, not the one the session started with](#task-31)
- [x] [#32: Show slice progress from the session's spec on its dashboard card](#task-32)
- [x] [#40: Open the matching view when a desktop notification is clicked](#task-40)
- [x] [#43: Take review replies through an MCP tool instead of parsing them from text](#task-43)
- [x] [#44: Remember each repository's open screen when switching between repositories](#task-44)
- [x] [#45: Named run configurations, with a split Run button to choose one](#task-45)
- [x] [#46: Keep header buttons from colliding when the window is narrow](#task-46)
- [x] [#48: Stop a run command promptly when its shell asks "Terminate batch job (Y/N)?"](#task-48)
- [x] [#51: Theming pass: a modern, rounded look](#task-51)
- [x] [#52: Make the review screen fast](#task-52)
- [x] [#59: Keep a review thread's scroll position when its comments are redrawn](#task-59)

## CLOSED

---

## Task Details

<a id="task-1"></a>
### #1: Let the project manager start feature sessions
* **Status:** DONE
* **Created:** 2026-12-09
* **Epic:** #1
* **Description:** Roadmap item 6 of the Backlog phase. Design as built, agreed on 2026-12-15; it replaces the shape first proposed here (a `curl` endpoint, a form that opens by itself, an attention item and an outcome message through the outbox).
- The PM stages a session and never starts one. It calls `stage_session`, an MCP tool the app serves from its local hook server (`mcp.rs`), to the project manager only. More tools can be added to the same list.
- The PM gives a title, a branch name, an optional task number and optional notes. The app checks the branch as creating a session would, and builds the first message: `/agent-studio:plan #N` (or the title without a task), then the notes.
- A staged session (`staged.rs`, table `staged_sessions`) has no worktree or agent. Several can wait at once and they survive a restart. Staging the same task again updates its entry, and so does the same branch when neither has a task; a branch staged for other work is refused.
- It shows as a card above the repository's sessions. Clicking it opens the New feature form filled in, with no Haiku draft. Creating the session or Dismiss removes it; closing the form or a failed create keeps it. Start feature in the Backlog view still drafts with Haiku.
- It puts a dot by its repository (the least urgent kind), counts in "waiting on you" and the window title, and notifies once, when new, if the window is in the background.
- The PM isn't told the outcome: the tool's result ends the exchange.
- Claude Code's permission prompt for the tool stays: the app doesn't answer permissions for the user.
* **Resolution:** Shipped as staged sessions: the project manager calls the app's `stage_session` MCP tool, and the user creates the session from a card on the dashboard. Checked with Claude Code 2.1.347. A running project manager needs a restart to get the tool.

<a id="task-2"></a>
### #2: Edit the backlog in the app
* **Status:** TODO
* **Created:** 2026-12-09
* **Epic:** #1
* **Description:** Roadmap item 3 of the Backlog phase, now a nice-to-have: drbacklog has its own editor and the project manager can edit the backlog directly.
Add a task; edit title and description; move between To do, Done and Closed; set priority and epic. Through drbacklog's tools (`add_task`, `update_task`, `move_task`, `set_task_priority`, `set_task_epic`). Edits change the main checkout's file and stay uncommitted.

<a id="task-3"></a>
### #3: Approve a change set from the review screen
* **Status:** TODO
* **Created:** 2026-12-09
* **Epic:** #2
* **Description:** An **Approve** action with an optional general comment, like approving a GitHub PR. Today a review can only be submitted with line comments.
Decided:
- Approving tells the agent: a message through the outbox says the change set was approved and carries the comment; the agent decides what's next (commit and so on).
- After submitting, the app switches to the session's terminal.
- Not tied to merge or teardown for now.
Open: whether approving resolves the session's Ready for review item (probably yes).

<a id="task-4"></a>
### #4: Resize the plan panel and give it a full-size view
* **Status:** DONE
* **Created:** 2026-12-09
* **Epic:** #2
* **Description:** From design doc §10: drag to resize the Plan panel beside the terminal, and a full-size view for long plans.

<a id="task-5"></a>
### #5: Fall back when the agent doesn't follow the C<n>: reply convention
* **Status:** TODO
* **Created:** 2026-12-09
* **Epic:** #2
* **Description:** From design doc §10: comment replies rely on the agent answering each comment as `C<n>:`. If that proves unreliable, consider a structured-output turn to collect the replies.

<a id="task-6"></a>
### #6: Don't count Backspace as unsent input
* **Status:** TODO
* **Created:** 2026-12-09
* **Epic:** #3
* **Description:** From design doc §10 (terminal-path gaps): the outbox only types when the user's input is clean, but Backspace still marks it as having unsent text, so a queued review waits until Enter or Ctrl+C. Track the input well enough that deleting what was typed makes it clean again.

<a id="task-7"></a>
### #7: Keep the outbox across restarts
* **Status:** TODO
* **Created:** 2026-12-09
* **Epic:** #3
* **Description:** From design doc §10: the outbox is in memory only, so a review or note waiting to be typed is lost when the app restarts. Store it in SQLite and resume sending on start.

<a id="task-8"></a>
### #8: Capture real StopFailure, PostToolUseFailure and PermissionDenied hook inputs
* **Status:** TODO
* **Created:** 2026-12-09
* **Epic:** #3
* **Description:** From design doc §10: these hooks' input shapes come from the docs, not from captured output. Capture each from the installed CLI, add them to `src-tauri/tests/fixtures/hooks/`, and check the parsing against them.

<a id="task-9"></a>
### #9: Light theme for the terminal
* **Status:** TODO
* **Created:** 2026-12-09
* **Epic:** #3
* **Description:** From design doc §10: the terminal is always dark, while the rest of the app follows the system's light or dark setting.

<a id="task-10"></a>
### #10: Gate git push behind a permission prompt
* **Status:** TODO
* **Created:** 2026-12-09
* **Epic:** #3
* **Description:** Idea from design doc §10: an `ask` permission rule on `git push` would turn each push into a permission prompt (and an attention item), answered after reviewing the diff.
To verify first: that `ask` rules still prompt in `auto` mode, and whether a `pre-push` hook is needed to make the gate hard.

<a id="task-11"></a>
### #11: Revisit the CLI's background agents and --worktree flag
* **Status:** TODO
* **Created:** 2026-12-09
* **Epic:** #3
* **Description:** From design doc §10: the CLI has `claude agents`, background sessions and a `--worktree` flag. The app manages worktrees itself for control over `.worktreeinclude` copying and future port handling. Check whether any of it would now simplify the app. Research only.

<a id="task-12"></a>
### #12: Merge strategy setting per repository
* **Status:** TODO
* **Created:** 2026-12-09
* **Epic:** #4
* **Description:** From design doc §10: choose squash or a merge commit per repository when merging a session. Depends on #53 (the Merge action itself).

<a id="task-13"></a>
### #13: Sync .claude changes from a worktree back to the main checkout
* **Status:** TODO
* **Created:** 2026-12-09
* **Epic:** #4
* **Description:** From design doc §10: `.worktreeinclude` files are copied, so copies diverge by design. When an agent changes skills or rules in its worktree, offer a diff and an apply action to bring them back.

<a id="task-14"></a>
### #14: Specs folder setting per repository
* **Status:** TODO
* **Created:** 2026-12-09
* **Epic:** #4
* **Description:** From design doc §10: the specs folder is fixed at `.claude/specs`; allow a per-repository override if another layout is needed.

<a id="task-15"></a>
### #15: Dev-server ports for worktrees
* **Status:** TODO
* **Created:** 2026-12-09
* **Epic:** #4
* **Description:** Deferred (design doc §10): depends heavily on the project (env var, framework config, Docker Compose). `assignedPort` is reserved in the model. Options: per-repo port strategies, or one active-worktree switch that points a single dev server at the chosen worktree.

<a id="task-16"></a>
### #16: Let the Shell button use PowerShell or cmd
* **Status:** TODO
* **Created:** 2026-12-09
* **Epic:** #5
* **Description:** The Shell button always runs Windows Terminal (`wt -d <worktree>`). Teammates mostly use PowerShell or cmd outside Windows Terminal. Add a fallback when `wt` is missing (PowerShell in a new console in the worktree), or a setting: Windows Terminal, PowerShell or cmd. Raise before any team demo.

<a id="task-17"></a>
### #17: Give agents the user's shell PATH when the app starts from the Start menu
* **Status:** TODO
* **Created:** 2026-12-09
* **Epic:** #5
* **Description:** An app started from the Start menu gets PATH from Explorer, so a per-shell Node (fnm, nvm and the like) is missing and hooks that run `node` fail in the installed app. Found on 2026-12-09 and fixed on the author's machine by installing Node normally.
For other users: read the login shell's environment at startup (as VS Code does) and give the agents' terminals, drbacklog and the draft that PATH.

<a id="task-18"></a>
### #18: Start with the first message when Claude Code is an npm .cmd install
* **Status:** TODO
* **Created:** 2026-12-09
* **Epic:** #5
* **Description:** The intake form's first message goes on the CLI's command line, which `cmd` can't carry, so with an npm `.cmd` install the session starts without it (the user pastes it from the Info panel) and the draft falls back to the template. Find a way through, for example sending it through the outbox on the first idle prompt, labelled as the user's.

<a id="task-19"></a>
### #19: Run tests and type-checks in CI
* **Status:** TODO
* **Created:** 2026-12-09
* **Epic:** #6
* **Description:** A workflow on pushes and pull requests, on Windows: `cargo test`, `pnpm build` (vue-tsc and Vite) and `pnpm vitest run`. Catches problems before a release PR is merged.

<a id="task-20"></a>
### #20: Confirm auto-update from 0.3.0
* **Status:** TODO
* **Created:** 2026-12-09
* **Epic:** #6
* **Description:** The first real test of the updater: after the release after 0.3.0 is built, the installed 0.3.0 should show the update card at startup, and installing should restart into the new version.
0.2.1 can't update itself (tried 2026-12-09): it kept the plugin's `Update` in a deep Vue `ref`, and calling `downloadAndInstall` through the proxy fails on the class's private `#rid` field. Fixed in `3b3ebe2` (`shallowReactive`), which 0.3.0 includes. Install 0.3.0 by hand from its GitHub release first.

<a id="task-21"></a>
### #21: Keep Vitest out of worktrees inside the repository
* **Status:** TODO
* **Created:** 2026-12-09
* **Epic:** #6
* **Description:** Claude Code sessions can create worktrees under `.claude/worktrees/`, and `pnpm vitest run` then runs their copies of the tests too (seen 2026-12-09: 92 tests instead of 46). Exclude `.claude/**` in the Vitest config.

<a id="task-22"></a>
### #22: Run a repository's dev commands from a session
* **Status:** DONE
* **Created:** 2026-12-09
* **Epic:** #4
* **Description:** Each repository gets a short list of named run commands, each with a working folder relative to the worktree root (for example `API`: `dotnet watch run` in `src/Server`; `Client`: `pnpm dev` in `src/Client`). A **Run** button on a session and on the main checkout starts them all in that worktree, so the user doesn't have to open a terminal for each one or remember the commands.
Decided:
- v1 opens Windows Terminal with one tab per command (`wt -d <dir> <cmd> ; new-tab -d <dir2> <cmd2>`), next to the Shell button. No process management in the app.
- Commands are stored in the app's database, not in the repository.
- Ports are out of scope (#15, not planned soon): run one worktree's servers at a time, as the user already does while reviewing.
Known gaps:
- On Windows a running server locks files in `bin/` and `obj/`, so teardown fails while it runs. v1 shows a clear error ("close the run terminals first"); the app can't see processes it started through `wt`.
- Depends on `wt`, like the Shell button: whatever fallback #16 picks applies here too.
Built (2026-12-09): each tab runs its command in PowerShell (`-NoExit -EncodedCommand`, so `wt` never sees its `;` or quotes); the commands are edited from the repository's page (Run commands, with a folder picker), and Run is on each session; a missing `wt` gives the Shell button's error until #16.
Later, if needed: suggest commands from `package.json` scripts, `launchSettings.json` or `.vscode/tasks.json`; run tabs inside the app with stop and restart, stopped automatically before teardown (now #27).

<a id="task-23"></a>
### #23: Ship a generic, editable planning flow to feature sessions as an app plugin
* **Status:** DONE
* **Created:** 2026-12-09
* **Epic:** #3
* **Description:** The Plan panel shows specs from `.claude/specs/`, but nothing the app sends tells the agent to write one: a feature session's appended system prompt is only the review protocol (`reviews::SYSTEM_PROMPT`) plus the scratchpad sentence, and the scratchpad sentence ("working notes") may even pull plans away from the panel. Only repositories whose own CLAUDE.md or commands say so (ResearchFunding's `/start-task`) produce a plan the panel can show.
Ship an opinionated but generic planning flow, a generalization of ResearchFunding's `.claude/commands` (`start-task`, `build-chunk`, `review-chunk`, `ship-chunk`), as skills in a plugin the app owns, and let the user edit it.
Decided (2026-12-11):
- **Delivery: a plugin passed with `--plugin-dir`, not the system prompt and not files in the worktree.** The app keeps the plugin in its app data folder (e.g. `%APPDATA%\com.agentstudio.desktop\plugin\`) and passes `--plugin-dir <path>` on every feature-session launch. Skills cost only their name and description in context until invoked, which keeps the always-on prompt short. Copying into worktrees was rejected: untracked files would show in the review diff and could be committed, clash with a repo's own `.claude/commands`, and go stale after an edit.
- **The system prompt gets one or two sentences only**, short and fixed, so it stays inline (`--append-system-prompt`); the earlier idea of `--append-system-prompt-file` is no longer needed for this. Firmer wording (decided 2026-12-14, after the interactive check skipped the skill for a "small" change), roughly: "Plans go in `.claude/specs/<task#>-<slug>.md`. Before changing code for a feature or task, run the `agent-studio:plan` skill first, even for a small change. Skip it only if the user says so or this repository defines its own planning flow." The pre-filled first message (below) is the main path; the sentence covers work that starts mid-conversation.
- **Four skills:** `plan`, `build-slice`, `review-slice`, `ship-slice`. `complete-feature` is dropped: the app's Merge action (§5.7) does that, and drift sweeps stay repository-specific.
  - `plan`: gather context, write the spec, present it, and wait for approval. Spec shape: Objective, Out of scope, Acceptance criteria, Design decisions to confirm, Slices as `### [ ] Slice N — title` each with its own Verify steps, Risks.
  - `build-slice`: implement the first unchecked slice, run the repository's gate (commands come from its CLAUDE.md, never assumed), fix failures a bounded number of times, run `review-slice`, then hand off.
  - `review-slice`: **kept** (it catches real issues): read-only review of the uncommitted diff against the spec's current slice (scope creep, half-finished later slices) and the repository's CLAUDE.md, read rather than recalled; findings as Critical / Warning / Passed with `file:line — problem — fix`; ask before folding fixes in.
  - Handoff format (from `build-chunk`): one opening line; anything recorded (backlog items, spec changes); the gate as actual numbers; files "in order of interest", one sentence each, pointing the user to Agent Studio's review screen; manual check steps, or a plain statement that the slice has no user-visible behavior.
  - `ship-slice`: whole-changeset `git status`/`git diff`, a Conventional Commit message drafted, commit only after explicit approval, mark the slice `[x]`, stop before the next slice. Never push.
- **Spec files are named per feature** (`<task#>-<slug>.md`), not a single `current-feature.md` slot: a worktree holds one feature, and the Plan panel already shows the newest.
- **The repository's own flow wins.** Where its CLAUDE.md or commands define planning (ResearchFunding), follow those; both sets are available. So no per-repository override is needed for this (#14 stays separate).
- **Editing:** Settings has a "Planning skills" entry that opens the plugin's skill files (in-app editor or the user's editor) with "Reset to default", which restores the copies shipped with the app. Edits live in app data, never in a repository, and apply to every repository. An edit reaches an open session only after `/reload-plugins` there (or a relaunch), so the editor says so.
- **New-session dialog** pre-fills the first message with `/agent-studio:plan` (plus the task number when started from a backlog item), matching §5.1's "the initial prompt is typically a planning skill invocation". This is the main way `plan` gets called: the model can't be relied on to call it by itself.
- Not for the project manager session: it plans in the backlog, not in specs.
- **An app update keeps the user's edits** (decided 2026-12-11, after the spike). On install the app records a hash of each default file it writes, in a manifest in app data. When a new app version ships different defaults, a file that still matches its recorded hash is replaced (and its hash updated); an edited file is left alone, and Settings shows "a newer default is available" for it, with a diff and Reset to default. A file the user deleted stays deleted until Reset.
- **The scratchpad sentence says plans don't go there**: it gets a clause pointing plans to `.claude/specs/` instead (`scratchpad.rs`).
Slices:
1. **Verify the CLI first.** Done: findings in the design doc ("Planning plugin spike", CLI 2.1.346). Confirmed: layout, `agent-studio:<skill>` naming, `--plugin-dir` through a `.cmd` shim, explicit invocation interactively; an edited skill applies in an open session only after `/reload-plugins`. The model called `plan` by itself in headless runs but skipped it interactively for a "small" change, hence the firmer sentence and the pre-fill as the main path. Shim launches don't get `--append-system-prompt` today (`launch::interactive_command`), so slice 2 must cover that.
2. Ship the default plugin with the app, install it into app data on first run (and update untouched files on app updates, per the hash manifest above), pass `--plugin-dir` on feature-session launches, and add the firmer specs sentence to the system prompt (including for shim launches) and the plans clause to the scratchpad sentence. Recheck interactively that the sentence gets `plan` called for a small change.
3. Settings editor with Reset to default, the "newer default available" diff, and the `/reload-plugins` note.
4. New-session dialog pre-fill.
* **Resolution:** Shipped as an app-owned plugin (agent-studio: plan, build-slice, review-slice, ship-slice) installed into app data with a hash manifest that keeps user edits across updates, loaded into feature sessions with --plugin-dir, a firmer system-prompt sentence (passed as a file so shim installs get it too), Settings → Planning skills (edit, compare, reset), and new sessions pre-filled with /agent-studio:plan.

<a id="task-24"></a>
### #24: Don't leave a stuck "Interrupted" error after closing the app
* **Status:** TODO
* **Created:** 2026-12-09
* **Epic:** #3
* **Description:** Found 2026-12-09. Closing the app ends the agents (`RunEvent::Exit` → `close_all`) but doesn't record their state, so sessions still marked PLANNING, RUNNING or AWAITING_USER become ERROR at the next start with "Interrupted when the app closed. Start the agent to resume." (`attention::recover`). That item only resolves when a new turn starts: reopening the terminal doesn't clear it, and error items have no dismiss action. Closing the app for the day is the common case, so this shows up daily.
Decided:
- A session that was only waiting on the user when the app closed (at a prompt, or on a permission, question or plan approval) isn't an error: closing the app interrupted no work. Only a turn that was actually running gets the "Interrupted" item.
- Reopening the session's terminal resolves its "Interrupted" item: that's what the item asks for.
- Error items get a **Dismiss** action.
To verify first: which status the flagged sessions had. At a plain prompt a session should already be IDLE or NEEDS_REVIEW, which `recover` leaves alone, so either they were AWAITING_USER (a pending permission, question or plan approval) or a turn's end wasn't recorded.
Open: a session that was waiting on a permission, question or plan approval loses that request when its process ends (`recover` resolves those items). Nothing should block silently, so it may need a softer, non-error item saying what it was waiting on, rather than none.

<a id="task-26"></a>
### #26: Mark files as reviewed, and show only what changed since
* **Status:** TODO
* **Created:** 2026-12-09
* **Epic:** #2
* **Description:** A per-file **Reviewed** checkbox in the review screen's file list, like GitHub's "Viewed". Between review rounds, the user can then look at only what they haven't reviewed yet instead of re-reading the whole change set.
Proposed:
- A checked file records the content it was reviewed at (its blob hash in the worktree). It stays checked while the file is unchanged and unchecks itself when the agent changes it again, as GitHub does.
- A new option in the range dropdown (`ReviewView.vue`), beside All changes and Uncommitted changes: **Not yet reviewed**, the change set narrowed to files that aren't checked. The existing ranges show every file, with its checkbox state.
- Reviewed state lives in the app's SQLite per session, never in the repository.
Open:
- Whether "Not yet reviewed" shows a changed file's full diff against the base, or only the change since the reviewed version (the reviewed blob against now). The second is closer to "what's new since my last review" but needs comments anchored on a side that isn't a commit (§5.5).
- Whether submitting a review, or approving (#3), marks every file it covered as reviewed.
- Whether the view opens on "Not yet reviewed" by default once any file is checked, instead of on the uncommitted changes.

<a id="task-27"></a>
### #27: Run dev commands inside the app, with stop and restart
* **Status:** DONE
* **Created:** 2026-12-10
* **Epic:** #4
* **Description:** Follow-up to #22. Run commands open in Windows Terminal through `wt`, so the app never gets their processes: it can't stop them, can't tell when one exits, and teardown fails while a server holds `bin/` and `obj/` locks ("close the run terminals first"). Run them inside the app instead, the way the agent's terminal already runs (`terminal.rs`: `portable-pty`, a `ChildKiller`, xterm), so the app owns every process it starts.
Decided:
- Each command runs under a pseudo-terminal owned by the backend, in a Windows Job Object with kill-on-close (`windows` crate, `Win32_System_JobObjects`). Every child the command starts (`dotnet watch` → `dotnet` → the app; `pnpm` → node → Vite) joins the job, so stopping closes the whole tree, and an app crash or quit takes the servers with it.
- Output is shown in a separate panel, like VS Code's terminal panel: one tab per run command for the session, each with its status (running, exited with code) and Stop / Restart.
- Stop sends Ctrl+C through the pseudo-terminal first, so `dotnet watch` and Vite shut down cleanly, and closes the job if anything is still alive after a few seconds.
- Teardown stops the session's run commands first; app quit stops all of them. #22's "close the run terminals first" error goes away.
- Replaces the `wt` path for Run (and its dependency on #16); the Shell button stays on `wt`.
- The panel shows only the selected session's commands, like its terminal.
- A run command that exits on its own (crash, build error) shows its status in the panel; it creates no attention item.
- Run starts every command at once, as today; each tab has its own Stop and Restart, and Restart also starts a stopped one.
- Keep the job code in a small helper of its own. Claude sessions today end by closing their pseudo-terminal (§5.3), which a process that detached from it or ignores the close signal survives; if leftover agent processes ever show up, putting each session in a job too is the fix. Not part of this task.
To verify first: `portable-pty` (0.9.0) hardcodes its creation flags, so a process can only be put into the job just after it starts, and a child it started before that would escape. PowerShell takes far longer than that to start its first child, but check it with `dotnet watch run`: after Stop, no `dotnet` process from the worktree is left and teardown succeeds. If it ever fails, the race-free ways are to start the process suspended (`CREATE_SUSPENDED`, assign, `ResumeThread`) or to create it inside the job (`PROC_THREAD_ATTRIBUTE_JOB_LIST`, beside the pseudo-console attribute). `portable-pty` exposes neither, so that means a spawn of our own for run commands; `conpty-oxide` (young, 0.1.x in 2026) does the second and is the reference to start from. Not worth switching the Claude sessions' terminal crate for.
Verified (2026-12-10, .NET SDK 10.0.403): all five processes of `dotnet watch run` (PowerShell, `dotnet watch`, its DLL, `dotnet run`, the app) joined the job, none were left after Stop, and teardown succeeded, both with Ctrl+C first and with the job closed outright. Kept as an ignored test in `job.rs`. Found along the way: whether a process ignores Ctrl+C is inherited, through the pseudo-terminal too, so an app started from a parent that ignores it (Git Bash) started commands Stop's Ctrl+C couldn't stop; the app now clears that flag on itself at startup.

<a id="task-28"></a>
### #28: Open a file from the review screen in VS Code
* **Status:** DONE
* **Created:** 2026-12-10
* **Epic:** #2
* **Description:** An **Open in VS Code** action on the review screen for the selected file, so the user can read it with full editor context (go to definition, the rest of the file, search) or fix something small by hand rather than writing a comment.
Proposed:
- Opens the worktree's copy of the file (the diff's right side) in the session's worktree window, at the line the cursor or selection is on in the diff: `code <worktree> --goto <file>:<line>`, which reuses that folder's window if it's already open. A file deleted in the change set has nothing to open, so the action is disabled for it.
- Shown in the file's header in the diff, and on each file in the file list (context menu or icon).
- Spawn `code` through the same executable resolution as `claude` (on Windows it's `code.cmd` in VS Code's `bin` folder, on PATH). If it can't be found, show an error naming it rather than failing silently.
To verify first: `code --goto` with a folder argument against the installed CLI (1.150.0): that it opens the file in the worktree's window rather than the most recent one, and what it does when that folder isn't open yet.
Notes:
- In a committed range (All changes), the worktree file can differ from the diff's right side if there are uncommitted changes on top, so the line can be off. Acceptable; no attempt to map it.
- Edits the user makes in VS Code show up in the change set as uncommitted changes, and the agent can overwrite them. Nothing to guard against in v1; say it in the tooltip if it bites.
Open:
- Whether a `vscode://file/<path>:<line>` URL through the opener plugin is enough instead of spawning `code`: no executable to resolve, but it opens in the last active window, not the worktree's.
- Whether other editors (Cursor, Rider) are worth a setting later. VS Code only for now.
* **Resolution:** Open in VS Code in the diff's file header (at the cursor's line; an original-side line is mapped across the diff) and as a hover icon on each file in the list; off for deleted files. Runs `code <worktree> --goto <file>[:<line>]`, verified on VS Code 1.150.0 to reuse the worktree's window and to open a new one when the folder isn't open, so the vscode:// route wasn't needed. Also added a VS Code item to the terminal view's Open menu, which opens the session's folder.

<a id="task-29"></a>
### #29: Conversation view of a session's reviews and comment threads
* **Status:** DONE
* **Created:** 2026-12-10
* **Epic:** #2
* **Description:** A **Files | Conversation** toggle on the review screen, like GitHub's Conversation tab: every review and comment thread of the session in one place, readable as a conversation and answerable from there.
Why: comment threads only show on their lines in the diff. An outdated comment that was already sent is a one-line row under the file list (`ReviewView.vue`, "Outdated comments") with its last reply in a tooltip and only a Resolve action: the user can't read its thread or reply in it, and once resolved it can't be found again. The backend already allows it: `reply_to_comment` takes outdated comments, and the message tells the agent the code has since changed (`reviews.rs`).
Decided:
- Time order, grouped by review: each submitted review or approval is an entry with its time, its kind (review or approval) and its summary or approval comment, followed by the threads of the comments it carried. Drafts not yet sent come last, under their own heading.
- Each thread shows its file and lines, the code snippet it was written on, its status and every message. Reply and Resolve work on every thread, outdated ones included; a placed comment also gets **Show in diff**, which switches to Files at its line.
- Resolved threads are collapsed, behind an Open / All filter, and can be reopened.
- Threads whose turn ended without answering them (flagged, pointing the user to the terminal) are badged and counted at the top, so they aren't missed.
- Reuse the thread card `DiffView` renders; no second copy of it.
- An approval needs recording: `reviews` has no column saying a row was an approval (`submit_review` writes approvals and reviews alike). Add one in a migration; rows from before it show as reviews.
Notes:
- The agent's answer to a review summary or approval isn't captured (only its replies to comments are), so those entries show what the user sent, not a reply. The terminal has the rest.
- Reopening a resolved thread needs a status for it to go back to: `addressed` if the agent has replied, else `submitted`.
- The Outdated comments list under the file list goes (decided 2026-12-10). It's also where outdated drafts are edited or deleted, so it's removed together with the Conversation view's drafts section, which takes that over.

<a id="task-25"></a>
### #25: Don't close a dialog when a text selection drag ends outside it
* **Status:** DONE
* **Created:** 2026-12-09
* **Description:** Found 2026-12-09. Selecting text in a dialog while reading and letting go outside it closes the dialog. All three dialogs (New feature, Remove session, Settings) use `ModalShell.vue`, which closes on `@click.self` on the backdrop. When the press is inside the dialog and the release is on the backdrop, the browser fires the click on their common ancestor, the backdrop, so `.self` matches.
Fix: close only when the press also started on the backdrop (record the `mousedown` target and check it in the click handler). Esc still closes. Add a Vitest test for both cases: a drag from inside to outside keeps the dialog open, and a click on the backdrop closes it.
Proposed, beyond the drag fix: a backdrop click closes a dialog only while it holds no work. The New feature form counts as holding work once anything is typed or Claude has drafted the branch name and first message (a draft costs tokens to redo); then only Esc and Cancel close it. Remove session and Settings keep closing on a backdrop click. The backdrop click isn't what makes a dialog accessible: Esc and a visible Cancel or Close button are, and those stay.
Alternative: keep the New feature form's contents per task when it closes, and restore them when it reopens, so closing never loses a draft.

<a id="task-30"></a>
### #30: Don't hold reviews for input that was erased with Backspace
* **Status:** DONE
* **Created:** 2026-12-11
* **Epic:** #3
* **Description:** The outbox keeps a single `dirty` flag for the terminal's input box (`src-tauri/src/outbox.rs`, `classify`). Any keystroke that isn't Enter, Ctrl+C or an escape sequence sets it, Backspace (`\x7f`) included. So typing a character and erasing it, or pressing Backspace in an empty box, holds a review as "typing" until Enter or Ctrl+C. Ctrl+C is a trap here: a second one on an empty prompt exits Claude Code. Listed under "Terminal-path gaps" in draft-design.md.
Slice 1, count characters: replace the flag with a character count plus an "unknown" state. Printable characters add their character count (not bytes). Backspace subtracts one, floored at 0. The box counts as clean when the count is 0. Anything the count can't follow sets "unknown", which acts like today's dirty flag until Enter or Ctrl+C: a bracketed paste, Up/Down history, Tab completion, cursor moves (Left/Right/Home/End, Ctrl+A/E) and word or line deletes (Ctrl+W, Ctrl+U, Alt+Backspace). Cursor moves must give "unknown", because Backspace at the start of a line deletes nothing and the count would go too low, which risks pasting onto the user's text. Tests: typing then erasing is clean; Backspace on an empty box is clean; a cursor move followed by Backspace still holds.
Slice 2, "Send anyway": on a review held as "typing", the outbox panel offers a button (wording in `src/outbox.ts`) that clears the state and sends. This covers the cases slice 1 gives up on. The user triggers it on purpose, so the app isn't acting as the user. Then update the Terminal-path gaps line in the design doc.
Rejected: reading the rendered terminal screen to see whether the prompt row is empty. It ties the app to how Claude Code draws its screen.

<a id="task-31"></a>
### #31: Resume the conversation the terminal was last in, not the one the session started with
* **Status:** DONE
* **Created:** 2026-12-11
* **Epic:** #3
* **Description:** The app picks a session's `claude_session_id` once, at creation (`store.rs`), and every launch runs `--resume <that id>` (`commands.rs`, `resume:`). Inside the terminal, `/clear` and `/resume` switch Claude Code to a different conversation with a new session ID. Hooks carry that new `session_id`, but the app routes hooks by its own session ID in the URL and ignores it. The transcript path does follow, since it's re-read from each hook. So after a `/clear`, stopping and restarting the session brings back the conversation it started with, possibly days old. This is most noticeable on the PM session, which is long-lived and cleared often, but it affects feature sessions too.
Fix: when a hook's `session_id` differs from the stored `claude_session_id`, update the stored ID (and set `conversation_started`), so the next launch resumes the conversation the terminal was last in.
- Verify first against the installed CLI, and capture fixtures: what `/clear` and an in-terminal `/resume` send (the `SessionStart` `source` value, and whether `session_id` and `transcript_path` change immediately). The existing fixtures only have `startup` and `resume`.
- Don't take over another session's conversation. If the new ID belongs to another app session, `/resume` was used to open that session's conversation, and adopting it would put two writers on one conversation. `claude_session_id` is UNIQUE, so the update would fail anyway. Keep the stored ID and create an attention item; don't fail silently.
- Outbox and in-flight messages are keyed by the app's session ID; add a test that they survive the switch.
Rejected: always starting the PM agent in a fresh conversation. That would lose the PM agent's context on every app restart or crash, not only by choice. A "New conversation" button on the PM session could come later as a separate task.
* **Resolution:** The app follows /clear and /resume: it reads the new transcript and saves the new conversation ID, so the next launch resumes the conversation the terminal was last in. A /resume into another session's conversation keeps the session's own ID, opens a FOREIGN_CONVERSATION item, drops the terminal's input, holds its outbox, and covers the terminal with a panel whose only action is "Restart this session". Hook capture in tests/fixtures/hooks/clear-and-resume.jsonl.

<a id="task-32"></a>
### #32: Show slice progress from the session's spec on its dashboard card
* **Status:** DONE
* **Created:** 2026-12-11
* **Epic:** #3
* **Description:** Each session's dashboard card shows a progress line read from its spec, e.g. "Slice 3 of 5 · Lexical search on the same filter", so the user sees how far each agent has got without opening its Plan panel.
- Source: the newest spec in the worktree's `.claude/specs/`, the same file the Plan panel shows (`specs::list_specs`).
- Parsing: each `### [ ] Slice …` / `### [x] Slice …` heading is one slice; checked ones are done, the first unchecked one is current, and its title is shown. Headings without a checkbox (ResearchFunding's "Slice 4 background") don't count. Parse defensively: no spec, no checkbox headings or anything unexpected means no progress line, never an error.
- Refresh when the session's status changes, the trigger the Plan panel already reloads on; no file watcher.
- Shape: a Rust parser with unit tests against sample specs (including ResearchFunding's #356 layout), a progress field on the session summary, one line on the card.
- Not for the project manager session.
Builds on #23, which makes this spec format the default everywhere. It works without #23 for repositories that already write `### [x] Slice` headings (ResearchFunding).
* **Resolution:** Each feature session's dashboard card reads the newest spec (by modification time, as the Plan panel does) and shows "Slice N of M · Title", or "All M slices done", with a bar filled by the share of slices checked: grey while in progress, green when done, never the accent color. Only `### [ ] Slice` / `### [x] Slice` headings count; checkbox list items don't, which #23's skill wording covers. It reloads on status changes; the project manager gets none.

<a id="task-33"></a>
### #33: macOS: build on a Mac, and give the app the login shell's PATH
* **Status:** TODO
* **Created:** 2026-12-14
* **Epic:** #7
* **Description:** First macOS slice. Get `pnpm tauri dev` and `cargo test` working on the user's Mac. Fix whatever doesn't compile under `#[cfg(not(windows))]`, and skip or port the Windows-only tests.
Main fix: a Mac app opened from Finder or the Dock gets PATH=/usr/bin:/bin:/usr/sbin:/sbin, not the user's shell PATH. So `find_claude` (launch.rs), `code` (vscode.rs), Homebrew `git` and anything a run command calls can't be found, and the agent's terminal inherits the short PATH. At startup on macOS, run `$SHELL -ilc env` once (with a timeout; if it fails, keep the current PATH) and use its PATH for the app and every process it starts. `pnpm tauri dev` from a terminal hides this, so check it in a built .app opened from Finder.
Also check on the Mac:
- `find_claude` finds ~/.local/bin/claude.
- The app data folder is ~/Library/Application Support/com.agentstudio.desktop (dev subfolder in dev).
- Hooks reach the app, and the dashboard and attention items work.
- Notifications show. They may need a bundled build.
Note what's broken for the later slices rather than fixing it here.

<a id="task-34"></a>
### #34: macOS: run commands in the user's shell, stopped as a process group
* **Status:** TODO
* **Created:** 2026-12-14
* **Epic:** #7
* **Description:** run.rs `shell()` hardcodes `powershell -EncodedCommand`. On macOS (and Unix in general), run the command with `$SHELL -lc` (zsh by default; fall back to /bin/sh), passing the command as one argument. Keep the exit code of the last program. Windows behaviour stays as it is.
Job Objects (job.rs, Windows only) become process groups. The pty child is already a session leader (setsid), so to stop a run: Ctrl+C (`\x03`, which the pty turns into SIGINT), then after GRACE send SIGTERM to the whole group with `killpg`, then SIGKILL after END_TIMEOUT. `allow_ctrl_c` isn't needed outside Windows.
Known gap: macOS has nothing like KILL_ON_JOB_CLOSE. If the app crashes, a run's processes keep running. A normal quit must still end every group. Record the gap in the code comment rather than building a watchdog.
Tests: Unix equivalents of the `#[cfg(windows)]` run tests in run.rs. For example, a command that starts a child (`sh -c 'sleep 60 & wait'`), then check that stopping ends both. Run commands are stored per machine, so commands already written in PowerShell syntax aren't a concern.

<a id="task-35"></a>
### #35: macOS: Shell button opens Terminal (or a chosen terminal app)
* **Status:** TODO
* **Created:** 2026-12-14
* **Epic:** #7
* **Description:** `shell_command` (commands.rs) runs `wt -d <worktree>`, which doesn't exist on macOS. On macOS, open the worktree in Terminal.app with `open -a Terminal <dir>`.
Overlaps #16 (let the Shell button use PowerShell or cmd, for Windows teammates). Consider one "terminal for the Shell button" setting with per-platform choices:
- Windows: Windows Terminal, PowerShell, cmd
- macOS: Terminal, iTerm, Ghostty, as `open -a <App> <dir>`
If both are picked up, do this one with #16 or right after it.
Change the copy that names Windows Terminal: TerminalView.vue's Shell button title, and api.ts's doc comment. RunCommandsDialog.vue's text is covered by the copy task.

<a id="task-36"></a>
### #36: macOS: Cmd keys, Edit menu and copy that names Windows
* **Status:** TODO
* **Created:** 2026-12-14
* **Epic:** #7
* **Description:** Keys:
- On macOS, Cmd+C copies and Cmd+V pastes in the terminals; Ctrl+C always interrupts (it doesn't copy a selection). terminalKeys.ts `isPasteKey` / the copy check and terminals.ts follow the platform. Windows behaviour is unchanged.
- Ctrl+Enter in InlineComposer and SubmitReview already accepts metaKey. Show the labels per platform ("⌘Enter" on macOS) through one small platform helper, used for every shortcut label (InlineComposer.vue, SubmitReview.vue, the "Ctrl+C, then end…" titles in RepoRuns.vue and RunPanel.vue).
- Check that the app has a macOS Edit menu. Without one, Cmd+C/V/X/A do nothing in text inputs in a Tauri webview. Tauri 2 normally adds a default menu on macOS; confirm it's there and not replaced.
Copy that names Windows, made platform-neutral or per platform:
- SettingsDialog.vue: "System follows Windows' light or dark setting"
- SettingsDialog.vue: "Windows doesn't mark … as monospaced"
- RunCommandsDialog.vue: "Run opens Windows Terminal … in PowerShell". This is already out of date, since run commands now run inside the app (#27).
- Doc comments in settings.ts and types.ts
WebKit check: macOS uses WKWebView, not WebView2. Look over clipboard access (navigator.clipboard needs a user gesture), scrollbar styling, and xterm's renderer in the running app.
Tests: Vitest for the platform key checks and labels.

<a id="task-37"></a>
### #37: macOS: list installed fonts with Core Text, with Mac monospace fallbacks
* **Status:** TODO
* **Created:** 2026-12-14
* **Epic:** #7
* **Description:** On non-Windows, fonts.rs `installed()` returns an empty list, so the terminal font picker is empty on macOS. Add a macOS version that lists font families and whether each is monospaced, through Core Text. Look up the current crate first (e.g. `core-text`, or `font-kit` if it covers monospace detection); keep it behind `#[cfg(target_os = "macos")]`.
settings.ts `terminalFontStack` falls back to Consolas. Make the fallback per platform: Menlo / SF Mono on macOS, Consolas on Windows, then `monospace`. Also choose a default terminal font that exists on a Mac.
Tests: a macOS test like the Windows Consolas one, e.g. that Menlo is listed as monospaced. Vitest for the font stack.

<a id="task-38"></a>
### #38: macOS: bundle a .app/.dmg and build it in the release workflow
* **Status:** TODO
* **Created:** 2026-12-14
* **Epic:** #7
* **Description:** So teammates on Macs can install it and get updates.
- tauri.conf.json: add the `app` and `dmg` bundle targets next to `nsis`. Check the macOS bundle settings (icon.icns is already listed; minimum system version).
- release.yml: add a `macos-latest` build job next to the Windows one, aarch64 (Apple Silicon), plus x86_64 or universal if a teammate needs it. The updater's latest.json must gain `darwin-aarch64` entries for the .app.tar.gz; check how the current tauri-action version merges platforms into one latest.json. Look up current action versions first.
Signing (decided 2026-12-14): ad-hoc signing (`signingIdentity: "-"`), with no Apple Developer Program account. The user won't pay $99/yr for it, and can't rely on an employer's account for a personal project. An ad-hoc signed app on Apple Silicon shows "can't be verified" rather than "damaged".
- Write a short install note, in the README or the release notes. Each Mac user approves the app once: System Settings → Privacy & Security → Open Anyway after the first launch is refused (Control-click → Open no longer works on macOS 15+), or `xattr -cr "/Applications/Agent Studio.app"`.
- Verify on the first real update, not assumed: the Tauri updater is expected to install updates without a Gatekeeper prompt, because they don't get the quarantine mark a browser download does.
- Expect possible re-prompts for folder access (e.g. Documents) after each update, since the ad-hoc signature changes with every build. Note it in the install note if it happens.
The user does all releases and owns CI: this task changes the workflow only when the user picks it up and asks. Never publish a build.

<a id="task-39"></a>
### #39: Change a session's permission mode from the app, and keep it on reopen
* **Status:** TODO
* **Created:** 2026-12-15
* **Description:** Asked for 2026-12-15. A session's permission mode can only be chosen in the New Feature dialog. Shift+Tab in the terminal changes it while the agent runs, but reopening the terminal goes back to the original: the launch passes `working_mode` (`commands.rs`, the `LaunchSpec`), not the last reported `current_mode`. The session list also shows `workingMode`, so it doesn't reflect a change.
Decided:
- A mode picker in the session's Info panel saves the mode. It applies the next time the terminal opens, through the `--permission-mode` flag the app already passes.
- A "restart now" option closes the terminal and resumes the same conversation in the new mode, only when no turn is running.
- Reopening a terminal restores the last reported mode.
- The app never switches the mode of a running agent by sending Shift+Tab to the terminal. Hooks don't fire on a mode change and the modes in the cycle vary, so it would be blind, and a wrong guess could give the agent more permission than the user meant.
Proposed, to confirm when planning:
- A last reported mode of `plan` falls back to the working mode on reopen.
- `bypassPermissions` is restored only if it was chosen in the app, not if it was only reported.
- The session list shows the current mode, as the Info panel and terminal view do.
To handle: a mode picked in the app must win over an older reported `current_mode` at the next launch. A Shift+Tab change with no hook event after it is never reported, so it can't be restored. "Restart now" must not lose outbox messages or text the user has typed but not sent.
Tests: which mode a launch uses for each combination of picked and reported mode, including `plan` and `bypassPermissions`.

<a id="task-40"></a>
### #40: Open the matching view when a desktop notification is clicked
* **Status:** DONE
* **Created:** 2026-12-16
* **Description:** Clicking a desktop notification should bring Agent Studio forward and open what the notification is about, instead of leaving the user to find it.
**Where a click goes**
- Permission, question or error: the session's terminal (the user answers there).
- "Changes ready to review": the session's review screen.
- "The agent finished its turn" (no changes): the session's terminal.
- "Session staged": the repository's sessions dashboard, where the staged card is. Don't open the New feature form.
- The session or repository no longer exists: just the dashboard, no error.
**Approach**
- `tauri-plugin-notification` 2.8.1 (already locked) reports desktop clicks through `on_action` (action id `tap`) and returns data attached with the builder's `extra`. Register the handler in setup, before any notification is shown. Check the round trip of `extra` on desktop. No new dependency expected.
- `notify.rs` decides the target as part of `Notice`, so it stays testable without Tauri; `lib.rs` attaches it, and on a click restores and focuses the window and emits an event to the frontend.
- `App.vue` handles the event with the existing `openTerminal` / `openReview`, selecting the repository where needed. Sessions may belong to a repository other than the selected one, and project manager sessions notify too.
- An open dialog or form keeps what the user typed; the view changes behind it.
**Check first:** that a click really brings the window to the front on Windows, including when minimized, rather than only flashing the taskbar icon. Dev builds send notifications under PowerShell's app identity, so the installed app may behave differently; the user does the in-app checks.
**Out of scope:** clicks from the Windows Action Center. The plugin only reports a click while the toast is on screen; more would need the app registered with Windows as a notification activator.
**Tests:** Rust tests for the target of each kind of notice; Vitest for mapping a target to a view, including a missing session and one in another repository.
* **Resolution:** Shipped. A click opens the session's terminal or review, or the repository's dashboard for a staged session. With unsaved review text it only brings the window forward. Clicks from the Action Center aren't reported on Windows.

<a id="task-41"></a>
### #41: Edit a repository's default permission mode
* **Status:** TODO
* **Created:** 2026-12-16
* **Description:** Asked for 2026-12-16. New sessions and the project manager already fall back to the repository's `default_permission_mode`, then to `defaultMode` in the user's Claude settings (`modes::resolve`), but nothing in the app sets that column, so it is always empty.
Decided:
- Repository settings (`RepoSettingsDialog.vue`) gets a permission mode picker with the working modes, plus a "Use my Claude default" option that clears the repository's default.
- The New Feature dialog starts on the repository's default; the user can still pick another mode for that session.
- The project manager shares this default; it has no separate setting for now.
- Existing feature sessions keep their mode. Changing one session's mode is task 39.
To handle: the project manager's session is created once per repository and its mode is stored then (`pm::ensure_on`), so an existing project manager would never pick up a changed default.
Proposed, to confirm when planning:
- The project manager uses the current default the next time its terminal opens; a running one isn't touched.
- If task 39 lets the user pick a mode for the project manager's own session, or restores its last reported mode, settle which wins over the repository default.
Tests: setting and clearing the default, rejecting an unknown mode, a new session using it, and an existing project manager session picking up a change.

<a id="task-42"></a>
### #42: Make separate reviews easy to tell apart
* **Status:** TODO
* **Created:** 2026-12-17
* **Description:** Asked for 2026-12-17. In the review screen's Conversation view it's hard to see where one review ends and the next begins; the user had to look twice to be sure they were reading the right review's comments. Every review has the same small "Review" heading with a relative time, separated only by a thin line and a little space, while the code snippets and thread cards below are much heavier. The heading also scrolls away.
Decided:
- Number the reviews in the order they were sent ("Review 1", "Review 2") and mark the most recent one "Latest".
- A review's heading stays at the top of the view while its comments scroll.
- Give each review a stronger heading and an outlined block around its comments.
- Thread cards in the Files view say which review the comment came from, at all times, not only before the agent replies.
- Reviews stay oldest first, with unsent drafts last.
Proposed, to confirm when planning:
- Approvals keep the "Approved" title and don't take a number, but can be the one marked "Latest". A comment sent with an approval says "Approval" on its Files card.
- The drafts section gets the same block and sticky heading, with no number.
Left out for now: collapsing older reviews.
To handle: the number comes from all of the session's reviews, so the Open/All filter doesn't change it and both views agree. The Files card is plain DOM (`threadCard.ts`) shared with the Conversation view, where repeating the review on every card isn't needed.
Pointers: `ConversationView.vue`, `conversation.ts`, `threadCard.ts`. `ReviewComment.reviewId` already links a comment to its review.
Tests: numbering and "Latest" with approvals mixed in, numbers unchanged by the filter, and the review shown on a Files card. The look in light and dark needs a check in the running app, by the user.

<a id="task-43"></a>
### #43: Take review replies through an MCP tool instead of parsing them from text
* **Status:** DONE
* **Created:** 2026-12-17
* **Description:** The agent answers review comments by calling a tool the app serves, instead of writing a `[REVIEW REPLY]` block that the app parses from the turn's final message. Reviews, approvals and thread answers still go to the agent as text through the outbox; only the replies change route.
**Why:** replies arrive structured, with paragraphs and code blocks intact. The app can reject a bad call (unknown comment ID, empty reply) so the agent corrects it in the same turn, where a malformed block is lost silently. Replies made before an interrupt are kept; `Stop` doesn't fire on Esc, so they're lost today.
**Decided**
- The tool replaces the block and its parser; they don't run side by side.
- Replies show in their threads as they arrive, but comments are marked addressed, and the user notified, only when the turn ends.
- An allow rule for `mcp__agent-studio__reply_to_review` in the per-launch settings file stops the prompt in manual, auto, acceptEdits, dontAsk and bypassPermissions (checked with CLI 2.1.352). Plan mode refuses the tool even with the rule; reviews don't happen while planning, so it's left that way (no `readOnlyHint`), and a review sent in plan mode shows as missing a reply.
- An interrupt ends the turn like any other: replies already made are kept and their comments addressed, and the comments it was asked about with no reply are marked as missing one. A later reply still lands and clears the mark.
- A second reply to the same comment is added to the thread after the first, not replacing it.
- A call with any bad entry (unknown or resolved ID, empty reply, an ID twice) is rejected whole and saves nothing.
- A comment counts as replied when its thread's last message is the agent's, so no migration is needed.
- Replies reach the review view through a `review-reply` session event.
- If the tool can't be called, the agent answers in the chat, and the missing-reply note points the user there.
**Plan:** .claude/specs/43-review-reply-mcp-tool.md in the feat/43-review-reply-mcp-tool worktree, in three slices: serve the tool to feature sessions (done), show replies as they arrive, ask for the tool and remove the block.
**Scope**
1. Check first, with the installed CLI: an allow rule for this one tool in the per-launch settings file stops permission prompts in each permission mode the app offers. Done; see Decided.
2. Serve the tool to feature sessions, e.g. `reply_to_review({ replies: [{ id: "C1", body: "..." }] })`. The project manager keeps `stage_session` alone; feature sessions don't get it.
3. Change the review, approval-with-comments and thread messages (`reviews.rs`) to ask for the tool, and remove the block and `parse_reply`. Update section 7 of draft-design.md to match.
4. When a turn ends and comments it was asked about have no reply, show that on their threads, so a missing reply (tool unavailable, call denied) isn't silent. This already exists (`missed_reply`); it carries over to the tool.
* **Resolution:** Feature sessions answer review comments with the reply_to_review tool, allowed in their per-launch settings (no prompt in any mode but plan, where reviews don't happen). Replies show in their threads as they arrive and are marked when the turn ends, interrupts included; the [REVIEW REPLY] block and its parser are gone. Built in three slices on feat/43-review-reply-mcp-tool.

<a id="task-44"></a>
### #44: Remember each repository's open screen when switching between repositories
* **Status:** DONE
* **Created:** 2026-12-17
* **Description:** Leaving a repository while a session's review (or terminal) is open, doing something in another repository, then coming back lands on the session list instead of the screen that was open. It's most confusing while waiting on a review.
**Cause:** `App.vue` keeps one `openSessionId`, `openView` and `repoView` for the whole app. Switching repositories only hides the open session (it is looked up among the selected repository's sessions), so coming straight back does restore it. Opening a session in the other repository overwrites it, though, and the first one is forgotten. The Sessions/Backlog tab is shared the same way: choosing Backlog in one repository shows Backlog in the next.
**Wanted:**
- Each repository remembers its own screen: session list, backlog, or an open session with its terminal or review. Selecting the repository in the sidebar returns to it.
- Back still goes to the session list, and that is then what the repository remembers.
- A remembered session that has since been removed falls back to the session list.
- Clicking a notification still opens what it is about, and that becomes the repository's remembered screen.
- Kept in memory only; a restart starts at the session list as it does now.
- "All repositories" keeps to the simplest behavior that works, since that view may be removed.
**To decide when planning:**
- The review screen is rebuilt when it reopens, so the selected file, commit range and Files/Conversation tab reset. Restoring at least the selected file and tab may be needed for it to feel like the same place.
- Comment text still being typed in the review is lost when switching repositories in the sidebar. Notification clicks already avoid this by checking `reviewView.writing`; the sidebar doesn't. Either keep the text or guard the switch.
**Tests:** Vitest coverage for switching away, opening a session in another repository and coming back; for the per-repository backlog tab; and for a removed session.
* **Resolution:** Shipped. Each repository returns to its own screen, "All repositories" included, and Back always goes to the session list. A review reopens on its file, commit range and Files/Conversation tab, with any text still being typed. If that text's file or commit has left the changes, it's shown above the diff to copy or discard. Notification clicks now open their target even while text is being written. All in memory only.

<a id="task-45"></a>
### #45: Named run configurations, with a split Run button to choose one
* **Status:** DONE
* **Created:** 2026-12-17
* **Description:** Run starts every one of the repository's run commands at once, so a command that is only wanted sometimes (tests, Storybook, the API against another environment) can't be added without starting it every time. Let a repository have several named run configurations, and make Run a split button: the main part starts the default configuration, and a connected chevron opens a menu of the others.
**Decided:**
- A configuration is a name and any number of run commands, started together. One of the repository's configurations is the default.
- Named configurations were chosen over a "Starts with Run" checkbox on each command: more to build, but each set of commands starts with one click.
- Each configuration owns its commands: there is no shared list to pick from. A command wanted in two configurations is typed in both.
- A running command is identified by its configuration and its name, so "API" in two configurations is two separate runs, each with its own tab. Tabs read "API (Dev)", show a tooltip with the configuration, command, folder and status, and shrink to a minimum width with an ellipsis.
- Starting a configuration leaves running commands alone, including other configurations', and starts only what isn't running. Two configurations that use the same port need the first one stopped by hand.
- Removing the default makes the first remaining configuration the default.
- Configuration names are unique within a repository, ignoring case (#47 has agents choose one by name).
- The Run commands dialog has a section per configuration, with its name and its own commands, and a dropdown choosing the default.
- With no configurations or an empty default, Run starts nothing and says what to set up. Empty configurations can be saved.
- The Run panel lists only commands that were started. Starting a configuration selects its first command that wasn't running.
- The chevron is hidden with fewer than two configurations.
- Existing repositories' commands become one configuration named "Dev", the default.
**Wanted:**
- Clicking Run starts the default configuration in the Run panel below the terminal. Its tooltip names the configuration and lists its commands.
- The chevron opens a menu of all the repository's configurations, the default marked; choosing one starts it. It doesn't change the default.
- Configurations are added, renamed, reordered and removed in the Run commands dialog on the repository's page, which also sets the default.
- Stop, Restart and Stop all otherwise work as now.
**Plan:** .claude/specs/45-run-configurations.md in the feat/45-run-configurations worktree, in four slices: storage and starting the default (done), runs keyed by configuration with only started ones in the panel, the dialog, the split button.
**Tests:** Rust tests for the migration, for storing configurations, and for starting only the chosen one's commands; Vitest for the menu and the dialog's editing logic.
Relates to #46 (header buttons colliding): the split button makes the terminal header slightly wider.
* **Resolution:** Each repository has named run configurations, each with its own commands, one of them the default; existing commands became a default configuration named "Dev" (migration 18). Runs are identified by session, configuration and name, so the Run panel shows only started commands, labelled "API (Dev)" with a tooltip. The Run commands dialog has a section per configuration and a dropdown for the default. A chevron joined to Run (shown from two configurations, 21px of the 24px #46 reserved) opens a menu to start any configuration without changing the default; HeaderMenu.vue gained a split variant and item notes for it. Built in four slices from .claude/specs/45-run-configurations.md in the feat/45-run-configurations worktree.

<a id="task-46"></a>
### #46: Keep header buttons from colliding when the window is narrow
* **Status:** DONE
* **Created:** 2026-12-17
* **Description:** The header rows hold more buttons than fit when the window is narrow or the sidebar is wide, and they collide. More are coming (the split Run button, #39's permission mode), so this needs a shared solution rather than trimming one header.
**Cause, from the code:** each header is a single flex row whose buttons never shrink or wrap. Only the title gives way, and once it has shrunk to nothing the rest overflows. The window can be as narrow as 900px, and the sidebar takes up to 40% of that.
**Headers affected:**
- Terminal (`TerminalView.vue`): Sessions, Agent/Review, title, End/Start agent, Run, Open, Plan, Info.
- Review (`ReviewView.vue`): Sessions, Agent/Review, title, Files/Conversation, Split/Inline, Submit review, Approve, Refresh.
- Repository page (`App.vue`): name, Sessions, Backlog, Run commands, Repo settings, Remove, the waiting count, New feature.
**Wanted:**
- Nothing overlaps or is cut off at the minimum window size with the sidebar at its widest, and every action stays reachable.
- The title keeps a readable minimum width.
- It responds to the header's own width, not the window's, since the sidebar can be resized and collapsed.
- The same approach in all three headers.
**Suggested approach, to settle when planning:** in steps as the header narrows, first drop secondary buttons to icons only (keeping their tooltip and an accessible name), then move the least used ones into a "More" menu. CSS container queries cover the first step without measuring in code. Primary actions (Submit review, Approve, Run, New feature) keep their labels longest. Wrapping to a second row is simpler, but takes height from the terminal and resizes it.
**Check:** in the running app at several widths with the sidebar wide, narrow and collapsed, including the longest states (draft counts, unanswered threads, plan count).
* **Resolution:** All three headers respond to their own width through CSS container queries: secondary buttons drop to icons, then the least used move into a More menu (terminal and review; the repository page didn't need one). Widths are worked out for the longest labels at the narrowest header (540px), so adding a header button means rechecking them: about 24px is reserved in the terminal header for #45's chevron, nothing for #39. OpenMenu.vue became HeaderMenu.vue, which #45 can reuse.

<a id="task-47"></a>
### #47: Let agents run the repository's run configurations through the app
* **Status:** TODO
* **Created:** 2026-12-17
* **Description:** Follow-up to #45. Agents tend to start the repository's apps on their own, in a background shell the app knows nothing about. The user can't stop those from the app, only by asking the agent, and the agent often ends just the shell: with Vite, the npm/pnpm command goes away and the Vite server stays, holding its port. Give agents tools to run the configurations the user allows, so what they start appears in the Run panel, can be stopped there by the user, and ends with everything it started.
**Wanted:**
- Each run configuration has an "Allow AI to call" checkbox in the Run commands dialog, off by default.
- The app serves the agent tools to list the allowed configurations (names, folders and full commands), start one, stop it, and read its status and recent output. Without the output, an agent would have reason to start its own copy to see a build error or the port.
- They run through the same `RunManager` as the Run button: one copy per session, the same tabs, Stop and Restart, the same Job Object. Starting one that is already running reports that rather than starting a second.
- The agent chooses a configuration by name and can't pass or change a command. Configurations that aren't allowed are neither listed nor started.
- Starting returns promptly rather than waiting for a server to exit.
- The session's system prompt tells the agent to use these tools instead of starting the apps in its own shell, when the repository has allowed configurations.
- What an agent starts shows in the Run panel without the user having clicked Run.
**Limits:** this steers agents, it doesn't prevent them from starting a server in their own shell. Blocking that would need a hook that returns a decision, which the app doesn't do. Servers an agent still starts itself aren't in the app's job and remain its own to stop.
**To decide when planning:**
- Whether an agent may stop or restart something the user started. Recommended: yes for allowed configurations, since it needs to restart after some changes, with the panel showing it happened.
- How much output to return, and whether the app has to start keeping it: check what the backend holds today, as output is sent to the frontend as events.
- Whether the project manager gets the tools too. Recommended: feature sessions only at first.
**Check first:** with the installed CLI, that an allow rule for these tools in the per-launch settings file stops permission prompts in every permission mode the app offers. The checkbox is the user's permission, so a prompt on every call would defeat it. #43 needs the same check.
**Where it is now:** `mcp.rs` serves the app's tools, but only the project manager gets the MCP config (`commands.rs`), for `stage_session`, which feature sessions shouldn't get. #43 also needs tools served to feature sessions, so whichever is built first does that part.
**Tests:** Rust tests that only allowed configurations are listed and started, that a second start doesn't duplicate, and that feature sessions don't get `stage_session`; Vitest for the checkbox.

<a id="task-48"></a>
### #48: Stop a run command promptly when its shell asks "Terminate batch job (Y/N)?"
* **Status:** DONE
* **Created:** 2026-12-17
* **Description:** Stopping some run commands (seen with Vite) shows a prompt asking whether to stop, and nothing more happens until the app's timeout ends the process.
**Likely cause, to confirm first:** Stop sends Ctrl+C and gives the command 5 seconds (`GRACE` in `run.rs`) before closing its job. On Windows, pnpm and npm are usually `.cmd` files run by `cmd.exe`. The server exits on Ctrl+C, but `cmd.exe` then asks "Terminate batch job (Y/N)?" and waits for an answer nobody gives, so every Stop takes the full 5 seconds. Closing the job does end everything, so this is a delay, not a leftover process.
This is separate from an agent leaving Vite running (#47): there the agent ends only the shell and the server survives, with no job to catch it.
**Wanted:**
- Stopping such a command ends soon after the server itself has exited, without the user answering the prompt.
- Commands that shut down cleanly on Ctrl+C (`dotnet watch`) still get their time to do so.
- No process is left running, as now.
- The same for Restart, Stop all and teardown. Stop all and teardown stop commands one at a time, so the delays add up there.
**Options, to test against a real `pnpm dev`:**
- Close the job as soon as only shells (`cmd.exe`, PowerShell, the console host) are left in it. Doesn't depend on the prompt's wording, which Windows translates; needs the job's process list.
- Send a second Ctrl+C shortly after the first, or answer the prompt. Simpler, but a second Ctrl+C can cut short a server's clean shutdown.
- A shorter grace period. Simplest, but it takes time away from every command.
**Tests:** a regression test with a small `.cmd` file that runs a program ending on Ctrl+C, which Stop should end well within the grace period.
* **Resolution:** Shipped. The cause was as described, reproduced with .cmd files and npm (pnpm.exe doesn't show the prompt). After Ctrl+C, Stop closes the job once only cmd.exe and the console host have been left under the command's own shell for 200 ms. "Only shells left" was too broad: it would cut off cleanup done by PowerShell itself.

<a id="task-49"></a>
### #49: Let a server started with pnpm finish shutting down when its run command is stopped
* **Status:** TODO
* **Created:** 2026-12-17
* **Description:** Stopping a run command started with `pnpm` can cut the server's clean shutdown short. Found while reproducing #48.
**Seen:** with `pnpm` running a Node program that takes 2 seconds to clean up on Ctrl+C, the command's PowerShell ended about 35 ms after Ctrl+C, while the Node program was still cleaning up. Stop then closed the job, which ended it: its cleanup never finished. The same program under `npm run` or a `.cmd` file finishes.
**Cause:** Stop gives the command up to 5 seconds (`GRACE` in `run.rs`), but `wait_for_interrupted` in `terminal.rs` stops waiting as soon as the command's top process ends, whatever else is still running in the job.
**Wanted:** a program that is shutting down on Ctrl+C gets the rest of the grace period even when the shell that started it has already ended.
**The difficulty:** waiting for the whole job to empty would make Stop wait the full 5 seconds for processes that Ctrl+C never reaches, such as one started hidden with `Start-Process`. Today Stop ends those at once, and a test in `run.rs` expects that. The two need telling apart, for example by whether a process is attached to the command's console.
**Tests:** a program that outlives its shell and takes 2 seconds to clean up finishes; the existing test with the detached process still passes.

<a id="task-50"></a>
### #50: Let the agent annotate its changes for review through MCP tools
* **Status:** TODO
* **Created:** 2026-12-18
* **Epic:** #2
* **Description:** Give feature sessions tools for telling the reviewer about their work, shown on the review screen:
- **Notes on diff hunks:** "changed this because…", shown inline next to the lines, so "why did it do this?" is answered before the user asks.
- **Review hints:** "look closely at the retry logic in `outbox.rs`; I'm least sure of it", so attention goes where the risk is.
- **End-of-turn summary** (maybe): what changed, what it didn't do, what it's unsure about.
**Why:** Agent Studio is review-first: it makes careful review of agent-written code cheaper, where tools like VS Code's Agents window are AI-first. Text parsing could never carry this reliably; MCP can (see the principle on epic #2).
**Blocked on #43**, which serves the app's MCP server to feature sessions and checks that an allow rule stops permission prompts for its tools. If that check fails, these tools would prompt on every call; stop and discuss.
**To settle when planning**
- Which of the three ship first; the hunk notes are likely the most valuable.
- How notes anchor to lines, and what happens to them when a later turn changes those lines.
- How the agent is asked to use them (review message, launch prompt) without turning every turn into a wall of notes.

<a id="task-51"></a>
### #51: Theming pass: a modern, rounded look
* **Status:** DONE
* **Created:** 2026-12-18
* **Description:** The visual design pass that feature slices have deferred: the user likes the modern, "bubbly" style of VS Code's Agents window (rounded surfaces, softer chrome) and wants Agent Studio to move in that direction.
**Before starting:** collect reference screenshots from the user of what they like (taken by the user, or tab captures through the Chrome extension; never screen capture). Decide the scope with them: a theme (tokens for color, radius, spacing, type) applied across the app, versus restyling screens one at a time.
**Notes**
- Monaco's diff editor has its own theme; it should match.
- Checked in the running app by the user; Claude doesn't start the app.
* **Resolution:** One app-wide theme (Ink palette, floating panes, roomier density), defined as role tokens in style.css and mirrored in palette.ts, which builds the Monaco and terminal themes; shared primitives (btn, field, pill, pane, card, seg) replace per-component classes. Restyled screen by screen: app shell with session search (Ctrl+Shift+K), dashboard and backlog (status-coloured pills, Open terminal on attention items), session view as two panes (one shared Plan/Info side pane, Esc steps back, Plan/Info in More when narrow), review screen (All/Uncommitted/Commit switch, new thread card layout with one-click resolve and the reply box as the thread's foot), and dialogs. The old ink palette is gone. Follow-up: theme customizer (#60).

<a id="task-52"></a>
### #52: Make the review screen fast
* **Status:** DONE
* **Created:** 2026-12-18
* **Epic:** #2
* **Description:** The review screen performs badly next to VS Code's Agents window review pane (user report, 2026-12-18).
**Measure before changing anything.** Ask the user which part is slow: opening a review, switching files, scrolling a large diff, typing or saving a comment, or something else. Then profile that path (browser devtools performance trace in the dev app, run by the user; Rust-side timings for the git calls behind it).
**Known so far:** `ReviewView.vue` uses a single `DiffView.vue` (one Monaco diff editor) and swaps models in per file, so it isn't the one-editor-per-file problem. Candidates to check, not conclusions: git calls per file switch (diff and file contents fetched on demand?), model creation and disposal per switch, inline comment view zones being rebuilt, Vue reactivity over large diff data, and the file tree with many files.
**Done when** the slow path the user named feels comparable to VS Code's, with a before/after measurement recorded in the task.
**Slow paths (user, 2026-12-18):** opening a review and switching files; a visible wait, not jank. Spec: `.claude/specs/52-review-screen-performance.md`.
**Baseline (2026-12-18, dev build, uncommitted range, `[timing]` log):**
- Every git run costs ~70–100 ms, whatever it does: even `git --version` averages 76 ms on this machine. So the time is process startup, and the number of git runs is the whole story.
- Switching files: `file_diff` takes 435–558 ms (about 490 typical) for 6 git runs. Only one of them (`git show` of the original) reads the file; the other 5 rebuild the change set to check the path.
- Opening a review: `list_commits` 309 ms (2 runs; the first `merge-base` was 231 ms cold), then `list_changes` 387 ms (5 runs), one after the other: about 700 ms before the file list. Then the first `file_diff` takes 435 ms. `list_comments`, running alongside, takes 880 ms for 12 runs (two change sets and repeated `git show`s).
- Frontend (devtools Timings track):
  - `review:open` 707 ms, all of it git.
  - The first `diff:load` in an app run is 1.88 s: ~0.45 s of git and **~1.4 s of Monaco's library loading**. A second review opened in the same run has a first `diff:load` of ~500 ms, so the 1.4 s is the one-time load, not creating the editor.
  - Later `diff:load`s are ~500 ms, about the same as `file_diff`'s git, so model swaps cost next to nothing.
- So the first open in an app run takes ~0.7 s, then ~1.9 s more until the first diff shows (~2.6 s in all). Each file switch takes ~0.5 s, nearly all of it git.
**After slice 2 (file switch reads only the file, 2026-12-18):**
- `file_diff` takes 65–68 ms for 1 git run, and under 1 ms (0 runs) for a new file. `diff:load` is ~80 ms, less on small files. Was ~490 ms and 6 runs.
- The first `diff:load` in an app run is still 1.2 s (Monaco's load; slice 3).
- `review:open` is ~470 ms (`list_commits` ~135 ms + `list_changes` ~330 ms). It's unchanged by this slice, just faster git in this run.
- Switching no longer flashes a loading message: the last diff stays up until the next is in (the user confirmed it "works super well").
**After slice 3 (Monaco preloaded while the app is idle, 2026-12-18):**
- The first `diff:load` in an app run is ~140 ms (was 1.2 s after slice 2, 1.88 s at the baseline). `diff:editor` and `diff:computed` are both tiny, so neither the library nor its diff worker is waited on.
**A one-off slow open (2026-12-18).** Once, a review with no uncommitted changes took ~4.6 s to open: `git diff --numstat <HEAD>` against the worktree took 3697 ms, and the same comparison with `--name-status` right after took 137 ms. It didn't come back: two more opens of a no-changes review each ran `--numstat` in ~70 ms. So it's not a stale index on every open, and `git update-index --refresh` isn't the fix. Most likely it was a cold read of the worktree's files. The `[timing]` log stays in, so it will show if it recurs.
**Before slice 4 (opening):**
- A review with no uncommitted changes always fell back to all changes, which cost another `list_changes` (4 runs, ~260–380 ms).
- `list_comments` makes 9 runs (~610–660 ms) on a session with comments, rebuilding two change sets.
**After slice 4 (one `open_review` call, git runs side by side, 2026-12-18):**
- `open_review` takes 176–191 ms for 6 git runs, which add up to ~480 ms, so the runs do overlap on this machine. Opening was ~470 ms after slice 2 and ~700 ms at the baseline.
- With no commits on the branch and nothing uncommitted, the fallback is skipped: 6 runs, not 10.
- `list_comments` builds its change sets side by side too: 361 ms for 9 runs (was 610–660 ms). One run with comments took 670 ms for 12 runs. Slice 5 takes it off the opening path.
**After slice 5 (comments placed in `open_review`, 2026-12-18):**
- No `list_comments` call at open.
- Without comments, `open_review` takes 147–224 ms for 6 runs, the same as slice 4.
- With comments, it takes 312 ms for 8 runs: two more for the all-changes diff, which the comments' own text is in. The comments arrive with the file list at ~312 ms, instead of from a `list_comments` that only started after opening finished (~550–850 ms). The file list itself waits ~130 ms longer than in slice 4.
- Every run in that sample was slower than usual (100–165 ms each, against ~70 ms), the first wave's 3 included. So it doesn't show whether 5 processes at once cost more than 3. If reviews with comments feel slower to open, the option is to return the file list first and the comments right after, reusing the same change sets.
* **Resolution:** Every git run costs ~75 ms here (process start), so the fixes cut and overlap git runs and preload Monaco. Switching files went from ~490 ms to ~65–80 ms (one `git show`; the last diff stays up meanwhile, so there's no flash). The first diff of an app run went from ~1.9 s to ~140 ms (Monaco preloaded while idle). Opening went from ~700 ms to ~150–220 ms (one `open_review` call with git runs side by side); with comments it's ~310 ms, and they arrive with the file list. The user finds it faster overall. Numbers per slice are above; the `[timing]` log and Timings spans stay in dev builds.

<a id="task-53"></a>
### #53: Merge a session's branch into main from the app
* **Status:** TODO
* **Created:** 2026-12-18
* **Epic:** #4
* **Description:** A Merge action on a session, as design doc §5.7 describes. It was never built, but CLAUDE.md:63, the ship-slice skill and backlog.md's skills note already point agents and the user to it.
Steps:
1. **Pre-checks:** the session is idle (no turn running), its worktree has no uncommitted changes, and the main checkout is clean and has the base branch checked out. A failed check says which one failed and changes nothing.
2. **Update the branch:** rebase it onto the current base in its worktree. If that conflicts, abort the rebase, create an ERROR attention item, and offer "Ask agent to rebase and resolve", which goes into the session's terminal through the outbox and is labelled as coming from the app.
3. **Merge:** `git merge --ff-only <branch>` in the main checkout.
4. **Teardown:** reuse remove_session (worktree remove + prune, with the option to delete the branch). Keep the session record with status MERGED (the type already has that status) instead of deleting it.
Out of scope: updating main from origin first (step 1 of CLAUDE.md's branching flow), pushing, rerunning tests after the rebase, and squash or merge-commit strategies (#12). Discard already exists as Remove session.
Tests: Rust tests on throwaway repos (git::test_support::temp_repo) for the happy path, each failed pre-check, and a rebase conflict that leaves the branch and worktree as they were.
Once this ships, check that the wording in CLAUDE.md:63 and ship-slice/SKILL.md:37 matches what was built.

<a id="task-54"></a>
### #54: Have the agent fetch reviews through an MCP tool instead of pasting them
* **Status:** TODO
* **Created:** 2026-12-18
* **Epic:** #2
* **Description:** The outbox types a one-line pointer into the terminal ("Review 3 is ready: fetch it with get_review") and the agent calls a `get_review` tool the app serves, which returns the review's comments structured: IDs, file, side, line range, the anchored text, body. Same for approval-with-comments and thread messages.
**Why:** long multi-line pastes into the CLI's input box are the fragile part of the outbox, and they fill the user's terminal. The content still enters the agent's context (as a tool result), so this doesn't shrink context; it makes the paste short and the payload structured, and the agent can call the tool again after compaction.
**Decided (2026-12-18)**
- An MCP tool, not a file written to the worktree: a file there needs `.git/info/exclude`, can be edited, deleted or staged by the agent, and outside the worktree it needs `--add-dir` or prompts on Read.
**Blocked on #43**, which serves the app's MCP server to feature sessions and checks that an allow rule stops permission prompts for its tools.
**To settle when planning**
- What the typed line says when the tool is unavailable or the call is denied, so the review isn't silently lost (fall back to pasting the full text?).
- Whether `get_review` takes a review ID or always returns the latest unanswered one.
- How the reply ask (#43's `reply_to_review`) is phrased in the tool result rather than in the typed message.

<a id="task-55"></a>
### #55: Spike: a read-only forked session for quick review questions
* **Status:** TODO
* **Created:** 2026-12-18
* **Epic:** #2
* **Description:** Check, with the installed CLI, that a session can be forked into a read-only side agent that answers questions about the work without touching the main session or worktree. First of three tasks for a quick-ask assistant on the review screen (then the panel, #56, then inline Ask threads, #57).
**The idea (2026-12-18):** "ask me something quick" while reviewing, e.g. "why did you do this?", without cluttering the main agent's conversation. A fork answers from the agent's actual history rather than by inference. Change requests still go to the main agent as review comments; the assistant is for understanding. It only speaks when asked (no Clippy-style interruptions).
**Approach to check:** `claude -p --resume <session> --fork-session --output-format stream-json`, with tools limited to read-only (Read, Grep, Glob). Follow-up questions resume the fork's own session ID. Print mode means no permission prompt can leave it waiting on the user; a disallowed tool just fails.
**Check**
1. The flags combine as expected on the installed CLI (`--fork-session` exists in 2.1.352); capture real stream-json output as fixtures.
2. The fork's hooks stay separate from the main session's: it must not change the main session's status, attention items or transcript tracking (own `--settings`, or none).
3. Running it while the main session is mid-turn doesn't disturb the main session (one writer per session: the fork has its own ID).
4. Cost and latency on a long session; whether it reuses the main session's prompt cache when that session was recently active.
5. How print mode is billed on the user's plan.
6. Whether the tool restriction holds (no edits or shell), whatever permission mode the main session runs in.
**Outcome:** findings and fixtures, and a go/no-go for #56. If a check fails, stop and discuss.

<a id="task-56"></a>
### #56: Quick-ask assistant panel on the review screen
* **Status:** TODO
* **Created:** 2026-12-18
* **Epic:** #2
* **Description:** A small panel docked to a corner of the review screen, collapsed to a button until opened (with a keyboard shortcut), where the user asks a forked, read-only copy of the session quick questions and sees answers as rendered markdown.
**Blocked on #55** (the fork spike).
**Scope**
- Each question runs the fork in print mode with stream-json; the panel streams and renders the answer. Follow-ups resume the fork.
- Selected lines in the diff attach to the question as a chip, e.g. "`outbox.rs` 40–52 (new)", carrying path, side, range and the lines' text (the anchor `comments.rs` builds). With no selection the question is general.
- One fork per review round; fork again when the main session has had new turns since, so answers aren't about stale state.
- Plain UI; visual design is a separate pass.
**To settle when planning**
- Whether the conversation persists (SQLite) across closing the panel or restarting the app, or is thrown away per round.
- What the panel shows while a fresh fork is starting, and on failure.
- Whether an answer can be copied into a draft review comment from here (#57 adds Turn into comment).

<a id="task-57"></a>
### #57: Ask threads on diff lines, with Turn into comment
* **Status:** TODO
* **Created:** 2026-12-18
* **Epic:** #2
* **Description:** Next to **Comment**, the line-selection gesture on the review screen offers **Ask**: the question goes to the quick-ask assistant (fork) and shows inline on those lines as a thread, styled differently from review comments. **Turn into comment** makes it a draft review comment for the main agent, so an answer that reveals a real problem becomes feedback in one click.
**Blocked on #56** (the quick-ask assistant panel).
**To settle when planning**
- Whether Ask threads also appear in the panel's conversation, or only inline.
- How Ask threads relocate when the code moves (reuse `comments::relocate`) and what happens to them after the round.
- What Turn into comment carries over: the question, the answer, or both, and whether the user edits it first.
- Whether Ask threads show in the conversation view (#29) or stay out of the session's review history.

<a id="task-58"></a>
### #58: Unread replies: attention item when a turn ends without changes
* **Status:** TODO
* **Created:** 2026-12-18
* **Description:** Problem: a turn that ends IDLE (no worktree changes) leaves nothing on the dashboard, so "the agent replied and is waiting on me" looks the same as "nothing to do". The PM session always ends IDLE (it has no branch diff); feature sessions do too when they ask a clarifying question or answer one. This breaks the "nothing blocks silently" rule.
Decisions (2026-12-18):
- Model it as a new non-blocking attention item kind (e.g. "Replied"), not a new session status. Status is about the agent; unread is about the user.
- Created when a turn ends IDLE (hooks.rs `at_rest`). Not for NEEDS_REVIEW, which already gets "Changes ready to review". At most one open per session.
- Automatic turns count: a turn started by the outbox (e.g. a sent review) that ends IDLE still creates it.
- Read = opening that session's terminal with the window focused. No keystroke needed. Also resolved when the next turn starts (RUNNING/PLANNING in `attention::apply`).
- Not created if the user is already viewing that session's terminal with the window focused when the turn ends (same focus info notify.rs uses).
- Same mechanism for PM and feature sessions; no PM special case.
Optional: show the start of the Stop hook's `last_assistant_message` as the item's summary, so the dashboard shows what the agent said.
Tests: Rust tests for create on IDLE, no create on NEEDS_REVIEW, resolve on new turn, resolve on view, no create while viewed.

<a id="task-59"></a>
### #59: Keep a review thread's scroll position when its comments are redrawn
* **Status:** DONE
* **Created:** 2026-12-18
* **Description:** When a new comment or reply comes in from the agent while a review is open, every thread card scrolls back to the top. If you'd scrolled down a long thread to read it, you lose your place.
**Cause.** `renderComments()` in `src/components/DiffView.vue` removes every overlay widget and view zone and builds the cards again from `threadCard()`. A card scrolls inside itself (`max-height: 360px; overflow: auto` in `src/threadCard.css`), so each new node starts at `scrollTop = 0`. Any change to `props.comments` triggers this, so an update to one thread resets the scroll in all of them.
**Fix.**
- Before tearing down a side's cards, record each card's `scrollTop` by comment id, and put it back on the new node once it's laid out. That's after the height is measured, and before or in `onDomNodeTop` when it's shown, so it doesn't flash at the top.
- If the card was scrolled to the bottom (or near it) when a new reply arrived, keep it at the bottom so the new reply is in view, the way a chat does. Otherwise keep the exact offset.
- Keep the cards that didn't change exactly where they were. Updating only the changed card instead of rebuilding them all would also work, but only if it stays small. Keeping the scroll positions is enough for this task.
- Check whether the editor's own scroll position moves when the zones are rebuilt (a card above the viewport changing height). If it does, say so in the session rather than fixing it here. This task is about the card's inner scroll.
- An open reply composer's text and caret must survive the redraw too. Check that they do today, and keep it that way.
**Done when**
- A reply arriving in a thread you've scrolled partway through leaves that thread where it was.
- A thread scrolled to the bottom shows the new reply.
- Other threads on the file keep their scroll positions.
- A Vitest test covers the save-and-restore logic. Pull it into a small helper if that makes it testable outside Monaco.
- The user checks it in the running app with a long thread while the agent replies.

<a id="task-60"></a>
### #60: Theme customizer
* **Status:** TODO
* **Created:** 2026-12-18
* **Description:** A full theme customizer in Settings: let the user adjust the app's colors (surfaces, text, accent, status colors) and possibly radius and density, beyond today's light/dark mode and accent setting.
**Depends on:** #51, which defines the design values as named CSS variables in `src/style.css`, grouped so a customizer can override them at runtime on `:root` without touching components. The Monaco and terminal themes are built from `src/palette.ts`, so a customizer must also feed those.
**Open questions:** presets vs free editing; import/export of themes; whether radius and density are part of it.

## Epics

<a id="epic-1"></a>
### Epic #1: Backlog and project manager
* **Description:** Work driven from the repository's drbacklog backlog and its project manager agent (design doc §5.8, §5.9 and the Backlog phase of the roadmap).

<a id="epic-2"></a>
### Epic #2: Review
* **Description:** Reviewing a session's change set and sending feedback to its agent (design doc §5.5, §7).
**Principle (2026-12-18): MCP for what the agent reports, hooks for what happens to it.** Anything the agent tells the app (review replies, notes on its changes, summaries) goes through a tool the app serves, not text parsed from the transcript: replies arrive structured, bad calls are rejected so the agent fixes them in the same turn, and nothing is lost on an interrupt. Things that happen *to* the agent (turn start/end, waiting on a permission or question, stalls, Esc) stay on hooks and the transcript, since the agent can't report them itself. Permissions and the CLI's built-in questions stay in the terminal: the user answers them there. This holds whether or not other agent CLIs are ever supported; if they are, each gets its own support rather than an abstraction designed around Claude Code alone. #43 is the pathfinder: its check that an allow rule stops permission prompts for the app's tool applies to every tool after it.

<a id="epic-3"></a>
### Epic #3: Sessions and terminal
* **Description:** The agent's terminal, hooks, status and the outbox that types into it (design doc §5.3, §5.6). Mostly the known gaps listed in §10.

<a id="epic-4"></a>
### Epic #4: Worktrees and merging
* **Description:** Creating, syncing, merging and tearing down worktrees (design doc §5.2, §5.7). Mostly deferred ideas from §10.

<a id="epic-5"></a>
### Epic #5: Other users
* **Description:** Assumptions that hold for the author's machine but not for teammates: their shells, their Node setup, their CLI install. Raise before any team demo.

<a id="epic-6"></a>
### Epic #6: Releases and quality
* **Description:** Builds, releases, auto-update and checks (design doc §11).

<a id="epic-7"></a>
### Epic #7: macOS
* **Description:** A macOS build of Agent Studio, first for the user's own Mac, then for teammates on Macs. Most Windows-only code already has #[cfg(windows)]/#[cfg(not(windows))] splits, so the work is mostly filling in what the non-Windows paths do or assume: PATH when opened from Finder or the Dock, run commands on Unix, the Shell button, Cmd keys, fonts, and bundling. Tauri can't cross-compile to macOS from Windows: build and check each slice on the user's Mac (the in-app UI check is required). Windows stays the primary platform; every slice must leave the Windows behaviour unchanged.
