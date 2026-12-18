// Typed wrappers around the backend's Tauri commands. Tauri maps these camelCase
// argument names to the snake_case parameters of the Rust functions.
import { invoke } from "@tauri-apps/api/core";
import type {
  Backlog,
  BacklogTask,
  BranchCommit,
  ChangedFile,
  ChangeSet,
  FeatureDraft,
  FileDiff,
  FolderState,
  FontFamily,
  NewComment,
  PermissionMode,
  PlanningSkill,
  PlanningSkillText,
  Repository,
  Review,
  ReviewComment,
  RunConfiguration,
  RunState,
  ReviewRange,
  SubmittedReview,
  ThreadReplySent,
  Session,
  SettingsFile,
  SettingsKind,
  SliceProgress,
  SpecFile,
  StagedSession,
  WorktreePlan,
} from "./types";
import type { AttentionItem } from "./events";
import type { Outbox } from "./outbox";

export const api = {
  addRepository: (path: string) => invoke<Repository>("add_repository", { path }),

  inspectFolder: (path: string) => invoke<FolderState>("inspect_folder", { path }),

  setUpRepository: (path: string, commitFiles: boolean) =>
    invoke<Repository>("set_up_repository", { path, commitFiles }),

  createProject: (parent: string, name: string) =>
    invoke<Repository>("create_project", { parent, name }),

  listRepositories: () => invoke<Repository[]>("list_repositories"),

  removeRepository: (repoId: string) => invoke<void>("remove_repository", { repoId }),

  /** The app-wide Claude config folder (`CLAUDE_CONFIG_DIR`), null for the default. */
  claudeConfigDir: () => invoke<string | null>("claude_config_dir"),
  /** Saves the app-wide Claude config folder; blank clears it. Returns what was saved. */
  setClaudeConfigDir: (dir: string) => invoke<string | null>("set_claude_config_dir", { dir }),
  /** Saves a repository's own Claude config folder; blank falls back to the app-wide one. */
  setRepositoryClaudeConfigDir: (repoId: string, dir: string) =>
    invoke<Repository>("set_repository_claude_config_dir", { repoId, dir }),

  listFonts: () => invoke<FontFamily[]>("list_fonts"),

  previewWorktree: (repoId: string, branchName: string, baseBranch?: string) =>
    invoke<WorktreePlan>("preview_worktree", { repoId, branchName, baseBranch }),

  createSession: (
    repoId: string,
    branchName: string,
    baseBranch?: string,
    workingMode?: PermissionMode,
    taskId?: number,
    firstMessage?: string,
    /** The staged session it's created from, which is dropped once it's created. */
    stagedId?: string,
  ) =>
    invoke<Session>("create_session", {
      repoId,
      branchName,
      baseBranch,
      workingMode,
      taskId,
      firstMessage,
      stagedId,
    }),

  /** The sessions project managers staged, in every repository, oldest first. */
  listStaged: () => invoke<StagedSession[]>("list_staged"),

  dismissStaged: (stagedId: string) => invoke<void>("dismiss_staged", { stagedId }),

  listSessions: (repoId?: string) => invoke<Session[]>("list_sessions", { repoId }),

  removeSession: (sessionId: string, force: boolean, deleteBranch: boolean) =>
    invoke<void>("remove_session", { sessionId, force, deleteBranch }),

  defaultWorkingMode: (repoId?: string) =>
    invoke<PermissionMode>("default_working_mode", { repoId }),

  /** Spec files in the session's worktree (`.claude/specs/`), newest first. */
  listSpecs: (sessionId: string) => invoke<SpecFile[]>("list_specs", { sessionId }),

  readSpec: (sessionId: string, name: string) => invoke<string>("read_spec", { sessionId, name }),

  /** How far the session is through its newest spec's slices; null for the project
   *  manager or when there is no spec with checkbox slices. */
  specProgress: (sessionId: string) => invoke<SliceProgress | null>("spec_progress", { sessionId }),

  /** What a review opens on: the branch's commits, newest first, and the changes of the range
   * shown. That's `picked` while it's on the branch, or else `held` while it is, or else the
   * uncommitted changes, falling back to all of them when there are none (unless picked).
   * With them, the session's comments placed on that range's diff, and its reviews. */
  openReview: (sessionId: string, picked: ReviewRange | null, held: ReviewRange | null) =>
    invoke<{
      commits: BranchCommit[];
      range: ReviewRange;
      changes: ChangeSet;
      comments: ReviewComment[];
      reviews: Review[];
    }>("open_review", {
      sessionId,
      picked,
      held,
    }),

  /** Both sides of one changed file, from the change set it's in (its `from` and `to`),
   * as that set was read: the backend doesn't read the set again. */
  fileDiff: (sessionId: string, file: ChangedFile, sides: Pick<ChangeSet, "from" | "to">) =>
    invoke<FileDiff>("file_diff", {
      sessionId,
      file: {
        path: file.path,
        oldPath: file.oldPath,
        status: file.status,
        binary: file.binary,
        from: sides.from,
        to: sides.to,
      },
    }),

  /** A session's review comments, by file and line, placed on the diff of `range` too. */
  listComments: (sessionId: string, range?: ReviewRange) =>
    invoke<ReviewComment[]>("list_comments", { sessionId, range: range ?? null }),

  /** Saves a draft comment on the diff of `range`; the backend records the lines and context it's on. */
  addComment: (sessionId: string, comment: NewComment, range?: ReviewRange) =>
    invoke<ReviewComment>("add_comment", { sessionId, comment, range: range ?? null }),

  editComment: (id: string, body: string) => invoke<ReviewComment>("edit_comment", { id, body }),

  deleteComment: (id: string) => invoke<void>("delete_comment", { id }),
  resolveComment: (id: string) => invoke<ReviewComment>("resolve_comment", { id }),
  /** Opens a resolved comment again: addressed if the agent has replied, else submitted. */
  reopenComment: (id: string) => invoke<ReviewComment>("reopen_comment", { id }),
  /** The session's submitted reviews and approvals, oldest first. */
  listReviews: (sessionId: string) => invoke<Review[]>("list_reviews", { sessionId }),
  /** Sends an answer in a sent comment's thread to the agent on its own. */
  replyToComment: (sessionId: string, commentId: string, body: string) =>
    invoke<ThreadReplySent>("reply_to_comment", { sessionId, commentId, body }),
  /** Sends the drafts as one review message, or an approval (with any drafts as
   * suggestions); returns the review and the message. */
  submitReview: (sessionId: string, summary: string | null, approve: boolean) =>
    invoke<SubmittedReview>("submit_review", { sessionId, summary, approve }),

  /** Reads the repository's backlog through drbacklog. */
  loadBacklog: (repoId: string) => invoke<Backlog>("load_backlog", { repoId }),

  /** Makes `file` the repository's backlog (creating it with `create`) and reads it. */
  chooseBacklogFile: (repoId: string, file: string, create: boolean) =>
    invoke<Backlog>("choose_backlog_file", { repoId, file, create }),

  /** Drafts a feature session's branch name and first message from a backlog task. */
  draftFeature: (repoId: string, task: BacklogTask, epic: string | null) =>
    invoke<FeatureDraft>("draft_feature", { repoId, task, epic }),

  /** Renames the session's branch (not its folder); with tellAgent, the agent gets a note. */
  renameBranch: (sessionId: string, newName: string, tellAgent: boolean) =>
    invoke<Session>("rename_branch", { sessionId, newName, tellAgent }),

  /** Opens Windows Terminal in the session's worktree. */
  openShell: (sessionId: string) => invoke<void>("open_shell", { sessionId }),
  /** Opens a changed file in the VS Code window of the session's worktree, at `line` if given. */
  openInVsCode: (sessionId: string, path: string, line: number | null) =>
    invoke<void>("open_in_vscode", { sessionId, path, line }),
  /** Opens the session's worktree (the main checkout for the PM session) in VS Code. */
  openFolderInVsCode: (sessionId: string) => invoke<void>("open_folder_in_vscode", { sessionId }),
  /** The repository's run configurations with their commands, for the Run button. */
  listRunConfigurations: (repoId: string) =>
    invoke<RunConfiguration[]>("list_run_configurations", { repoId }),
  /** Replaces the repository's run configurations; returns them as stored (trimmed, with a default). */
  setRunConfigurations: (repoId: string, configurations: RunConfiguration[]) =>
    invoke<RunConfiguration[]>("set_run_configurations", { repoId, configurations }),
  /** The session's run commands that have been started, and where each stands. */
  listRuns: (sessionId: string) => invoke<RunState[]>("list_runs", { sessionId }),
  /** Starts a run configuration's commands in the session's worktree; running ones are left alone. */
  startRuns: (sessionId: string, configuration: string, cols: number, rows: number) =>
    invoke<void>("start_runs", { sessionId, configuration, cols, rows }),
  /** Stops one run command (if it's running) and starts it again. */
  restartRun: (sessionId: string, configuration: string, name: string, cols: number, rows: number) =>
    invoke<void>("restart_run", { sessionId, configuration, name, cols, rows }),
  /** Stops one run command: Ctrl+C, then whatever is left is ended. */
  stopRun: (sessionId: string, configuration: string, name: string) =>
    invoke<void>("stop_run", { sessionId, configuration, name }),
  /** Stops every one of the session's running commands, as stopRun does, one at a time. */
  stopRuns: (sessionId: string) => invoke<void>("stop_runs", { sessionId }),
  writeRun: (sessionId: string, configuration: string, name: string, data: string) =>
    invoke<void>("write_run", { sessionId, configuration, name, data }),
  resizeRun: (sessionId: string, configuration: string, name: string, cols: number, rows: number) =>
    invoke<void>("resize_run", { sessionId, configuration, name, cols, rows }),
  /** Opens the session's worktree (the main checkout for the PM session) in Explorer. */
  openSessionFolder: (sessionId: string) => invoke<void>("open_session_folder", { sessionId }),
  /** Opens the session's scratchpad (`.claude/scratchpad/` in its worktree) in Explorer. */
  openScratchpad: (sessionId: string) => invoke<void>("open_scratchpad", { sessionId }),

  /** The Claude settings files that apply to the session, and whether each exists. */
  listSettingsFiles: (sessionId: string) =>
    invoke<SettingsFile[]>("list_settings_files", { sessionId }),

  /** Opens a settings file in the default editor. */
  openSettingsFile: (sessionId: string, kind: SettingsKind) =>
    invoke<void>("open_settings_file", { sessionId, kind }),

  /** Creates the worktree's `.claude/settings.local.json`, kept out of git. */
  createLocalSettings: (sessionId: string) =>
    invoke<SettingsFile>("create_local_settings", { sessionId }),

  /** Open attention items across all sessions, most urgent first. */
  listAttention: () => invoke<AttentionItem[]>("list_attention"),

  /** Runs the session's agent interactively in a terminal. */
  openTerminal: (sessionId: string, cols: number, rows: number) =>
    invoke<void>("open_terminal", { sessionId, cols, rows }),

  writeTerminal: (sessionId: string, data: string) =>
    invoke<void>("write_terminal", { sessionId, data }),

  resizeTerminal: (sessionId: string, cols: number, rows: number) =>
    invoke<void>("resize_terminal", { sessionId, cols, rows }),

  /** Reviews and replies waiting to be typed into the session's terminal, and why. */
  terminalOutbox: (sessionId: string) => invoke<Outbox | null>("terminal_outbox", { sessionId }),

  /** Pastes a waiting message into the terminal's input box without sending it. */
  putInTerminalInput: (sessionId: string, id: string) =>
    invoke<void>("put_in_terminal_input", { sessionId, id }),
  sendTerminalOutboxAnyway: (sessionId: string) => invoke<void>("send_terminal_outbox_anyway", { sessionId }),

  /** Ends the terminal's agent process; `terminal-exited` follows. */
  closeTerminal: (sessionId: string) => invoke<void>("close_terminal", { sessionId }),
  /** Ends the terminal's agent process and resolves once it has, so it can start again. */
  endTerminal: (sessionId: string) => invoke<void>("end_terminal", { sessionId }),

  /** The planning skills feature sessions load, and whether each is edited. */
  listPlanningSkills: () => invoke<PlanningSkill[]>("list_planning_skills"),
  /** A planning skill's text (null if deleted) and the app's default for it. */
  readPlanningSkill: (path: string) => invoke<PlanningSkillText>("read_planning_skill", { path }),
  savePlanningSkill: (path: string, text: string) =>
    invoke<void>("save_planning_skill", { path, text }),
  resetPlanningSkill: (path: string) => invoke<void>("reset_planning_skill", { path }),
  resetPlanningSkills: () => invoke<void>("reset_planning_skills"),
  /** Opens a planning skill in the user's default editor. */
  openPlanningSkill: (path: string) => invoke<void>("open_planning_skill", { path }),
};

/** Backend errors arrive as plain strings; anything else is stringified. */
export function errorMessage(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return String(e);
}
