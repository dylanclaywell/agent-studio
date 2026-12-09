// The intake form's logic (design doc §5.8).
import type { FeatureDraft } from "./types";

/** What to tell the user about a draft that came from the template, not Claude. */
export function draftNote(draft: FeatureDraft): string | null {
  return draft.fallbackReason ? `Filled from the task: Claude couldn't draft it (${draft.fallbackReason}).` : null;
}

/** A session created with a first message starts at once, with that message. */
export function startsOnCreate(firstMessage: string): boolean {
  return firstMessage.trim() !== "";
}
