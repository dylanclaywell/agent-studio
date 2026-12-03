import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../api", () => ({
  api: {
    sendMessage: vi.fn(),
    interruptSession: vi.fn(),
    stopSession: vi.fn(),
    respondPermission: vi.fn(),
    setPermissionMode: vi.fn(),
    listAttention: vi.fn(),
  },
  errorMessage: (e: unknown) => String(e),
}));

import { api } from "../api";
import { answerPermission, sendMessage, setMode, stop } from "./actions";
import { applyEvent, emptyChat, type ChatItem } from "./chat";
import { composerControls, isSendKey } from "./composer";
import { chatFor } from "./store";
import type { AttentionItem, PermissionRequest } from "./events";

const mocked = vi.mocked(api);

function attentionItem(sessionId: string, request: PermissionRequest): AttentionItem {
  return {
    id: "item-1",
    sessionId,
    kind: "PERMISSION",
    priority: 1,
    summary: "Use Bash",
    payload: request,
    requestId: request.requestId,
    createdAt: "2026-01-01T00:00:00.000Z",
    resolvedAt: null,
  };
}
let n = 0;
const freshSession = () => `session-${++n}`;

beforeEach(() => vi.resetAllMocks());

describe("actions", () => {
  it("shows a sent message at once and calls the backend", async () => {
    const id = freshSession();
    mocked.sendMessage.mockResolvedValue(undefined);
    await sendMessage(id, "hello", true);
    expect(mocked.sendMessage).toHaveBeenCalledWith(id, "hello", true);
    expect(chatFor(id).items.map((i) => i.kind)).toEqual(["user"]);
    expect(chatFor(id).pendingTurns).toBe(1);
  });

  it("reports a failed send in the chat and doesn't count it as pending", async () => {
    const id = freshSession();
    mocked.sendMessage.mockRejectedValue("could not find the Claude Code CLI");
    await sendMessage(id, "hello", false);
    const items = chatFor(id).items;
    expect(items[1]).toMatchObject({ kind: "notice", level: "error" });
    expect((items[1] as Extract<ChatItem, { kind: "notice" }>).text).toContain("could not find");
    expect(chatFor(id).pendingTurns).toBe(0);
  });

  it("marks a permission answered, and restores the card if the answer fails", async () => {
    const id = freshSession();
    const chat = chatFor(id);
    const request = {
      requestId: "r1",
      toolName: "Bash",
      displayName: null,
      input: {},
      description: null,
      permissionSuggestions: [],
      toolUseId: null,
    };
    applyEvent(chat, { name: "attention-changed", sessionId: id, item: attentionItem(id, request) });

    mocked.respondPermission.mockRejectedValueOnce("the session isn't running");
    await answerPermission(id, "item-1", "deny", "Denied", "no");
    expect(mocked.respondPermission).toHaveBeenCalledWith("item-1", "deny", "no", undefined);
    expect(chat.items[0]).toMatchObject({ kind: "permission", state: "pending", answer: null });
    expect(chat.items[1]).toMatchObject({ kind: "notice", level: "error" });

    mocked.respondPermission.mockResolvedValueOnce(undefined);
    await answerPermission(id, "item-1", "allowOnce", "Allowed once");
    expect(chat.items[0]).toMatchObject({ state: "answered", answer: "Allowed once" });
  });

  it("sends a question's answers with the item id", async () => {
    const id = freshSession();
    mocked.respondPermission.mockResolvedValueOnce(undefined);
    await answerPermission(id, "item-9", "answer", "Blue", undefined, { "Which color?": "Blue" });
    expect(mocked.respondPermission).toHaveBeenCalledWith("item-9", "answer", undefined, {
      "Which color?": "Blue",
    });
  });

  it("reports other failures as notices", async () => {
    const id = freshSession();
    mocked.stopSession.mockRejectedValue("lock poisoned");
    await stop(id);
    expect(chatFor(id).items[0]).toMatchObject({ kind: "notice", text: "lock poisoned" });
  });

  it("says whether a mode change was accepted", async () => {
    const id = freshSession();
    mocked.setPermissionMode.mockResolvedValueOnce(undefined);
    expect(await setMode(id, "auto")).toBe(true);
    mocked.setPermissionMode.mockRejectedValueOnce("unknown permission mode");
    expect(await setMode(id, "auto")).toBe(false);
    expect(chatFor(id).items).toHaveLength(1);
  });
});

describe("composer controls", () => {
  it("offers plan mode and nothing else before a process starts", () => {
    const c = composerControls(emptyChat());
    expect(c).toMatchObject({ showPlanOption: true, canInterrupt: false, canStop: false });
    expect(c.canSend("  ")).toBe(false);
    expect(c.canSend("go")).toBe(true);
  });

  it("allows interrupt only while a turn is pending, and stop while alive", () => {
    const chat = emptyChat();
    applyEvent(chat, { name: "session-info", sessionId: "s", info: {} });
    expect(composerControls(chat)).toMatchObject({
      showPlanOption: false,
      canInterrupt: false,
      canStop: true,
    });
    chat.pendingTurns = 1;
    expect(composerControls(chat).canInterrupt).toBe(true);
    applyEvent(chat, { name: "session-exited", sessionId: "s", error: null });
    expect(composerControls(chat)).toMatchObject({ showPlanOption: true, canStop: false, canInterrupt: false });
  });

  it("notices a pending permission request", () => {
    const chat = emptyChat();
    applyEvent(chat, {
      name: "attention-changed",
      sessionId: "s",
      item: attentionItem("s", {
        requestId: "r",
        toolName: "Bash",
        displayName: null,
        input: {},
        description: null,
        permissionSuggestions: [],
        toolUseId: null,
      }),
    });
    expect(composerControls(chat).waitingOnYou).toBe(true);
  });

  it("sends on Enter but not Shift+Enter or IME composition", () => {
    expect(isSendKey({ key: "Enter", shiftKey: false, isComposing: false })).toBe(true);
    expect(isSendKey({ key: "Enter", shiftKey: true, isComposing: false })).toBe(false);
    expect(isSendKey({ key: "Enter", shiftKey: false, isComposing: true })).toBe(false);
    expect(isSendKey({ key: "a", shiftKey: false, isComposing: false })).toBe(false);
  });
});
