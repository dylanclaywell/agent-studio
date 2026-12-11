import { describe, expect, it } from "vitest";
import { canSendAnyway, describeOutbox } from "./outbox";

describe("canSendAnyway", () => {
  it("is offered only for a message held because the input looks unsent", () => {
    const waiting = [{ id: "r", kind: "review" as const }];
    expect(canSendAnyway({ waiting, hold: "typing" })).toBe(true);
    expect(canSendAnyway({ waiting, hold: "busy" })).toBe(false);
    expect(canSendAnyway({ waiting, hold: "starting" })).toBe(false);
    expect(canSendAnyway({ waiting, hold: "sending" })).toBe(false);
    expect(canSendAnyway({ waiting: [], hold: "typing" })).toBe(false);
    expect(canSendAnyway(undefined)).toBe(false);
  });
});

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
    expect(describeOutbox({ waiting: [{ id: "n", kind: "note" }], hold: "blocked" })).toBe(
      "A note from the app is held while the terminal is in another session's conversation.",
    );
  });
});
