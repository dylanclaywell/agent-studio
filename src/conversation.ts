/**
 * The review screen's Conversation view (backlog #29): a session's reviews and comment
 * threads in one place, like a pull request's Conversation tab.
 */
import type { Review, ReviewComment } from "./types";

/** A submitted review or approval, and the threads of the comments it carried. */
export interface ConversationEntry {
  review: Review;
  /** In label order (C1 first). */
  threads: ReviewComment[];
}

export interface Conversation {
  /** Oldest first. */
  entries: ConversationEntry[];
  /** Not sent yet, outdated ones included; by file, then line. */
  drafts: ReviewComment[];
}

/** Groups a session's comments under the reviews that sent them; drafts come last. */
export function conversation(reviews: Review[], comments: ReviewComment[]): Conversation {
  const byId = new Map(comments.map((c) => [c.id, c]));
  const entries = [...reviews]
    .sort((a, b) => a.submittedAt.localeCompare(b.submittedAt))
    .map((review) => ({
      review,
      threads: review.commentIds.flatMap((id) => byId.get(id) ?? []),
    }));
  const drafts = comments
    .filter((c) => c.status === "draft")
    .sort((a, b) => a.filePath.localeCompare(b.filePath) || a.startLine - b.startLine);
  return { entries, drafts };
}
