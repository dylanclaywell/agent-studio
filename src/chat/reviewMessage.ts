// A review submitted from the review view (reviews.rs builds the message) is shown in the
// chat as one compact entry rather than the raw message. This reads the message back.

export interface ReviewMessageComment {
  /** C1, C2, ... */
  label: string;
  /** "src/a.ts, lines 3–5 (modified)" */
  location: string;
  body: string;
}

export interface ReviewMessage {
  summary: string | null;
  comments: ReviewMessageComment[];
}

// The first header is the current one; the second, what the first reviews were sent with.
const HEADERS = ["[CODE REVIEW from Agent Studio]", "[CODE REVIEW]"];
const COMMENT = /^\[(C\d+)\] (.+)$/;
// Where the comments end: the note about sides, or the instructions.
const AFTER_COMMENTS = ["(original) means", "Address each comment."];

/** The review in a user message, or null if the message isn't one. */
export function parseReviewMessage(text: string): ReviewMessage | null {
  const lines = text.split("\n");
  if (!HEADERS.includes(lines[0]?.trim() ?? "")) return null;

  let summary: string | null = null;
  const comments: ReviewMessageComment[] = [];
  let current: (ReviewMessageComment & { inBody: boolean; bodyLines: string[] }) | null = null;
  const finish = () => {
    if (!current) return;
    while (current.bodyLines.length && !current.bodyLines[current.bodyLines.length - 1].trim()) {
      current.bodyLines.pop();
    }
    comments.push({ label: current.label, location: current.location, body: current.bodyLines.join("\n") });
    current = null;
  };

  for (const line of lines.slice(1)) {
    const start = COMMENT.exec(line);
    if (start) {
      finish();
      current = { label: start[1], location: start[2], body: "", inBody: false, bodyLines: [] };
    } else if (AFTER_COMMENTS.some((a) => line.startsWith(a))) {
      finish();
      break;
    } else if (current) {
      // The quoted code comes first, then "Comment: " and the text, which may run on.
      if (current.inBody) current.bodyLines.push(line);
      else if (line.startsWith("Comment: ")) {
        current.inBody = true;
        current.bodyLines.push(line.slice("Comment: ".length));
      }
    } else if (line.startsWith("Overall: ") && summary === null) {
      summary = line.slice("Overall: ".length).trim() || null;
    }
  }
  finish();
  return { summary, comments };
}
