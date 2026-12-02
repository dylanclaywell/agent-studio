// Mirrors of the session events the backend emits (src-tauri/src/sessions.rs) and the
// CLI events inside them (src-tauri/src/protocol.rs, serialized with camelCase fields).
// The Rust test `protocol::frontend_shape` pins these shapes.

export type StreamEvent =
  | { type: "messageStart"; messageId: string | null }
  | { type: "textStart"; index: number }
  | { type: "thinkingStart"; index: number }
  | { type: "toolUseStart"; index: number; id: string; name: string }
  | { type: "textDelta"; index: number; text: string }
  | { type: "thinkingDelta"; index: number; thinking: string }
  | { type: "inputJsonDelta"; index: number; partialJson: string }
  | { type: "blockStop"; index: number }
  | { type: "messageStop" }
  | { type: "other"; kind: string };

export type ContentBlock =
  | { type: "text"; text: string }
  | { type: "thinking"; thinking: string }
  | { type: "toolUse"; id: string; name: string; input: unknown }
  | { type: "toolResult"; toolUseId: string; content: unknown; isError: boolean }
  | { type: "other"; kind: string };

export interface PermissionRequest {
  requestId: string;
  toolName: string;
  displayName: string | null;
  input: unknown;
  description: string | null;
  permissionSuggestions: unknown[];
  toolUseId: string | null;
}

export interface TurnResult {
  subtype: string;
  isError: boolean;
  result: string | null;
  errors: string[];
  totalCostUsd: number | null;
  permissionDenials: { toolName: string; toolUseId: string | null; toolInput: unknown }[];
  sessionId: string | null;
}

export interface SystemInit {
  sessionId: string;
  cwd: string | null;
  model: string | null;
  permissionMode: string | null;
  claudeCodeVersion: string | null;
  tools: string[];
}

/** The CLI events the backend forwards in `session-stream`. */
export type CliEvent =
  | ({ type: "systemInit" } & SystemInit)
  | { type: "stream"; parentToolUseId: string | null; event: StreamEvent }
  | { type: "assistant"; parentToolUseId: string | null; content: ContentBlock[] }
  | { type: "user"; parentToolUseId: string | null; content: ContentBlock[] }
  | { type: "unknown"; kind: string }
  | { type: "malformed"; error: string };

/** Every session event, keyed by its Tauri event name. */
export type SessionEvent =
  | { name: "session-stream"; sessionId: string; event: CliEvent }
  | { name: "session-turn"; sessionId: string; result: TurnResult; costUsd: number }
  | { name: "session-status"; sessionId: string; status: string }
  | { name: "session-mode"; sessionId: string; mode: string }
  | { name: "session-permission"; sessionId: string; state: "pending"; request: PermissionRequest }
  | { name: "session-permission"; sessionId: string; state: "resolved"; requestId: string }
  | { name: "session-problem"; sessionId: string; message: string }
  | { name: "session-exited"; sessionId: string; error: string | null }
  | { name: "session-info"; sessionId: string; info: Record<string, unknown> };

export const SESSION_EVENT_NAMES = [
  "session-stream",
  "session-turn",
  "session-status",
  "session-mode",
  "session-permission",
  "session-problem",
  "session-exited",
  "session-info",
] as const;
