import { describe, expect, it } from "vitest";
import { draftNote, startsOnCreate } from "./intake";

const draft = { branchName: "feat/12-export", firstMessage: "Start backlog task #12.", fallbackReason: null };

describe("draftNote", () => {
  it("explains a draft filled from the task", () => {
    expect(draftNote(draft)).toBeNull();
    expect(draftNote({ ...draft, fallbackReason: "Claude took too long to draft" })).toBe(
      "Filled from the task: Claude couldn't draft it (Claude took too long to draft).",
    );
  });
});

describe("startsOnCreate", () => {
  it("starts only with a first message", () => {
    expect(startsOnCreate("Do x")).toBe(true);
    expect(startsOnCreate("  \n")).toBe(false);
  });
});
