// Which composer controls are available, from the chat state.

import type { ChatState } from "./chat";

export interface ComposerControls {
  /** Messages can always be sent: they start the agent, or queue behind the turn. */
  canSend: (text: string) => boolean;
  /** Plan mode is chosen when a process starts, so it's only offered then. */
  showPlanOption: boolean;
  canInterrupt: boolean;
  canStop: boolean;
  /** Something is waiting on the user. */
  waitingOnYou: boolean;
}

export function composerControls(chat: ChatState): ComposerControls {
  return {
    canSend: (text) => text.trim().length > 0,
    showPlanOption: !chat.alive && chat.pendingTurns === 0,
    canInterrupt: chat.alive && chat.pendingTurns > 0,
    canStop: chat.alive,
    waitingOnYou: chat.items.some((i) => i.kind === "permission" && i.state === "pending"),
  };
}

/** Enter sends; Shift+Enter (and Enter while composing with an IME) adds a line. */
export function isSendKey(e: { key: string; shiftKey: boolean; isComposing: boolean }): boolean {
  return e.key === "Enter" && !e.shiftKey && !e.isComposing;
}
