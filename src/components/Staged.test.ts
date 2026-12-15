// @vitest-environment happy-dom
// A staged session's card and the form it opens.
import { createApp, h, type Component } from "vue";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Repository, StagedSession } from "../types";

const api = {
  draftFeature: vi.fn(),
  defaultWorkingMode: vi.fn(),
  previewWorktree: vi.fn(),
  createSession: vi.fn(),
  dismissStaged: vi.fn(),
};
vi.mock("../api", () => ({ api, errorMessage: (e: unknown) => String(e) }));
vi.mock("@tauri-apps/plugin-opener", () => ({ revealItemInDir: vi.fn() }));

const { default: NewFeatureDialog } = await import("./NewFeatureDialog.vue");
const { default: Dashboard } = await import("./Dashboard.vue");

const repo = (id: string): Repository => ({
  id,
  path: `C:\\${id}`,
  name: id,
  defaultBase: "main",
  worktreeRoot: null,
  defaultPermissionMode: null,
  claudeConfigDir: null,
  createdAt: "",
});
const staged: StagedSession = {
  id: "s1",
  repoId: "two",
  taskId: 7,
  title: "Dark mode",
  branchName: "feat/7-dark-mode",
  firstMessage: "/agent-studio:plan #7\n\nBegin with style.css.",
  createdAt: "",
};

let unmount: (() => void) | null = null;
function mount(component: Component, props: Record<string, unknown>) {
  const host = document.createElement("div");
  document.body.append(host);
  const app = createApp({ render: () => h(component, props) });
  app.mount(host);
  unmount = () => {
    app.unmount();
    host.remove();
  };
  return host;
}
const button = (host: HTMLElement, text: string) =>
  [...host.querySelectorAll("button")].find((b) => b.textContent?.trim().includes(text))!;

beforeEach(() => {
  vi.resetAllMocks();
  api.defaultWorkingMode.mockResolvedValue("default");
  api.previewWorktree.mockResolvedValue({ branchName: "b", baseBranch: "main", worktreePath: "C:\\w", copyFiles: [] });
});
afterEach(() => {
  unmount?.();
  unmount = null;
});

describe("the form for a staged session", () => {
  it("starts with what the project manager wrote, without drafting, and creates from it", async () => {
    const onCreated = vi.fn();
    api.createSession.mockResolvedValue({ id: "new" });
    const host = mount(NewFeatureDialog, { repos: [repo("one"), repo("two")], initialRepoId: null, staged, onCreated });
    expect(host.querySelector("input")!.value).toBe(staged.branchName);
    expect(host.querySelector("textarea")!.value).toBe(staged.firstMessage);

    // The preview runs without anything being typed, which is what allows creating.
    await vi.waitFor(() => expect(button(host, "Create and start").disabled).toBe(false));
    host.querySelector("form")!.dispatchEvent(new Event("submit", { cancelable: true }));
    await vi.waitFor(() => expect(onCreated).toHaveBeenCalledWith({ id: "new" }));
    expect(api.createSession).toHaveBeenCalledWith(
      "two", staged.branchName, "main", "default", 7, staged.firstMessage, "s1",
    );
    expect(api.draftFeature).not.toHaveBeenCalled();
  });
});

describe("staged cards on the dashboard", () => {
  const show = (props: Record<string, unknown>) =>
    mount(Dashboard, { sessions: [], repos: [repo("two")], showRepo: false, items: [], staged: [staged], ...props });

  it("shows without any sessions, and opens on click", () => {
    const onOpenStaged = vi.fn();
    const host = show({ onOpenStaged });
    expect(host.textContent).toContain("Dark mode");
    expect(host.textContent).toContain("#7");
    expect(host.textContent).not.toContain("No sessions yet");
    button(host, staged.branchName).click();
    expect(onOpenStaged).toHaveBeenCalledWith(staged);
  });

  it("dismisses without opening, and says when that fails", async () => {
    const onOpenStaged = vi.fn();
    api.dismissStaged.mockRejectedValue("locked");
    const host = show({ onOpenStaged });
    button(host, "Dismiss").click();
    await vi.waitFor(() => expect(host.textContent).toContain("locked"));
    expect(api.dismissStaged).toHaveBeenCalledWith("s1");
    expect(onOpenStaged).not.toHaveBeenCalled();
  });
});
