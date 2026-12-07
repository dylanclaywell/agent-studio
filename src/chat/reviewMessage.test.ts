import { describe, expect, it } from "vitest";
import { parseReviewMessage, parseThreadReply } from "./reviewMessage";

// As reviews.rs builds it (its tests check the same shape).
const MESSAGE = `[CODE REVIEW from Agent Studio]
Reviewing the working tree of branch feat against main (merge base 1a2b3c4d).
Overall: Nearly there.

[C1] a.txt, line 2 (original)
    two
Comment: was fine

[C2] a.txt, lines 3–4 (modified)
    TWO
    Comment: this line is code, not the comment
Comment: lowercase

please

[C3] b.txt, line 2 (modified)
    more
Comment: why?

(original) means the lines are in the base branch's version of the file, before your changes; (modified) means the file as it is now.

Address each comment. If a comment asks a question, answer it without changing
code; change code only where a comment asks for a change.

End your reply with this block, one line per comment, starting with its ID,
saying what you changed or why you didn't:
[REVIEW REPLY]
C1: ...
[/REVIEW REPLY]
Write anything else before the block.
`;

describe("parseReviewMessage", () => {
  it("reads the summary and each comment", () => {
    expect(parseReviewMessage(MESSAGE)).toEqual({
      summary: "Nearly there.",
      comments: [
        { label: "C1", location: "a.txt, line 2 (original)", body: "was fine" },
        { label: "C2", location: "a.txt, lines 3–4 (modified)", body: "lowercase\n\nplease" },
        { label: "C3", location: "b.txt, line 2 (modified)", body: "why?" },
      ],
    });
  });

  it("reads a review without a summary, in the first format too", () => {
    const old = "[CODE REVIEW]\n\n[C1] x.ts, line 1 (modified)\n    x\nComment: hi\n\nAddress each comment. When done, reply";
    expect(parseReviewMessage(old)).toEqual({
      summary: null,
      comments: [{ label: "C1", location: "x.ts, line 1 (modified)", body: "hi" }],
    });
  });

  it("ignores ordinary messages", () => {
    expect(parseReviewMessage("Please look at [C1] again")).toBeNull();
    expect(parseReviewMessage("")).toBeNull();
  });
});

// As reviews.rs `thread_prompt` builds it (its tests check the same shape).
const THREAD = `[REVIEW THREAD from Agent Studio]
More on review comment C2: a.txt, line 3 (modified)
    three
Comment: three?
Reviewer: Why three?
You: Because
it counts.
Reviewer, now: OK, and four?

Is that one needed too?

Answer in the review thread, not the chat: put your whole answer in this block,
even if it's a question back to the reviewer, who reads and answers it in the
thread. Change code only if the reviewer asks for a change.
[REVIEW REPLY]
C2: ...
[/REVIEW REPLY]
`;

describe("parseThreadReply", () => {
  it("reads which comment it's about and the new reply", () => {
    expect(parseThreadReply(THREAD)).toEqual({
      label: "C2",
      location: "a.txt, line 3 (modified)",
      body: "OK, and four?\n\nIs that one needed too?",
    });
  });

  it("ignores reviews and ordinary messages", () => {
    expect(parseThreadReply(MESSAGE)).toBeNull();
    expect(parseThreadReply("Reviewer, now: hi")).toBeNull();
  });
});
