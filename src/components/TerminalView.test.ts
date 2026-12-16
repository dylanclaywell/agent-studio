// @vitest-environment happy-dom
import { createApp, h, type App } from "vue";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Session } from "../types";

const focus = vi.fn();
vi.mock("../terminals", () => ({
  running: new Set(["s"]),
  startTerminal: vi.fn(),
  sessionTerminal: () => ({
    term: { focus, open: vi.fn(), cols: 80, rows: 24 },
    fit: { fit: vi.fn() },
    element: document.createElement("div"),
    opened: true,
  }),
}));
vi.mock("../api", () => ({
  api: new Proxy({}, { get: () => async () => [] }),
  errorMessage: (e: unknown) => String(e),
}));
vi.mock("./OutboxBanner.vue", () => ({ default: { render: () => null } }));
vi.mock("./RunPanel.vue", () => ({ default: { render: () => null } }));

const { default: TerminalView } = await import("./TerminalView.vue");
const session = { id: "s", repoId: "r", kind: "feature", branchName: "b", status: "IDLE" } as Session;

let app: App;
function mount() {
  app = createApp({ render: () => h(TerminalView, { session }) });
  app.mount(document.body.appendChild(document.createElement("div")));
}
beforeEach(() => focus.mockClear());
afterEach(() => {
  app.unmount();
  document.body.innerHTML = "";
});

it("takes the keyboard when it opens", () => {
  mount();
  expect(focus).toHaveBeenCalled();
});

it("leaves the keyboard with an open dialog", () => {
  document.body.innerHTML = '<div role="dialog" aria-modal="true"></div>';
  mount();
  expect(focus).not.toHaveBeenCalled();
});
