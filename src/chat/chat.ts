// Turns a session's event stream into the items the chat panel shows. Pure functions
// over plain objects, so they can be tested without the app.
//
// Streamed deltas build the live text and tool rows. The complete `assistant` messages
// that follow each block are only used for what streaming doesn't give (a tool's final
// input), so text never appears twice. Events from subagents (`parentToolUseId` set)
// are skipped for now; the subagent's tool row shows its final result.

import type { ContentBlock, PermissionRequest, SessionEvent, StreamEvent, SystemInit } from "./events";

export type ChatItem =
  | { kind: "user"; id: string; text: string }
  | { kind: "text"; id: string; text: string; streaming: boolean }
  | {
      kind: "tool";
      id: string;
      name: string;
      /** The parsed input once known; until then, the JSON streamed so far. */
      input: unknown;
      partialInput: string;
      state: "running" | "done" | "error";
      result: unknown;
    }
  | {
      /** A permission request or a question; `id` is its attention item's id. */
      kind: "permission";
      id: string;
      request: PermissionRequest;
      state: "pending" | "answered";
      answer: string | null;
    }
  | { kind: "notice"; id: string; level: "info" | "error"; text: string };

export interface ChatState {
  items: ChatItem[];
  status: string | null;
  mode: string | null;
  /** Cost of the turns seen in this view, in US dollars. */
  costUsd: number;
  model: string | null;
  cliVersion: string | null;
  /** The latest init event: what the running agent has loaded (Info tab). */
  init: SystemInit | null;
  /** The agent is thinking (a thinking block is open). */
  thinking: boolean;
  /** Item ids of the open stream blocks in the current message, by block index. */
  openBlocks: Record<number, string>;
  /** The current turn was interrupted, so its error ending needs no extra notice. */
  interrupted: boolean;
  /** A CLI process is running for this session (it may be idle). */
  alive: boolean;
  /** Messages sent whose turn hasn't ended yet (the backend queues extras). */
  pendingTurns: number;
  nextId: number;
}

export function emptyChat(): ChatState {
  return {
    items: [],
    status: null,
    mode: null,
    costUsd: 0,
    model: null,
    cliVersion: null,
    init: null,
    thinking: false,
    openBlocks: {},
    interrupted: false,
    alive: false,
    pendingTurns: 0,
    nextId: 0,
  };
}

function newId(state: ChatState, prefix: string): string {
  state.nextId += 1;
  return `${prefix}-${state.nextId}`;
}

function push(state: ChatState, item: ChatItem) {
  state.items.push(item);
}

function find<K extends ChatItem["kind"]>(
  state: ChatState,
  kind: K,
  id: string,
): Extract<ChatItem, { kind: K }> | undefined {
  return state.items.find((i) => i.kind === kind && i.id === id) as
    | Extract<ChatItem, { kind: K }>
    | undefined;
}

export function notice(state: ChatState, level: "info" | "error", text: string) {
  push(state, { kind: "notice", id: newId(state, "notice"), level, text });
}

/** Records a message the user sent. The CLI doesn't echo user messages back. */
export function addUserMessage(state: ChatState, text: string) {
  push(state, { kind: "user", id: newId(state, "user"), text });
  state.pendingTurns += 1;
}

/** Marks a permission card as answered locally, before the backend confirms. */
export function markAnswered(state: ChatState, itemId: string, answer: string) {
  const item = find(state, "permission", itemId);
  if (item) {
    item.state = "answered";
    item.answer = answer;
  }
}

/** Applies one event. Mutates and returns `state`. */
export function applyEvent(state: ChatState, ev: SessionEvent): ChatState {
  switch (ev.name) {
    case "session-stream": {
      const e = ev.event;
      if (e.type === "systemInit") {
        state.model = e.model;
        state.cliVersion = e.claudeCodeVersion;
        state.init = e;
        if (e.permissionMode) state.mode = e.permissionMode;
      } else if (e.type === "stream") {
        if (e.parentToolUseId === null) applyStream(state, e.event);
      } else if (e.type === "assistant") {
        if (e.parentToolUseId === null) e.content.forEach((b) => applyAssistantBlock(state, b));
      } else if (e.type === "user") {
        if (e.parentToolUseId === null) e.content.forEach((b) => applyUserBlock(state, b));
      }
      break;
    }
    case "session-turn": {
      state.costUsd += ev.costUsd;
      finishOpenItems(state);
      const r = ev.result;
      if (r.subtype !== "success" && !state.interrupted) {
        const detail = r.errors.length ? `: ${r.errors.join("; ")}` : "";
        notice(state, "error", `The turn ended with an error (${r.subtype})${detail}`);
      }
      state.interrupted = false;
      state.pendingTurns = Math.max(0, state.pendingTurns - 1);
      break;
    }
    case "session-status":
      state.status = ev.status;
      break;
    case "session-mode":
      state.mode = ev.mode;
      break;
    case "attention-changed": {
      // Permissions and questions are cards in the chat; errors and review-ready
      // items are already shown there as notices and turn endings.
      const item = ev.item;
      if (item.kind !== "PERMISSION" && item.kind !== "QUESTION") break;
      const card = find(state, "permission", item.id);
      if (item.resolvedAt === null) {
        if (!card) {
          push(state, {
            kind: "permission",
            id: item.id,
            request: item.payload as PermissionRequest,
            state: "pending",
            answer: null,
          });
        }
      } else if (card && card.state === "pending") {
        // Resolved without an answer from this view, e.g. the process stopped.
        card.state = "answered";
      }
      break;
    }
    case "session-problem":
      notice(state, "error", ev.message);
      break;
    case "session-exited":
      finishOpenItems(state);
      state.alive = false;
      state.pendingTurns = 0;
      if (ev.error) notice(state, "error", ev.error);
      else notice(state, "info", "Agent stopped.");
      break;
    case "session-info":
      // Sent once a process has started and finished its handshake.
      state.alive = true;
      break;
  }
  return state;
}

function applyStream(state: ChatState, s: StreamEvent) {
  switch (s.type) {
    case "messageStart":
      state.openBlocks = {};
      break;
    case "textStart": {
      const id = newId(state, "text");
      state.openBlocks[s.index] = id;
      push(state, { kind: "text", id, text: "", streaming: true });
      break;
    }
    case "textDelta": {
      const item = find(state, "text", state.openBlocks[s.index] ?? "");
      if (item) item.text += s.text;
      break;
    }
    case "thinkingStart":
      state.thinking = true;
      break;
    case "toolUseStart":
      state.openBlocks[s.index] = s.id;
      push(state, {
        kind: "tool",
        id: s.id,
        name: s.name,
        input: null,
        partialInput: "",
        state: "running",
        result: null,
      });
      break;
    case "inputJsonDelta": {
      const item = find(state, "tool", state.openBlocks[s.index] ?? "");
      if (item) item.partialInput += s.partialJson;
      break;
    }
    case "blockStop": {
      state.thinking = false;
      const id = state.openBlocks[s.index];
      const text = find(state, "text", id ?? "");
      if (text) text.streaming = false;
      const tool = find(state, "tool", id ?? "");
      if (tool && tool.input === null && tool.partialInput) {
        try {
          tool.input = JSON.parse(tool.partialInput);
        } catch {
          // The complete assistant message supplies it instead.
        }
      }
      delete state.openBlocks[s.index];
      break;
    }
    case "messageStop":
      state.thinking = false;
      state.openBlocks = {};
      break;
    default:
      break;
  }
}

function applyAssistantBlock(state: ChatState, b: ContentBlock) {
  if (b.type === "toolUse") {
    const tool = find(state, "tool", b.id);
    if (tool) {
      tool.input = b.input;
    } else {
      // Streaming was missed (or is off): show the tool from the complete message.
      push(state, {
        kind: "tool",
        id: b.id,
        name: b.name,
        input: b.input,
        partialInput: "",
        state: "running",
        result: null,
      });
    }
  } else if (b.type === "text" && Object.keys(state.openBlocks).length === 0) {
    // Text outside a streamed message; streamed text is already shown.
    const last = state.items[state.items.length - 1];
    if (!(last?.kind === "text" && last.text === b.text)) {
      push(state, { kind: "text", id: newId(state, "text"), text: b.text, streaming: false });
    }
  }
}

function applyUserBlock(state: ChatState, b: ContentBlock) {
  if (b.type === "toolResult") {
    const tool = find(state, "tool", b.toolUseId);
    if (tool) {
      tool.result = b.content;
      tool.state = b.isError ? "error" : "done";
    }
  } else if (b.type === "text" && b.text.startsWith("[Request interrupted")) {
    state.interrupted = true;
    notice(state, "info", "Interrupted.");
  }
}

/** Ends anything still marked as in progress (a turn ended or the process exited). */
function finishOpenItems(state: ChatState) {
  state.thinking = false;
  state.openBlocks = {};
  for (const item of state.items) {
    if (item.kind === "text") item.streaming = false;
    if (item.kind === "tool" && item.state === "running") item.state = "done";
  }
}

/** A one-line summary of a tool call for its collapsed row. */
export function toolSummary(name: string, input: unknown): string {
  const i = (input ?? {}) as Record<string, unknown>;
  const str = (k: string) => (typeof i[k] === "string" ? (i[k] as string) : null);
  const first =
    str("command") ??
    str("file_path") ??
    str("path") ??
    str("pattern") ??
    str("url") ??
    str("query") ??
    str("description") ??
    str("prompt");
  const line = (first ?? "").split("\n")[0];
  return line.length > 120 ? `${line.slice(0, 117)}...` : line || name;
}
