// @vitest-environment happy-dom
// A session's card: what it says, and the Open terminal button on what waits on the user.
import { createApp, h, nextTick } from "vue";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Session } from "../types";
import type { AttentionItem } from "../events";

vi.mock("../api", () => ({ api: { specProgress: vi.fn().mockResolvedValue(null) } }));
vi.mock("@tauri-apps/plugin-opener", () => ({ revealItemInDir: vi.fn() }));
const { default: SessionRow } = await import("./SessionRow.vue");

const session = {
  id: "a",
  repoId: "r1",
  kind: "feature",
  branchName: "feat/theming",
  baseBranch: "main",
  worktreePath: "C:/w",
  status: "AWAITING_USER",
  workingMode: "default",
  copiedFiles: [],
  taskId: 51,
} as unknown as Session;

const item = (kind: AttentionItem["kind"], id = kind): AttentionItem =>
  ({ id, sessionId: "a", kind, summary: `${kind} summary`, priority: 0 }) as unknown as AttentionItem;

let unmount: (() => void) | null = null;
function mount(items: AttentionItem[], s: Session = session) {
  const events: string[] = [];
  const host = document.body.appendChild(document.createElement("ul"));
  const app = createApp({
    render: () =>
      h(SessionRow, {
        session: s,
        repoName: null,
        items,
        onOpen: () => events.push("open"),
        onReview: () => events.push("review"),
      }),
  });
  app.mount(host);
  unmount = () => {
    app.unmount();
    host.remove();
  };
  return { host, events };
}
const buttons = (host: HTMLElement, text: string) =>
  [...host.querySelectorAll("button")].filter((b) => b.textContent?.trim() === text);

afterEach(() => {
  unmount?.();
  unmount = null;
});

describe("SessionRow", () => {
  it("shows its status in words", async () => {
    const { host } = mount([]);
    await nextTick();
    expect(host.textContent).toContain("awaiting user");
    expect(host.textContent).not.toContain("AWAITING_USER");
  });

  it("colours the status: running blue, idle neutral, and a waiting item over either", () => {
    const tone = (host: HTMLElement) => host.querySelector<HTMLElement>(".pill")!.style.getPropertyValue("--tone");
    const running = mount([], { ...session, status: "RUNNING" });
    expect(tone(running.host)).toBe("var(--color-run)");
    unmount!();
    const idle = mount([], { ...session, status: "IDLE" });
    expect(tone(idle.host)).toBe("");
    unmount!();
    const waiting = mount([item("PERMISSION")], { ...session, status: "RUNNING" });
    expect(tone(waiting.host)).toBe("var(--color-warn)");
  });

  it("offers Open terminal on a permission or question, which opens the agent", () => {
    const { host, events } = mount([item("PERMISSION"), item("QUESTION")]);
    const open = buttons(host, "Open terminal");
    expect(open).toHaveLength(2);
    open[1].click();
    expect(events).toEqual(["open"]);
  });

  it("leaves Ready to the card's Review button, which it highlights", () => {
    const { host, events } = mount([item("REVIEW_READY")]);
    expect(buttons(host, "Open terminal")).toHaveLength(0);
    const review = buttons(host, "Review")[0];
    expect(review.classList).toContain("btn-primary");
    review.click();
    expect(events).toEqual(["review"]);
  });

  it("keeps the icon buttons' names for screen readers", () => {
    const { host } = mount([]);
    expect(buttons(host, "Show folder")).toHaveLength(1);
    expect(buttons(host, "Remove")).toHaveLength(1);
  });
});
