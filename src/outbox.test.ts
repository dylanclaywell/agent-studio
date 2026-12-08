import { describe, expect, it } from "vitest";
import { describeOutbox } from "./outbox";

describe("describeOutbox", () => {
  it("is silent when nothing waits", () => {
    expect(describeOutbox(undefined)).toBeNull();
    expect(describeOutbox({ waiting: [], hold: null })).toBeNull();
  });

  it("says what waits and why", () => {
    expect(describeOutbox({ waiting: [{ id: "r", kind: "review" }], hold: "busy" })).toBe(
      "Your review will go into the terminal when the agent finishes its turn.",
    );
    expect(describeOutbox({ waiting: [{ id: "a", kind: "approval" }], hold: "busy" })).toBe(
      "Your approval will go into the terminal when the agent finishes its turn.",
    );
    expect(
      describeOutbox({
        waiting: [
          { id: "a", kind: "reply" },
          { id: "b", kind: "review" },
        ],
        hold: "typing",
      }),
    ).toBe(
      "Your reply (and 1 more) is waiting because you have unsent text in the terminal; send or clear it.",
    );
  });
});
