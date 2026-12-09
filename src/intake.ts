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

export interface FormWork {
  /** Claude is drafting the branch name and first message. */
  drafting: boolean;
  branchName: string;
  firstMessage: string;
  baseBranch: string;
  /** The repository's default base, which the form starts with. */
  defaultBase: string;
}

/**
 * Whether the form holds work a stray backdrop click would throw away: anything typed, or
 * Claude's draft (which costs tokens to redo), including one still being drafted. While it
 * does, only Esc and Cancel close the form.
 */
export function holdsWork(f: FormWork): boolean {
  return (
    f.drafting ||
    f.branchName.trim() !== "" ||
    f.firstMessage.trim() !== "" ||
    f.baseBranch.trim() !== f.defaultBase
  );
}
