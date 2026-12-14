// Settings → Planning skills: the app's planning plugin, which feature sessions load. The
// user edits its skills here; edits apply to every repository, and an app update keeps
// them (see plugin.rs).

import type { PlanningSkillState, PlanningSkillText } from "./types";

/** How Settings describes a skill's state; empty for an untouched default. */
export function stateLabel(state: PlanningSkillState): string {
  switch (state) {
    case "default":
      return "";
    case "edited":
      return "Edited";
    case "editedNewerDefault":
      return "Edited · a newer default is available";
    case "deleted":
      return "Deleted";
  }
}

/** Whether a skill differs from its default, so Reset and Compare make sense. */
export function differsFromDefault(state: PlanningSkillState): boolean {
  return state !== "default";
}

/** An open editor: the text as saved on disk, and the user's draft of it. */
export interface Draft {
  /** What's on disk; null if the file was deleted. */
  saved: string | null;
  draft: string;
  defaultText: string;
}

/** Opens a skill for editing. A deleted skill starts from its default. */
export function openDraft(file: PlanningSkillText): Draft {
  return { saved: file.text, draft: file.text ?? file.defaultText, defaultText: file.defaultText };
}

/** Whether saving would change anything on disk. A deleted file always has something to save. */
export function isDirty(d: Draft): boolean {
  return d.saved === null || d.draft !== d.saved;
}

/** The two sides of "Compare with default": the user's draft against the shipped default. */
export function comparison(d: Draft): { original: string; modified: string } {
  return { original: d.defaultText, modified: d.draft };
}

export const RELOAD_NOTE =
  "Used by feature sessions in every repository. A session that's already open picks up an edit after you run /reload-plugins in it, or when it's restarted.";
