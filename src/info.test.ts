import { describe, expect, it } from "vitest";
import { canRestart, infoSections, mcpProblem, mcpServers, names } from "./info";
import { applyEvent, emptyChat } from "./chat/chat";
import type { SessionEvent } from "./chat/events";
import basic from "./chat/fixtures/basic.json";

describe("init lists", () => {
  it("takes names from strings and objects, skipping anything else", () => {
    expect(names(["a", { name: "b", path: "x" }, { nope: 1 }, 3, null])).toEqual(["a", "b"]);
    expect(names(undefined)).toEqual([]);
  });

  it("reads MCP servers and flags the ones that aren't connected", () => {
    const servers = mcpServers([
      { name: "db", status: "connected" },
      { name: "jira", status: "needs-auth" },
      "plain",
      { status: "failed" },
    ]);
    expect(servers).toEqual([
      { name: "db", status: "connected" },
      { name: "jira", status: "needs-auth" },
      { name: "plain", status: null },
    ]);
    expect(servers.map(mcpProblem)).toEqual([false, true, false]);
  });

  it("builds the sections from a recorded init event", () => {
    const chat = emptyChat();
    for (const ev of basic as SessionEvent[]) applyEvent(chat, ev);
    expect(chat.init).not.toBeNull();
    const sections = infoSections(chat.init);
    expect(sections.map((s) => s.title)).toEqual([
      "Skills",
      "Agents",
      "Slash commands",
      "Plugins",
      "Tools",
    ]);
    for (const s of sections) expect(s.items.length).toBeGreaterThan(0);
    expect(sections.find((s) => s.title === "Tools")!.items).toContain("Bash");
    expect(infoSections(null)).toEqual([]);
  });
});

describe("restart to apply", () => {
  it("is only offered while an idle process is running", () => {
    expect(canRestart({ alive: true, pendingTurns: 0 })).toBe(true);
    expect(canRestart({ alive: true, pendingTurns: 1 })).toBe(false);
    expect(canRestart({ alive: false, pendingTurns: 0 })).toBe(false);
  });
});
