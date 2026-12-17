// Where the user is in each session's review and what they're writing in it, kept while
// the review is closed so that reopening it returns there. In memory only: a restart
// starts every review afresh.

import { reactive } from "vue";
import type { LineRange } from "./review";
import type { CommentSide, ReviewComment, ReviewRange } from "./types";

/** Text being written. Saving can finish after the review is closed, so its state is here too. */
interface Writing {
  body: string;
  error: string | null;
  busy: boolean;
}

/** The comment being written or edited in the diff, shown under its lines. */
export interface Composer extends Writing {
  /** Replying in a sent comment's thread, rather than writing or editing a draft. */
  reply: boolean;
  comment: ReviewComment | null;
  filePath: string;
  side: CommentSide;
  range: LineRange;
}

/** Replying in a thread of the Conversation view, or editing a draft there. */
export interface ThreadComposer extends Writing {
  /** The comment replied to or edited. */
  id: string;
  mode: "reply" | "edit";
}

/** The open submit panel; its `body` is the overall message. */
export interface Submit extends Writing {
  /** Approving rather than asking for changes. */
  approve: boolean;
}

export interface ReviewPlace {
  /** Files: the changed files and their diffs. Conversation: every review and thread. */
  view: "files" | "conversation";
  /** The open file's path. */
  selected: string | null;
  /** The part of the changes the user picked, or null for the default. */
  picked: ReviewRange | null;
  /** The part shown: the one picked, or what the default came to. */
  range: ReviewRange;
  composer: Composer | null;
  /** Comments still being written when their file left the changes shown. */
  setAside: Composer[];
  threadComposer: ThreadComposer | null;
  submit: Submit | null;
}

const places = new Map<string, ReviewPlace>();

/** The session's place, which the review screen reads and changes directly. */
export function reviewPlace(sessionId: string): ReviewPlace {
  let place = places.get(sessionId);
  if (!place) {
    place = reactive<ReviewPlace>({
      view: "files",
      selected: null,
      picked: null,
      range: { kind: "all" },
      composer: null,
      setAside: [],
      threadComposer: null,
      submit: null,
    });
    places.set(sessionId, place);
  }
  return place;
}

/** Forgets a removed session's place. */
export function dropReviewPlace(sessionId: string) {
  places.delete(sessionId);
}
