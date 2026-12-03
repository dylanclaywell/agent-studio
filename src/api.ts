// Typed wrappers around the backend's Tauri commands. Tauri maps these camelCase
// argument names to the snake_case parameters of the Rust functions.
import { invoke } from "@tauri-apps/api/core";
import type { PermissionMode, Repository, Session, WorktreePlan } from "./types";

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

  respondPermission: (
    sessionId: string,
    requestId: string,
    decision: PermissionDecision,
    message?: string,
  ) => invoke<void>("respond_permission", { sessionId, requestId, decision, message }),

  setPermissionMode: (sessionId: string, mode: PermissionMode) =>
    invoke<void>("set_permission_mode", { sessionId, mode }),
};

export type PermissionDecision = "allowOnce" | "allowForSession" | "deny";

/** Backend errors arrive as plain strings; anything else is stringified. */
export function errorMessage(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return String(e);
}
