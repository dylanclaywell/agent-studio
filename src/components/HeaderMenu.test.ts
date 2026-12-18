// @vitest-environment happy-dom
import { createApp, h, nextTick, type App } from "vue";
import { Info } from "@lucide/vue";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import HeaderMenu from "./HeaderMenu.vue";

const run = vi.fn();
let app: App;
const button = () => document.querySelector<HTMLElement>("[aria-haspopup=menu]")!;
const entries = () => [...document.querySelectorAll<HTMLElement>("[role=menu] button")];
async function mount(props: Record<string, unknown> = {}) {
  const items = [
    { label: "One", title: "First", icon: Info, run },
    { label: "On", title: "On", icon: Info, checked: true, run: vi.fn() },
    { label: "Off", title: "Off", icon: Info, checked: false, run: vi.fn() },
  ];
  app = createApp({ render: () => h(HeaderMenu, { label: "More", title: "More actions", icon: Info, items, ...props }) });
  app.mount(document.body.appendChild(document.createElement("div")));
  button().click();
  await nextTick();
}
beforeEach(() => run.mockClear());
afterEach(() => {
  app.unmount();
  document.body.innerHTML = "";
});

it("runs the chosen item and closes", async () => {
  await mount();
  expect(button().getAttribute("aria-expanded")).toBe("true");
  entries()[0].click();
  await nextTick();
  expect(run).toHaveBeenCalledOnce();
  expect(entries()).toEqual([]);
});

it("closes on Esc", async () => {
  await mount();
  document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
  await nextTick();
  expect(entries()).toEqual([]);
});

it("closes on a click outside, not on one inside", async () => {
  await mount();
  entries()[0].dispatchEvent(new Event("pointerdown", { bubbles: true }));
  await nextTick();
  expect(entries()).toHaveLength(3);
  document.body.dispatchEvent(new Event("pointerdown", { bubbles: true }));
  await nextTick();
  expect(entries()).toEqual([]);
  expect(run).not.toHaveBeenCalled();
});

it("marks what is on", async () => {
  await mount();
  expect(entries().map((e) => [e.getAttribute("role"), e.getAttribute("aria-checked")])).toEqual([
    ["menuitem", null],
    ["menuitemcheckbox", "true"],
    ["menuitemcheckbox", "false"],
  ]);
});

it("notes an item without marking it as on", async () => {
  const items = [{ label: "Dev", title: "Start Dev", icon: Info, note: "default", run }];
  await mount({ items });
  expect(entries()[0].getAttribute("role")).toBe("menuitem");
  expect(entries()[0].textContent?.replace(/\s+/g, " ").trim()).toBe("Dev default");
});

it("shows only a chevron as the second half of a split button, keeping its name for screen readers", async () => {
  await mount({ split: true, label: "Run configurations" });
  expect(button().querySelector(".sr-only")?.textContent).toBe("Run configurations");
  expect(button().querySelectorAll("svg")).toHaveLength(1);
  expect(entries()).toHaveLength(3);
});

it("keeps its name when it shows only the icon, and shows a badge", async () => {
  await mount({ iconOnly: true, badge: { text: "3", title: "3 unanswered" } });
  expect(button().textContent).toContain("More");
  expect(button().querySelector('[title="3 unanswered"]')?.textContent?.trim()).toBe("3");
});
