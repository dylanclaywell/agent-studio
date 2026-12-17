// @vitest-environment happy-dom
// Where a reopened review returns to, and whether it holds unsaved text, which keeps a
// notification click from leaving it.
import { createApp, defineComponent, h, nextTick, ref, type App } from "vue";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { dropReviewPlace } from "../reviewPlace";
import { rangeKey } from "../review";
import type { ReviewRange, Session } from "../types";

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
const file = (path: string) => ({ path, oldPath: null, status: "modified", additions: 1, deletions: 0, binary: false });
const commit = { sha: "abc123", shortSha: "abc", subject: "one" };
let commits = [commit];
/** The changed files in each range. */
let files: Record<string, string[]> = {};
/** Set to make the loads started meanwhile wait for it. */
let held: Promise<void> | null = null;
const api = {
  listCommits: async () => commits,
  listChanges: async (_: string, r: ReviewRange) => {
    await held;
    return { mergeBase: "0123456789", files: (files[rangeKey(r)] ?? []).map(file) };
  },
  listComments: async () => [comment],
  listReviews: async () => [{ id: "rev", commentIds: ["c"], summary: null, createdAt: "2026-01-01T00:00:00Z" }],
};
vi.mock("../api", () => ({ api, errorMessage: (e: unknown) => String(e) }));
vi.mock("./OutboxBanner.vue", () => ({ default: { render: () => null } }));
// The diff and the thread cards, as what they show and the buttons that start writing.
vi.mock("./DiffView.vue", () => ({
  default: defineComponent({
    props: ["file", "range"],
    emits: ["comment", "composerCancel"],
    setup: (props, { emit }) => () => [
      h("output", `${rangeKey(props.range)} ${props.file.path}`),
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

function open(s = session) {
  root = document.body.appendChild(document.createElement("div"));
  app = createApp({ setup: () => () => h(ReviewView, { ref: view, session: s }) });
  app.mount(root);
}
function close() {
  app.unmount();
  root.remove();
}
const diff = () => root.querySelector("output")?.textContent;
const shows = (text: string) => vi.waitFor(() => expect(diff()).toBe(text));
function pick(range: string) {
  const select = root.querySelector("select")!;
  select.value = range;
  select.dispatchEvent(new Event("change"));
}
/** Picks the commit, then its second file. */
async function pickInCommit() {
  pick("commit:abc123");
  await shows("commit:abc123 a.ts");
  root.querySelector<HTMLElement>('button[title="b.ts"]')!.click();
  await shows("commit:abc123 b.ts");
}

beforeEach(async () => {
  commits = [commit];
  files = { all: ["a.ts", "b.ts", "c.ts"], uncommitted: ["c.ts"], "commit:abc123": ["a.ts", "b.ts"] };
  open();
  await vi.waitFor(() => expect(button("Comment")).toBeDefined());
  expect(view.value!.writing).toBe(false);
});
afterEach(() => {
  close();
  dropReviewPlace("s");
  dropReviewPlace("other");
});

it("reopens on the file and commit it was left on", async () => {
  await shows("uncommitted c.ts");
  await pickInCommit();
  close();
  open();
  await shows("commit:abc123 b.ts");
  expect(root.querySelector("select")!.value).toBe("commit:abc123");
});

it("reopens on the Conversation tab, with the file kept behind it", async () => {
  await pickInCommit();
  await press("Conversation");
  close();
  open();
  await vi.waitFor(() => expect(button("Reply")).toBeDefined());
  expect(diff()).toBeUndefined();
  await press("Files");
  await shows("commit:abc123 b.ts");
});

it("keeps each session's place to itself", async () => {
  await pickInCommit();
  close();
  open({ ...session, id: "other" });
  await shows("uncommitted c.ts");
});

it("falls back when the file or the commit it was left on is gone", async () => {
  await pickInCommit();
  close();
  files["commit:abc123"] = ["a.ts"];
  open();
  await shows("commit:abc123 a.ts");
  close();
  commits = [];
  open();
  await shows("uncommitted c.ts");
});

it("isn't changed by a load left running when it was closed", async () => {
  await shows("uncommitted c.ts");
  let release = () => {};
  held = new Promise((r) => (release = r));
  pick("commit:abc123");
  await new Promise((r) => setTimeout(r));
  close();
  held = null;
  open();
  await shows("commit:abc123 a.ts");
  pick("all");
  await shows("all a.ts");
  release();
  await new Promise((r) => setTimeout(r));
  expect(diff()).toBe("all a.ts");
});

it("starts afresh once the session's place is dropped", async () => {
  await pickInCommit();
  close();
  dropReviewPlace("s");
  open();
  await shows("uncommitted c.ts");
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
