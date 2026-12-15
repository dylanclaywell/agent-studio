// The intake form's logic (design doc §5.8).
import type { BacklogTask, FeatureDraft, StagedSession } from "./types";

/** The form's title: the backlog task or staged session it starts, or a blank new feature. */
export function formTitle(task?: BacklogTask | null, staged?: StagedSession | null): string {
  const work = task ? { id: task.id, title: task.title } : staged && { id: staged.taskId, title: staged.title };
  if (!work) return "New feature";
  return work.id === null ? `Start: ${work.title}` : `Start task #${work.id}: ${work.title}`;
}

/** What to tell the user about a draft that came from the template, not Claude. */
export function draftNote(draft: FeatureDraft): string | null {
  return draft.fallbackReason ? `Filled from the task: Claude couldn't draft it (${draft.fallbackReason}).` : null;
}

/**
 * The planning skill's command. A new feature's first message starts with it, so the
 * session plans before it builds; a backlog task's draft adds the task number.
 */
export const PLAN_COMMAND = "/agent-studio:plan";

/** The first message a new feature without a backlog task starts with, to finish typing. */
export const BLANK_FIRST_MESSAGE = `${PLAN_COMMAND} `;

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
 * does, only Esc and Cancel close the form. The pre-filled plan command alone isn't work.
 */
export function holdsWork(f: FormWork): boolean {
  const message = f.firstMessage.trim();
  return (
    f.drafting ||
    f.branchName.trim() !== "" ||
    (message !== "" && message !== PLAN_COMMAND) ||
    f.baseBranch.trim() !== f.defaultBase
  );
}
