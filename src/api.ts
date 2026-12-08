// Typed wrappers around the backend's Tauri commands. Tauri maps these camelCase
// argument names to the snake_case parameters of the Rust functions.
import { invoke } from "@tauri-apps/api/core";
import type {
  ChangeSet,
  FileDiff,
  NewComment,
  PermissionMode,
  Repository,
  ReviewComment,
  SubmittedReview,
  ThreadReplySent,
  Session,
  SettingsFile,
  SettingsKind,
  SpecFile,
  WorktreePlan,
} from "./types";
import type { AttentionItem } from "./chat/events";
import type { HistoryEvent } from "./chat/history";
import type { Outbox } from "./outbox";

export const api = {
  addRepository: (path: string) => invoke<Repository>("add_repository", { path }),

  listRepositories: () => invoke<Repository[]>("list_repositories"),

  previewWorktree: (repoId: string, branchName: string, baseBranch?: string) =>
    invoke<WorktreePlan>("preview_worktree", { repoId, branchName, baseBranch }),

  createSession: (
    repoId: string,
    branchName: string,
    baseBranch?: string,
    workingMode?: PermissionMode,
  ) => invoke<Session>("create_session", { repoId, branchName, baseBranch, workingMode }),

  listSessions: (repoId?: string) => invoke<Session[]>("list_sessions", { repoId }),

  removeSession: (sessionId: string, force: boolean, deleteBranch: boolean) =>
    invoke<void>("remove_session", { sessionId, force, deleteBranch }),

  defaultWorkingMode: (repoId?: string) =>
    invoke<PermissionMode>("default_working_mode", { repoId }),

  /** Starts the agent if needed; `plan` starts a new process in plan mode. */
  sendMessage: (sessionId: string, text: string, plan: boolean) =>
    invoke<void>("send_message", { sessionId, text, plan }),

  interruptSession: (sessionId: string) => invoke<void>("interrupt_session", { sessionId }),

  stopSession: (sessionId: string) => invoke<void>("stop_session", { sessionId }),

  /** Answers the request behind an attention item; `answers` is for questions. */
  respondPermission: (
    itemId: string,
    decision: PermissionDecision,
    message?: string,
    answers?: Record<string, string>,
  ) => invoke<void>("respond_permission", { itemId, decision, message, answers }),

  /** Spec files in the session's worktree (`.claude/specs/`), newest first. */
  listSpecs: (sessionId: string) => invoke<SpecFile[]>("list_specs", { sessionId }),

  readSpec: (sessionId: string, name: string) => invoke<string>("read_spec", { sessionId, name }),

  /** The session's changes against the merge base with its base branch. */
  listChanges: (sessionId: string) => invoke<ChangeSet>("list_changes", { sessionId }),

  /** Both sides of one changed file. */
  fileDiff: (sessionId: string, path: string) => invoke<FileDiff>("file_diff", { sessionId, path }),

  /** A session's review comments, by file and line. */
  listComments: (sessionId: string) => invoke<ReviewComment[]>("list_comments", { sessionId }),

  /** Saves a draft comment; the backend records the lines and context it's on. */
  addComment: (sessionId: string, comment: NewComment) =>
    invoke<ReviewComment>("add_comment", { sessionId, comment }),

  editComment: (id: string, body: string) => invoke<ReviewComment>("edit_comment", { id, body }),

  deleteComment: (id: string) => invoke<void>("delete_comment", { id }),
  resolveComment: (id: string) => invoke<ReviewComment>("resolve_comment", { id }),
  /** Sends an answer in a sent comment's thread to the agent on its own. */
  replyToComment: (sessionId: string, commentId: string, body: string) =>
    invoke<ThreadReplySent>("reply_to_comment", { sessionId, commentId, body }),
  /** Sends the drafts as one review message; returns the review and the message. */
  submitReview: (sessionId: string, summary: string | null) =>
    invoke<SubmittedReview>("submit_review", { sessionId, summary }),

  /** The Claude settings files that apply to the session, and whether each exists. */
  listSettingsFiles: (sessionId: string) =>
    invoke<SettingsFile[]>("list_settings_files", { sessionId }),

  /** Opens a settings file in the default editor. */
  openSettingsFile: (sessionId: string, kind: SettingsKind) =>
    invoke<void>("open_settings_file", { sessionId, kind }),

  /** Creates the worktree's `.claude/settings.local.json`, kept out of git. */
  createLocalSettings: (sessionId: string) =>
    invoke<SettingsFile>("create_local_settings", { sessionId }),

  /** The newest saved chat history row; rows up to it are earlier conversation. */
  chatHistoryCutoff: () => invoke<number>("chat_history_cutoff"),

  /** A session's saved chat events up to `upTo`, oldest first. */
  chatHistory: (sessionId: string, upTo: number) =>
    invoke<HistoryEvent[]>("chat_history", { sessionId, upTo }),

  /** Open attention items across all sessions, most urgent first. */
  listAttention: () => invoke<AttentionItem[]>("list_attention"),

  setPermissionMode: (sessionId: string, mode: PermissionMode) =>
    invoke<void>("set_permission_mode", { sessionId, mode }),

  /** Runs the session's agent interactively in a terminal (stopping its headless process). */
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

  /** Ends the terminal's agent process; `terminal-exited` follows. */
  closeTerminal: (sessionId: string) => invoke<void>("close_terminal", { sessionId }),
};

export type PermissionDecision = "allowOnce" | "allowForSession" | "deny" | "answer";

/** Backend errors arrive as plain strings; anything else is stringified. */
export function errorMessage(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return String(e);
}
