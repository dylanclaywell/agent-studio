// @vitest-environment happy-dom
// The sidebar's search: typing lists matches, the keys pick one, Esc clears.
import { createApp, h, nextTick, type App as VueApp } from "vue";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { Repository, Session } from "../types";
import SessionSearch from "./SessionSearch.vue";

const repos = [{ id: "r1", name: "agent-studio", path: "C:/a" }] as Repository[];
const sessions = [
  { id: "a", repoId: "r1", kind: "feature", title: "", branchName: "feat/theming", taskId: 51, updatedAt: "2" },
  { id: "b", repoId: "r1", kind: "feature", title: "", branchName: "feat/themes-docs", taskId: null, updatedAt: "1" },
  { id: "c", repoId: "r1", kind: "feature", title: "", branchName: "fix/merge", taskId: null, updatedAt: "3" },
] as Session[];

let app: VueApp;
let root: HTMLElement;
let opened: string[];

const input = () => root.querySelector("input")!;
const options = () => [...root.querySelectorAll('[role="option"]')];
async function type(text: string) {
  input().focus();
  input().value = text;
  input().dispatchEvent(new Event("input"));
  await nextTick();
}
async function key(k: string) {
  input().dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true }));
  await nextTick();
}

beforeEach(() => {
  opened = [];
  root = document.body.appendChild(document.createElement("div"));
  app = createApp({
    render: () => h(SessionSearch, { sessions, repos, onOpen: (s: Session) => opened.push(s.id) }),
  });
  app.mount(root);
});
afterEach(() => {
  app.unmount();
  root.remove();
});

describe("SessionSearch", () => {
  it("lists nothing until something is typed", async () => {
    input().focus();
    await nextTick();
    expect(root.querySelector('[role="listbox"]')).toBeNull();
  });

  it("lists the matching sessions, with their repository and task", async () => {
    await type("them");
    const lines = (o: Element) => [...o.children].map((c) => c.textContent?.replace(/\s+/g, " ").trim());
    expect(options().map(lines)).toEqual([
      ["feat/theming", "agent-studio · #51"],
      ["feat/themes-docs", "agent-studio"],
    ]);
  });

  it("opens the first match on Enter, and clears the search", async () => {
    await type("them");
    await key("Enter");
    expect(opened).toEqual(["a"]);
    expect(input().value).toBe("");
  });

  it("moves through the matches with the arrow keys, wrapping round", async () => {
    await type("them");
    await key("ArrowDown");
    expect(options()[1].getAttribute("aria-selected")).toBe("true");
    await key("ArrowDown");
    expect(options()[0].getAttribute("aria-selected")).toBe("true");
    await key("ArrowUp");
    await key("Enter");
    expect(opened).toEqual(["b"]);
  });

  it("opens a match that is clicked", async () => {
    await type("merge");
    (options()[0] as HTMLElement).click();
    expect(opened).toEqual(["c"]);
  });

  it("says when nothing matches, and opens nothing on Enter", async () => {
    await type("nothing here");
    expect(root.textContent).toContain("No sessions match.");
    await key("Enter");
    expect(opened).toEqual([]);
  });

  it("clears on Esc", async () => {
    await type("them");
    await key("Escape");
    expect(input().value).toBe("");
    expect(root.querySelector('[role="listbox"]')).toBeNull();
  });
});
