import { describe, expect, it } from "vitest";
import { BLANK_FIRST_MESSAGE, PLAN_COMMAND, draftNote, formTitle, holdsWork, startsOnCreate } from "./intake";

const draft = { branchName: "feat/12-export", firstMessage: "/agent-studio:plan #12", fallbackReason: null };

describe("draftNote", () => {
  it("explains a draft filled from the task", () => {
    expect(draftNote(draft)).toBeNull();
    expect(draftNote({ ...draft, fallbackReason: "Claude took too long to draft" })).toBe(
      "Filled from the task: Claude couldn't draft it (Claude took too long to draft).",
    );
  });
});

describe("formTitle", () => {
  const staged = { id: "s", repoId: "r", taskId: 7, title: "Dark mode", branchName: "b", firstMessage: "m", createdAt: "" };

  it("names the staged work, with its task number when it has one", () => {
    expect(formTitle()).toBe("New feature");
    expect(formTitle(null, staged)).toBe("Start task #7: Dark mode");
    expect(formTitle(null, { ...staged, taskId: null })).toBe("Start: Dark mode");
  });
});

describe("startsOnCreate", () => {
  it("starts only with a first message", () => {
    expect(startsOnCreate("Do x")).toBe(true);
    expect(startsOnCreate("  \n")).toBe(false);
  });
});

describe("holdsWork", () => {
  const empty = { drafting: false, branchName: "", firstMessage: "", baseBranch: "main", defaultBase: "main" };

  it("holds nothing while untouched", () => {
    expect(holdsWork(empty)).toBe(false);
    expect(holdsWork({ ...empty, branchName: "  ", firstMessage: "\n" })).toBe(false);
  });

  it("holds work once anything is typed", () => {
    expect(holdsWork({ ...empty, branchName: "feat/x" })).toBe(true);
    expect(holdsWork({ ...empty, firstMessage: "Do x" })).toBe(true);
    expect(holdsWork({ ...empty, baseBranch: "develop" })).toBe(true);
  });

  it("doesn't count the pre-filled plan command as work", () => {
    expect(BLANK_FIRST_MESSAGE.startsWith(PLAN_COMMAND)).toBe(true);
    expect(PLAN_COMMAND).toBe("/agent-studio:plan");
    expect(holdsWork({ ...empty, firstMessage: BLANK_FIRST_MESSAGE })).toBe(false);
    expect(holdsWork({ ...empty, firstMessage: `${BLANK_FIRST_MESSAGE}add dark mode` })).toBe(true);
  });

  it("holds Claude's draft, and one still being drafted", () => {
    expect(holdsWork({ ...empty, drafting: true })).toBe(true);
    expect(holdsWork({ ...empty, branchName: draft.branchName, firstMessage: draft.firstMessage })).toBe(true);
  });
});
