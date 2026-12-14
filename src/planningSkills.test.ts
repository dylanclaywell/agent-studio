import { describe, expect, it } from "vitest";
import { comparison, differsFromDefault, isDirty, openDraft, stateLabel } from "./planningSkills";

describe("planning skills", () => {
  it("labels only skills that differ from their default", () => {
    expect(stateLabel("default")).toBe("");
    expect(stateLabel("edited")).toBe("Edited");
    expect(stateLabel("editedNewerDefault")).toContain("newer default");
    expect(stateLabel("deleted")).toBe("Deleted");
    expect(differsFromDefault("default")).toBe(false);
    expect(differsFromDefault("editedNewerDefault")).toBe(true);
  });

  it("edits the saved text and is dirty only once it changes", () => {
    const d = openDraft({ text: "mine", defaultText: "shipped" });
    expect(d.draft).toBe("mine");
    expect(isDirty(d)).toBe(false);
    d.draft = "mine, changed";
    expect(isDirty(d)).toBe(true);
    d.draft = "mine";
    expect(isDirty(d)).toBe(false);
  });

  it("starts a deleted skill from its default, with something to save", () => {
    const d = openDraft({ text: null, defaultText: "shipped" });
    expect(d.draft).toBe("shipped");
    expect(isDirty(d)).toBe(true);
  });

  it("compares the draft against the shipped default", () => {
    const d = openDraft({ text: "mine", defaultText: "shipped" });
    d.draft = "mine, unsaved";
    expect(comparison(d)).toEqual({ original: "shipped", modified: "mine, unsaved" });
  });
});
