// Mirrors of the Rust structs returned by Tauri commands (serde camelCase).

/** Working modes as the CLI reports them. "default" is the CLI's manual mode. */
export type PermissionMode = "auto" | "default" | "acceptEdits" | "dontAsk" | "bypassPermissions";

export const WORKING_MODES: { value: PermissionMode; label: string }[] = [
  { value: "auto", label: "Auto" },
  { value: "default", label: "Manual (ask for each action)" },
  { value: "acceptEdits", label: "Accept edits" },
  { value: "dontAsk", label: "Don't ask (deny unapproved)" },
  { value: "bypassPermissions", label: "Bypass permissions" },
];

export function modeLabel(mode: string): string {
  return WORKING_MODES.find((m) => m.value === mode)?.label ?? mode;
}

export type SessionStatus =
  | "PROVISIONING"
  | "PLANNING"
  | "RUNNING"
  | "AWAITING_USER"
  | "NEEDS_REVIEW"
  | "IDLE"
  | "IN_TERMINAL"
  | "MERGED"
  | "ERROR";

export interface Repository {
  id: string;
  path: string;
  name: string;
  defaultBase: string;
  worktreeRoot: string | null;
  defaultPermissionMode: PermissionMode | null;
  /** The Claude config folder for this repository's agents, over the app-wide one. */
  claudeConfigDir: string | null;
  createdAt: string;
}

/** What a folder picked to add as a repository holds (see `git::FolderState`). */
export interface FolderState {
  /** The repository's top level, or the folder itself when it isn't in one. */
  path: string;
  kind: "ready" | "noCommits" | "notGit";
  /** Top-level entries other than `.git`, sorted. */
  entries: string[];
}

export interface Session {
  id: string;
  repoId: string;
  title: string;
  branchName: string;
  baseBranch: string;
  worktreePath: string;
  claudeSessionId: string;
  status: SessionStatus;
  workingMode: PermissionMode;
  currentMode: string | null;
  copiedFiles: string[];
  assignedPort: number | null;
  createdAt: string;
  updatedAt: string;
  /** Total spent on this session's turns, in US dollars. */
  costUsd: number;
  /** The CLI has a conversation for this session, so the next start resumes it. */
  conversationStarted: boolean;
  /** A feature in its own worktree, or the repository's project manager in its main
   *  checkout (design doc §5.9), which is never removed, renamed or reviewed. */
  kind: "feature" | "pm";
  /** The backlog task the session was started from. */
  taskId: number | null;
  /** What the agent was started with: the CLI's startup prompt on its first launch. */
  firstMessage: string | null;
}

/** A status as words: "NEEDS_REVIEW" shows as "needs review". */
export function statusWords(status: SessionStatus): string {
  return status.toLowerCase().replace(/_/g, " ");
}

/** What a session is called: its branch, or "Project manager". */
export function sessionName(s: Session): string {
  return s.kind === "pm" ? "Project manager" : s.branchName;
}

export interface WorktreePlan {
  branchName: string;
  baseBranch: string;
  worktreePath: string;
  copyFiles: string[];
}

/** A markdown plan in a worktree's `.claude/specs/` (src-tauri/src/specs.rs). */
export interface SpecFile {
  name: string;
  /** Milliseconds since the Unix epoch. */
  modifiedMs: number;
  size: number;
}

/** How far a session is through the slices of its newest spec (specs.rs). */
export interface SliceProgress {
  /** Slice headings with a checkbox, checked or not. */
  total: number;
  /** The checked ones, wherever they are. */
  done: number;
  /** The first unchecked slice, numbered from 1 by its place; null when all are checked. */
  current: { number: number; title: string } | null;
}

/** A Claude settings file that applies to a session (settings.rs). */
export type SettingsKind = "user" | "project" | "local" | "mcp";

export interface SettingsFile {
  kind: SettingsKind;
  path: string;
  exists: boolean;
}

/** A session's change set against the merge base with its base branch (review.rs). */
export interface ChangeSet {
  baseBranch: string;
  /** Where the session branched from the base branch. */
  mergeBase: string;
  /** The commit the diff's left side is read from. */
  from: string;
  /** The commit its right side is read from; null for the worktree. */
  to: string | null;
  files: ChangedFile[];
}

/** Which part of a session's changes the review shows. */
export type ReviewRange =
  | { kind: "all" }
  | { kind: "uncommitted" }
  | { kind: "commit"; sha: string };

/** A commit on the session's branch, since the merge base. */
export interface BranchCommit {
  sha: string;
  shortSha: string;
  subject: string;
  /** Author date, ISO 8601. */
  date: string;
}

export type ChangeStatus = "added" | "modified" | "deleted" | "renamed" | "conflicted";

export interface ChangedFile {
  /** Repo-relative, forward slashes. */
  path: string;
  oldPath: string | null;
  status: ChangeStatus;
  untracked: boolean;
  binary: boolean;
  additions: number | null;
  deletions: number | null;
}

/** Both sides of one changed file; text sides are null when absent or not shown. */
export interface FileDiff {
  path: string;
  oldPath: string | null;
  original: string | null;
  modified: string | null;
  binary: boolean;
  tooLarge: boolean;
}

/** Which side of a diff: the merge base, or the worktree. */
export type CommentSide = "original" | "modified";

/** A review comment on a line range of one side of a file's diff (comments.rs). */
export interface ReviewComment {
  id: string;
  sessionId: string;
  reviewId: string | null;
  filePath: string;
  side: CommentSide;
  /** 1-based, inclusive; where the lines are now, unless `outdated`. */
  startLine: number;
  endLine: number;
  codeSnippet: string;
  contextBefore: string;
  contextAfter: string;
  anchorRef: string;
  body: string;
  status: "draft" | "submitted" | "addressed" | "resolved" | "outdated";
  createdAt: string;
  /** Its ID in the submitted review's message (C1, C2, ...); null for drafts. */
  label: string | null;
  /** The conversation after the comment: the agent's replies and your answers. */
  thread: ThreadMessage[];
  /** A turn that was asked about it ended without replying in its thread. */
  missedReply: boolean;
  /** Its code isn't in the file any more, so it isn't shown on a line. */
  outdated: boolean;
  /**
   * The commit (and path there) whose text it was written on, when it was written while
   * viewing part of the changes; null for the default text.
   */
  textRef: { commit: string; path: string } | null;
  /** Where its lines are in the diff of the range being viewed; null if they aren't in it. */
  viewLines: [number, number] | null;
}

/** One message in a review comment's thread (comments.rs). */
export interface ThreadMessage {
  author: "user" | "agent";
  body: string;
  createdAt: string;
}

/** A submitted review (reviews.rs). */
export interface Review {
  id: string;
  sessionId: string;
  summary: string | null;
  /** An approval rather than a review; ones from before this was recorded are false. */
  approval: boolean;
  /** In label order (C1 first). */
  commentIds: string[];
  submittedAt: string;
}

export interface SubmittedReview {
  review: Review;
  /** The message as sent. */
  text: string;
}

export interface ThreadReplySent {
  /** The comment, with the reply in its thread. */
  comment: ReviewComment;
  /** The message as sent. */
  text: string;
}

export interface NewComment {
  filePath: string;
  side: CommentSide;
  startLine: number;
  endLine: number;
  body: string;
}

/** A repository's backlog, as drbacklog reports it (design doc §5.8). */
export interface BacklogData {
  /** The backlog file's absolute path. */
  file: string;
  title: string;
  /** In the file's order. */
  tasks: BacklogTask[];
  epics: BacklogEpic[];
}

export type TaskStatus = "TODO" | "DONE" | "CLOSED";
export type TaskPriority = "HIGH" | "MEDIUM" | "LOW";

/** A proposed branch name and first message for a feature session from a backlog task. */
/** A feature session the project manager proposed (src-tauri/src/staged.rs): no worktree
 *  or agent until the user creates the session from it. */
export interface StagedSession {
  id: string;
  repoId: string;
  taskId: number | null;
  title: string;
  branchName: string;
  firstMessage: string;
  createdAt: string;
}

export interface FeatureDraft {
  branchName: string;
  firstMessage: string;
  /** Why Claude's draft isn't used, when this was filled from the task instead. */
  fallbackReason: string | null;
}

export interface BacklogTask {
  id: number;
  title: string;
  description: string;
  status: TaskStatus;
  /** `YYYY-MM-DD`; empty when the file has none. */
  created: string;
  resolution: string | null;
  /** None when nobody has triaged the task. */
  priority: TaskPriority | null;
  epicId: number | null;
}

export interface BacklogEpic {
  id: number;
  title: string;
  description: string;
}

/** What loading a backlog found: the backlog, or no file drbacklog will pick. */
export type Backlog =
  | { kind: "loaded"; data: BacklogData }
  | {
      kind: "unresolved";
      /** drbacklog's explanation, written for an agent. */
      message: string;
      /** The file drbacklog resolved to (missing), or null when several were found. */
      active: string | null;
      /** Backlog files found that have tasks. */
      candidates: string[];
    };

/** An installed font family (fonts.rs). */
export interface FontFamily {
  name: string;
  /** Whether Windows marks the family as monospaced. Some coding fonts aren't marked. */
  monospace: boolean;
}

/** One of a repository's dev commands, started by the Run button in its own Windows
 *  Terminal tab. */
/** Where one of a session's run commands stands (backlog #27). */
export interface RunState {
  /** The name of the run configuration it was started from. */
  configuration: string;
  name: string;
  /** `stopped`: by the user (Stop, Restart, removing the session); `exited`: on its own. */
  status: "running" | "stopped" | "exited";
  /** The exit code, once it has exited on its own. */
  code: number | null;
}

export interface RunCommand {
  /** The tab's title, e.g. "API". */
  name: string;
  /** Relative to the worktree root, e.g. "src/Server"; empty for the root. */
  folder: string;
  /** Run in PowerShell, e.g. "dotnet watch run". */
  command: string;
}

/** A named set of run commands, started together (backlog #45). */
export interface RunConfiguration {
  /** Unique within the repository, ignoring case, e.g. "Dev". */
  name: string;
  /** What Run starts; exactly one of a repository's configurations. */
  isDefault: boolean;
  commands: RunCommand[];
}

/** A planning skill file's state: see plugin.rs's FileState. */
export type PlanningSkillState = "default" | "edited" | "editedNewerDefault" | "deleted";

export interface PlanningSkill {
  /** The file's path in the plugin folder, what the other calls take. */
  path: string;
  /** As in `agent-studio:<name>`. */
  name: string;
  state: PlanningSkillState;
}

export interface PlanningSkillText {
  /** What's on disk; null if the user deleted the file. */
  text: string | null;
  defaultText: string;
}
