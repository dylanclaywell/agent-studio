import { describe, expect, it } from "vitest";
import { answerFor, buildAnswers, questionsOf, toggle, type Question, type Selection } from "./question";
import type { PermissionRequest } from "./events";

const request = (input: unknown): PermissionRequest => ({
  requestId: "r",
  toolName: "AskUserQuestion",
  displayName: null,
  input,
  description: null,
  permissionSuggestions: [],
  toolUseId: null,
});

const single: Question = {
  question: "Which color?",
  header: "Color",
  options: [
    { label: "Red", description: null },
    { label: "Blue", description: null },
  ],
  multiSelect: false,
};
const multi: Question = { ...single, question: "Which sizes?", multiSelect: true };
const sel = (chosen: string[] = [], other = ""): Selection => ({ chosen, other });

describe("agent questions", () => {
  it("reads questions defensively", () => {
    const qs = questionsOf(
      request({
        questions: [
          { question: "Which color?", header: "Color", options: [{ label: "Red", description: "warm" }, { nope: 1 }] },
          { header: "no question text" },
          { question: "Free text?", multiSelect: true },
        ],
      }),
    );
    expect(qs).toEqual([
      { question: "Which color?", header: "Color", options: [{ label: "Red", description: "warm" }], multiSelect: false },
      { question: "Free text?", header: null, options: [], multiSelect: true },
    ]);
    expect(questionsOf(request(null))).toEqual([]);
    expect(questionsOf(request({ questions: "?" }))).toEqual([]);
  });

  it("answers a single choice with the picked label, or the typed text instead", () => {
    expect(answerFor(single, sel())).toBeNull();
    expect(answerFor(single, sel(["Blue"]))).toBe("Blue");
    expect(answerFor(single, sel(["Blue"], "  teal "))).toBe("teal");
  });

  it("joins multiple choices and any typed text", () => {
    expect(answerFor(multi, sel(["Red", "Blue"], "Green"))).toBe("Red, Blue, Green");
    expect(answerFor(multi, sel([], " "))).toBeNull();
  });

  it("builds the answers map only when every question is answered", () => {
    expect(buildAnswers([single, multi], [sel(["Red"]), sel()])).toBeNull();
    expect(buildAnswers([single, multi], [sel(["Red"]), sel(["Blue"])])).toEqual({
      "Which color?": "Red",
      "Which sizes?": "Blue",
    });
    expect(buildAnswers([], [])).toBeNull();
  });

  it("picks one option for a single choice and toggles options for many", () => {
    const s = sel([], "typed");
    toggle(single, s, "Red");
    toggle(single, s, "Blue");
    expect(s).toEqual({ chosen: ["Blue"], other: "" });

    const m = sel();
    toggle(multi, m, "Red");
    toggle(multi, m, "Blue");
    toggle(multi, m, "Red");
    expect(m.chosen).toEqual(["Blue"]);
  });
});
