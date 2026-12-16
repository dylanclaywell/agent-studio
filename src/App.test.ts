// @vitest-environment happy-dom
// What a notification click does to the app, with work open in it.
import { createApp, defineComponent, h, nextTick, type App as VueApp } from "vue";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { NotificationTarget } from "./notificationTarget";

const repos = [
  { id: "r1", name: "one", path: "C:/one" },
  { id: "r2", name: "two", path: "C:/two" },
];
const sessions = [
  { id: "a", repoId: "r1", kind: "feature", branchName: "feat/a", createdAt: "1" },
  { id: "b", repoId: "r2", kind: "feature", branchName: "feat/b", createdAt: "2" },
];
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
const { writing } = vi.hoisted(() => ({ writing: { value: false } }));
function stub(name: string, prop?: "session" | "repo") {
  return {
    default: defineComponent({
      props: ["session", "repo"],
      setup(props, { expose }) {
        expose({ writing: writing.value });
        return () => h("div", { class: "stub" }, prop ? `${name} ${props[prop].id}` : name);
      },
    }),
  };
}
vi.mock("./components/ReviewView.vue", () => stub("review", "session"));
vi.mock("./components/TerminalView.vue", () => stub("terminal", "session"));
vi.mock("./components/RunCommandsDialog.vue", () => stub("run commands", "repo"));
vi.mock("./components/RepoSettingsDialog.vue", () => stub("repo settings", "repo"));
vi.mock("./components/BacklogView.vue", () => stub("backlog", "repo"));
vi.mock("./components/Dashboard.vue", () => stub("dashboard"));
vi.mock("./components/RepoRuns.vue", () => stub("runs"));
vi.mock("./components/UpdateBanner.vue", () => stub("updates"));
vi.mock("./components/SettingsDialog.vue", () => stub("settings"));
vi.mock("./components/NewFeatureDialog.vue", () => stub("new feature"));

const { default: App } = await import("./App.vue");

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
  writing.value = false;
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

  it("leaves a review with unsaved text open", async () => {
    writing.value = true;
    await click({ view: "review", sessionId: "a" });
    await click({ view: "terminal", sessionId: "b" });
    expect(shown()).toContain("review a");
  });

  it.each(["Run commands", "Repo settings"])("leaves %s on the repository it was opened for", async (dialog) => {
    await click({ view: "repository", repoId: "r1" });
    await press(dialog);
    await click({ view: "terminal", sessionId: "b" });
    expect(shown()).toEqual(expect.arrayContaining(["terminal b", `${dialog.toLowerCase()} r1`]));
  });
});
