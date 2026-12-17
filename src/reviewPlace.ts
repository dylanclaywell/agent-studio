// Where the user is in each session's review, kept while the review is closed so that
// reopening it returns there. In memory only: a restart starts every review afresh.

import { reactive } from "vue";
import type { ReviewRange } from "./types";

export interface ReviewPlace {
  /** Files: the changed files and their diffs. Conversation: every review and thread. */
  view: "files" | "conversation";
  /** The open file's path. */
  selected: string | null;
  /** The part of the changes the user picked, or null for the default. */
  picked: ReviewRange | null;
  /** The part shown: the one picked, or what the default came to. */
  range: ReviewRange;
}

const places = new Map<string, ReviewPlace>();

/** The session's place, which the review screen reads and changes directly. */
export function reviewPlace(sessionId: string): ReviewPlace {
  let place = places.get(sessionId);
  if (!place) {
    place = reactive<ReviewPlace>({ view: "files", selected: null, picked: null, range: { kind: "all" } });
    places.set(sessionId, place);
  }
  return place;
}

/** Forgets a removed session's place. */
export function dropReviewPlace(sessionId: string) {
  places.delete(sessionId);
}
