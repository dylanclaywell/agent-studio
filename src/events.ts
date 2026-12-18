// Mirrors of the session events the backend emits for the dashboard and review view
// (src-tauri/src/sessions.rs, serialized with camelCase fields).

export interface PermissionRequest {
  requestId: string;
  toolName: string;
  displayName: string | null;
  input: unknown;
  description: string | null;
  permissionSuggestions: unknown[];
  toolUseId: string | null;
}

export type AttentionKind = "PERMISSION" | "QUESTION" | "ERROR" | "FOREIGN_CONVERSATION" | "REVIEW_READY";

/** Something waiting on the user (src-tauri/src/attention.rs). */
export interface AttentionItem {
  id: string;
  sessionId: string;
  kind: AttentionKind;
  /** Lower is more urgent. */
  priority: number;
  summary: string;
  /** For PERMISSION and QUESTION, the request. */
  payload: unknown;
  requestId: string | null;
  createdAt: string;
  resolvedAt: string | null;
}

/** The session events the app listens to, keyed by their Tauri event name. */
export type SessionEvent =
  | { name: "session-status"; sessionId: string; status: string }
  | { name: "session-mode"; sessionId: string; mode: string }
  /** A turn ended; replies to review comments are saved before it's sent. */
  | { name: "session-turn"; sessionId: string }
  /** The agent answered review comments with its reply tool; they're saved before it's sent. */
  | { name: "review-reply"; sessionId: string }
  /** The session's branch was renamed (its title follows if it was the branch name). */
  | { name: "session-branch"; sessionId: string; branchName: string; title: string }
  | { name: "attention-changed"; sessionId: string; item: AttentionItem };

export const SESSION_EVENT_NAMES = [
  "session-status",
  "session-mode",
  "session-turn",
  "review-reply",
  "session-branch",
  "attention-changed",
] as const;
