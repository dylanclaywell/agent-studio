// @vitest-environment happy-dom
import { createApp, h, nextTick, type App } from "vue";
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
const called = vi.fn();
/** What an API call returns, by name; an empty list otherwise. */
const results = new Map<string, unknown>();
vi.mock("../api", () => ({
  api: new Proxy({}, { get: (_, name) => async () => (called(name), results.get(name as string) ?? []) }),
  errorMessage: (e: unknown) => String(e),
}));
vi.mock("./OutboxBanner.vue", () => ({ default: { render: () => null } }));
const startRuns = vi.fn();
vi.mock("./RunPanel.vue", () => ({
  default: {
    setup(_: unknown, { expose }: { expose: (e: object) => void }) {
      expose({ start: startRuns });
      return () => null;
    },
  },
}));

const { default: TerminalView } = await import("./TerminalView.vue");
const session = { id: "s", repoId: "r", kind: "feature", branchName: "b", status: "IDLE" } as Session;

let app: App;
function mount() {
  app = createApp({ render: () => h(TerminalView, { session }) });
  app.mount(document.body.appendChild(document.createElement("div")));
}
beforeEach(() => focus.mockClear());
afterEach(() => {
  results.clear();
  startRuns.mockClear();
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

async function openMenu(name: string) {
  const menu = [...document.querySelectorAll<HTMLElement>("header [aria-haspopup=menu]")].find((b) =>
    b.textContent?.includes(name),
  )!;
  if (menu.getAttribute("aria-expanded") !== "true") menu.click();
  await nextTick();
  return [...menu.parentElement!.querySelectorAll<HTMLElement>("[role=menu] button")];
}

it("offers in More everything that leaves a narrow header", async () => {
  mount();
  const open = (await openMenu("Open")).map((e) => e.textContent?.trim());
  const more = (await openMenu("More")).map((e) => e.textContent?.trim());
  expect(open).toEqual(["Shell", "VS Code", "Worktree folder", "Scratchpad"]);
  expect(more).toEqual([...open, "Info"]);
});

it("does from More what the buttons do", async () => {
  mount();
  for (const [i, command] of ["openShell", "openFolderInVsCode", "openSessionFolder", "openScratchpad"].entries()) {
    called.mockClear();
    (await openMenu("More"))[i].click();
    expect(called).toHaveBeenCalledWith(command);
    await nextTick();
  }
  const info = async () => (await openMenu("More"))[4];
  expect((await info()).getAttribute("aria-checked")).toBe("false");
  (await info()).click();
  await nextTick();
  expect((await info()).getAttribute("aria-checked")).toBe("true");
});

it("names every header button and explains it in a tooltip", () => {
  mount();
  const buttons = [...document.querySelectorAll<HTMLElement>("header button")];
  expect(buttons.map((b) => b.textContent?.trim())).toEqual([
    "Sessions", "Agent", "Review", "End agent", "Run", "Open", "Plan", "Info", "More",
  ]);
  expect(buttons.filter((b) => !b.title)).toEqual([]);
});

const dev = { name: "Dev", isDefault: true, commands: [{ name: "API", folder: "", command: "dotnet run" }] };
const install = { name: "Install", isDefault: false, commands: [{ name: "Restore", folder: "", command: "pnpm i" }] };
const settle = () => new Promise((r) => setTimeout(r));

it("lists the run configurations beside Run, the default marked, and starts the one chosen", async () => {
  results.set("listRunConfigurations", [install, dev]);
  mount();
  await settle();
  const items = await openMenu("Run configurations");
  expect(items.map((e) => e.textContent?.replace(/\s+/g, " ").trim())).toEqual(["Install", "Dev default"]);
  expect(items[0].title).toMatch(/^Start Install in the worktree/);
  items[0].click();
  await settle();
  expect(startRuns).toHaveBeenCalledWith(install);
});

it("has no chevron beside Run with fewer than two configurations", async () => {
  results.set("listRunConfigurations", [dev]);
  mount();
  await settle();
  expect(document.querySelector("header [aria-haspopup=menu][title^='Start another']")).toBeNull();
  [...document.querySelectorAll<HTMLElement>("header button")].find((b) => b.textContent?.trim() === "Run")!.click();
  await settle();
  expect(startRuns).toHaveBeenCalledWith(dev);
});
