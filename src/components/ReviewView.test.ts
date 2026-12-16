// @vitest-environment happy-dom
// Whether the review holds unsaved text, which keeps a notification click from leaving it.
import { createApp, defineComponent, h, nextTick, ref, type App } from "vue";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Session } from "../types";

const comment = {
  id: "c",
  reviewId: "rev",
  filePath: "a.ts",
  side: "modified",
  startLine: 1,
  endLine: 1,
  codeSnippet: "x",
  body: "why?",
  status: "addressed",
  label: "C1",
  thread: [],
  missedReply: false,
  outdated: false,
  viewLines: [1, 1],
};
const file = { path: "a.ts", oldPath: null, status: "modified", additions: 1, deletions: 0, binary: false };
const api = {
  listCommits: async () => [],
  listChanges: async () => ({ mergeBase: "0123456789", files: [file] }),
  listComments: async () => [comment],
  listReviews: async () => [{ id: "rev", commentIds: ["c"], summary: null, createdAt: "2026-01-01T00:00:00Z" }],
};
vi.mock("../api", () => ({ api, errorMessage: (e: unknown) => String(e) }));
vi.mock("./OutboxBanner.vue", () => ({ default: { render: () => null } }));
// The diff and the thread cards, as the buttons that start writing.
vi.mock("./DiffView.vue", () => ({
  default: defineComponent({
    emits: ["comment", "composerCancel"],
    setup: (_, { emit }) => () => [
      h("button", { onClick: () => emit("comment", "modified", { startLine: 1, endLine: 1 }) }, "Comment"),
      h("button", { onClick: () => emit("composerCancel") }, "Cancel comment"),
    ],
  }),
}));
vi.mock("./ThreadCard.vue", () => ({
  default: defineComponent({
    props: ["comment", "options"],
    setup: (props) => () => h("button", { onClick: () => props.options.reply() }, "Reply"),
  }),
}));

const { default: ReviewView } = await import("./ReviewView.vue");
const session = { id: "s", branchName: "b", baseBranch: "main", status: "IDLE" } as Session;

let app: App;
let root: HTMLElement;
const view = ref<{ writing: boolean } | null>(null);
const button = (label: string) =>
  [...root.querySelectorAll("button")].find((b) => b.textContent?.trim() === label);
async function press(label: string) {
  await vi.waitFor(() => expect(button(label), label).toBeDefined());
  button(label)!.click();
  await nextTick();
}

beforeEach(async () => {
  root = document.body.appendChild(document.createElement("div"));
  app = createApp({ setup: () => () => h(ReviewView, { ref: view, session }) });
  app.mount(root);
  await vi.waitFor(() => expect(button("Comment")).toBeDefined());
  expect(view.value!.writing).toBe(false);
});
afterEach(() => {
  app.unmount();
  root.remove();
});

it("holds a comment being written until it's cancelled", async () => {
  await press("Comment");
  expect(view.value!.writing).toBe(true);
  await press("Cancel comment");
  expect(view.value!.writing).toBe(false);
});

it("holds the open submit panel", async () => {
  await press("Approve");
  expect(view.value!.writing).toBe(true);
});

it("holds a reply being written in the Conversation view", async () => {
  await press("Conversation");
  expect(view.value!.writing).toBe(false);
  await press("Reply");
  expect(view.value!.writing).toBe(true);
});
