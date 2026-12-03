// What the chat UI does: each action updates the chat right away, then calls the
// backend, and reports a failure in the chat rather than losing it.

import { api, errorMessage, type PermissionDecision } from "../api";
import { addUserMessage, markAnswered, notice } from "./chat";
import { chatFor } from "./store";
import type { PermissionMode } from "../types";

export async function sendMessage(sessionId: string, text: string, plan: boolean) {
  const chat = chatFor(sessionId);
  addUserMessage(chat, text);
  try {
    await api.sendMessage(sessionId, text, plan);
  } catch (e) {
    chat.pendingTurns = Math.max(0, chat.pendingTurns - 1);
    notice(chat, "error", `Not sent: ${errorMessage(e)}`);
  }
}

export async function interrupt(sessionId: string) {
  await report(sessionId, () => api.interruptSession(sessionId));
}

export async function stop(sessionId: string) {
  await report(sessionId, () => api.stopSession(sessionId));
}

/**
 * Answers a permission or question card (`itemId` is its attention item). `label` is
 * what the card shows as the answer; `answers` is for questions.
 */
export async function answerPermission(
  sessionId: string,
  itemId: string,
  decision: PermissionDecision,
  label: string,
  message?: string,
  answers?: Record<string, string>,
) {
  const chat = chatFor(sessionId);
  markAnswered(chat, itemId, label);
  try {
    await api.respondPermission(itemId, decision, message, answers);
  } catch (e) {
    // Put the card back so it can be answered again.
    const card = chat.items.find((i) => i.kind === "permission" && i.id === itemId);
    if (card?.kind === "permission") {
      card.state = "pending";
      card.answer = null;
    }
    notice(chat, "error", `Answer not sent: ${errorMessage(e)}`);
  }
}

/** Returns false (after reporting it) if the backend refused the change. */
export async function setMode(sessionId: string, mode: PermissionMode): Promise<boolean> {
  return report(sessionId, () => api.setPermissionMode(sessionId, mode));
}

async function report(sessionId: string, call: () => Promise<void>): Promise<boolean> {
  try {
    await call();
    return true;
  } catch (e) {
    notice(chatFor(sessionId), "error", errorMessage(e));
    return false;
  }
}
