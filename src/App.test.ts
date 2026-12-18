// @vitest-environment happy-dom
// Which screen the app shows: each repository's own, and what a notification click opens.
import { createApp, defineComponent, h, nextTick, type App as VueApp } from "vue";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { NotificationTarget } from "./notificationTarget";

const repos = [
  { id: "r1", name: "one", path: "C:/one" },
  { id: "r2", name: "two", path: "C:/two" },
];
const allSessions = [
  { id: "a", repoId: "r1", kind: "feature", branchName: "feat/a", createdAt: "1" },
  { id: "b", repoId: "r2", kind: "feature", branchName: "feat/b", createdAt: "2" },
];
let sessions = allSessions;
const api: Record<string, unknown> = {
  listRepositories: async () => repos,
  listSessions: async () => sessions,
  listStaged: async () => [],
  listAttention: async () => [],
};
vi.mock("./api", () => ({ api, errorMessage: (e: unknown) => String(e) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
const handlers = new Map<string, (e: { payload: unknown }) => void>();
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, fn: (e: { payload: unknown }) => void) => {
    handlers.set(name, fn);
    return () => {};
  },
}));

// Each view shows as its name and what it was given; the sidebar and dialogs not tested
// here show nothing.
function stub(name: string, prop?: "session" | "repo", events: string[] = []) {
  return {
    default: defineComponent({
      props: ["session", "repo"],
      emits: events,
      setup(props, { emit }) {
        return () => [
          h("div", { class: "stub" }, prop ? `${name} ${props[prop].id}` : name),
          ...events.map((e) => h("button", { onClick: () => emit(e) }, e)),
        ];
      },
    }),
  };
}
vi.mock("./components/ReviewView.vue", () => stub("review", "session", ["back", "terminal"]));
vi.mock("./components/TerminalView.vue", () => stub("terminal", "session", ["back", "review"]));
vi.mock("./components/RunCommandsDialog.vue", () => stub("run commands", "repo"));
vi.mock("./components/RepoSettingsDialog.vue", () => stub("repo settings", "repo"));
vi.mock("./components/BacklogView.vue", () => stub("backlog", "repo"));
vi.mock("./components/Dashboard.vue", () => stub("dashboard"));
vi.mock("./components/RepoRuns.vue", () => stub("runs"));
vi.mock("./components/UpdateBanner.vue", () => stub("updates"));
vi.mock("./components/SettingsDialog.vue", () => stub("settings"));
vi.mock("./components/NewFeatureDialog.vue", () => stub("new feature"));

const { default: App } = await import("./App.vue");
const { attention } = await import("./attention");

let app: VueApp;
let root: HTMLElement;
const shown = () => [...root.querySelectorAll(".stub")].map((e) => e.textContent);
async function click(target: NotificationTarget) {
  handlers.get("notification-opened")!({ payload: target });
  await nextTick();
}
async function press(label: string) {
  const button = [...root.querySelectorAll("button")].find((b) => b.textContent?.trim() === label);
  button!.click();
  await nextTick();
}

beforeEach(async () => {
  sessions = allSessions;
  handlers.clear();
  root = document.body.appendChild(document.createElement("div"));
  app = createApp(App);
  app.mount(root);
  await vi.waitFor(() => expect(shown()).toContain("dashboard"));
});
afterEach(() => {
  app.unmount();
  root.remove();
});

describe("each repository's screen", () => {
  /** Opens a session as its repository's screen, with that repository selected. */
  async function openIn(repo: string, view: "terminal" | "review", sessionId: string) {
    await press(repo);
    await click({ view, sessionId });
    expect(shown()).toContain(`${view} ${sessionId}`);
  }

  it.each(["terminal", "review"] as const)("comes back to its %s after a session is opened in another", async (view) => {
    await openIn("one", view, "a");
    await press("two");
    expect(shown()).toContain("dashboard");
    await openIn("two", "terminal", "b");
    await press("one");
    expect(shown()).toContain(`${view} a`);
    await press("two");
    expect(shown()).toContain("terminal b");
  });

  it("remembers the view the open session was switched to", async () => {
    await openIn("one", "terminal", "a");
    await press("review");
    await press("two");
    await press("one");
    expect(shown()).toContain("review a");
  });

  it("keeps the backlog to the repository it was chosen in", async () => {
    await press("one");
    await press("Backlog");
    await press("two");
    expect(shown()).toContain("dashboard");
    await press("one");
    expect(shown()).toContain("backlog r1");
  });

  it("goes back to the session list, and remembers that", async () => {
    await press("one");
    await press("Backlog");
    await openIn("one", "review", "a");
    await press("back");
    expect(shown()).toContain("dashboard");
    await press("two");
    await press("one");
    expect(shown()).toContain("dashboard");
  });

  it("shows the session list when the session has been removed", async () => {
    await openIn("one", "review", "a");
    sessions = allSessions.filter((s) => s.id !== "a");
    await press("two");
    await press("one");
    await vi.waitFor(() => expect(shown()).not.toContain("review a"));
    expect(root.querySelector("h1")!.textContent).toContain("one");
  });

  it("remembers what a notification opened in another repository", async () => {
    await press("one");
    await click({ view: "review", sessionId: "b" });
    await press("one");
    expect(shown()).toContain("dashboard");
    await press("two");
    expect(shown()).toContain("review b");
  });

  it("gives all repositories a screen of their own", async () => {
    await click({ view: "terminal", sessionId: "a" });
    await press("one");
    expect(shown()).toContain("dashboard");
    await press("All repositories");
    expect(shown()).toContain("terminal a");
  });
});

describe("a notification click", () => {
  it("opens the session's view", async () => {
    await click({ view: "review", sessionId: "a" });
    expect(shown()).toContain("review a");
    await click({ view: "terminal", sessionId: "b" });
    expect(shown()).toContain("terminal b");
  });

  it("shows a staged session's dashboard over the backlog or an open session", async () => {
    await click({ view: "repository", repoId: "r1" });
    await press("Backlog");
    expect(shown()).toContain("backlog r1");
    await click({ view: "repository", repoId: "r2" });
    expect(shown()).toContain("dashboard");
    expect(root.querySelector("h1")!.textContent).toContain("two");
    await click({ view: "terminal", sessionId: "a" });
    expect(shown()).toContain("terminal a");
    await click({ view: "repository", repoId: "r2" });
    expect(shown()).toContain("dashboard");
  });

  it("leaves an open review, which keeps its unsaved text", async () => {
    await press("one");
    await click({ view: "review", sessionId: "a" });
    await click({ view: "terminal", sessionId: "b" });
    expect(shown()).toContain("terminal b");
    await press("one");
    expect(shown()).toContain("review a");
  });

  it.each(["Run commands", "Repo settings"])("leaves %s on the repository it was opened for", async (dialog) => {
    await click({ view: "repository", repoId: "r1" });
    await press(dialog);
    await click({ view: "terminal", sessionId: "b" });
    expect(shown()).toEqual(expect.arrayContaining(["terminal b", `${dialog.toLowerCase()} r1`]));
  });
});

describe("the session search", () => {
  const searchBox = () => root.querySelector<HTMLInputElement>('input[aria-label="Search sessions"]');
  function shortcut(target: EventTarget = document.body) {
    const e = new KeyboardEvent("keydown", { key: "K", ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true });
    target.dispatchEvent(e);
    return e;
  }

  it("is focused by Ctrl+Shift+K, which goes no further", async () => {
    let reached = false;
    const other = root.appendChild(document.createElement("textarea"));
    other.addEventListener("keydown", () => (reached = true));
    const e = shortcut(other);
    await nextTick();
    expect(document.activeElement).toBe(searchBox());
    expect(e.defaultPrevented).toBe(true);
    expect(reached).toBe(false);
  });

  it("shows the hidden sidebar to search", async () => {
    root.querySelector<HTMLButtonElement>('[title="Hide the sidebar"]')!.click();
    await nextTick();
    expect(searchBox()).toBeNull();
    shortcut();
    await vi.waitFor(() => expect(document.activeElement).toBe(searchBox()));
  });

  it("opens the picked session in its own repository", async () => {
    await press("one");
    const input = searchBox()!;
    input.focus();
    input.value = "feat/b";
    input.dispatchEvent(new Event("input"));
    await nextTick();
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await nextTick();
    expect(shown()).toContain("terminal b");
    await press("one");
    expect(shown()).toContain("dashboard");
    await press("two");
    expect(shown()).toContain("terminal b");
  });
});

describe("the repository page's header", () => {
  afterEach(() => attention.items.splice(0));

  it("keeps its buttons' names and what is waiting in words, whatever the width hides", async () => {
    await press("one");
    attention.items.push({ id: "i", sessionId: "a" } as (typeof attention.items)[number]);
    await nextTick();
    const header = root.querySelector("main header")!;
    expect([...header.querySelectorAll("button")].map((b) => b.textContent?.trim())).toEqual([
      "Sessions", "Backlog", "Run commands", "Repo settings", "Remove", "New feature",
    ]);
    const waiting = header.querySelector('[title*="waiting on you"]')!;
    expect(waiting.textContent?.trim()).toBe("1 waiting on you");
    expect(waiting.getAttribute("title")).toMatch(/^1 waiting on you:/);
  });

  it("gives the repository's full path in a tooltip", async () => {
    await press("one");
    expect(root.querySelector("main header p")!.getAttribute("title")).toBe("C:/one");
  });
});
