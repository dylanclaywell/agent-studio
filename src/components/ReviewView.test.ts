// @vitest-environment happy-dom
// Where a reopened review returns to, and what becomes of the text being typed in it.
import { createApp, defineComponent, h, nextTick, type App } from "vue";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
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
let comments = [comment];
/** Set to make the loads started meanwhile wait for it. */
let held: Promise<void> | null = null;
const api = {
  // The backend's choice of range (`review::open`, tested in Rust).
  openReview: async (_: string, picked: ReviewRange | null, holding: ReviewRange | null) => {
    await held;
    const onBranch = (r: ReviewRange | null) =>
      r && (r.kind !== "commit" || commits.some((c) => c.sha === r.sha)) ? r : null;
    const listed = (r: ReviewRange) => (files[rangeKey(r)] ?? []).map(file);
    const keep = onBranch(picked);
    let range: ReviewRange = keep ?? onBranch(holding) ?? { kind: "uncommitted" };
    if (!keep && range.kind !== "all" && listed(range).length === 0) range = { kind: "all" };
    const changes = { mergeBase: "0123456789", from: "f", to: null, files: listed(range) };
    return { commits, range, changes, comments, reviews: await api.listReviews() };
  },
  listComments: vi.fn(async () => comments),
  addComment: vi.fn(async (..._: unknown[]) => {}),
  editComment: vi.fn(async (..._: unknown[]) => {}),
  replyToComment: vi.fn(async (..._: unknown[]) => {}),
  submitReview: vi.fn(async (..._: unknown[]) => ({ review: { commentIds: [] } })),
  listReviews: async () => [{ id: "rev", commentIds: ["c"], summary: null, createdAt: "2026-01-01T00:00:00Z" }],
};
vi.mock("../api", () => ({ api, errorMessage: (e: unknown) => String(e) }));
vi.mock("./OutboxBanner.vue", () => ({ default: { render: () => null } }));
// The diff and the thread cards, as what they show and the buttons that start writing.
vi.mock("./DiffView.vue", () => ({
  default: defineComponent({
    inheritAttrs: false,
    props: ["file", "range", "composer"],
    emits: ["comment", "open", "reply", "composerInput", "composerSave", "composerCancel"],
    setup: (props, { emit }) => () => [
      h("output", `${rangeKey(props.range)} ${props.file.path}`),
      h("button", { onClick: () => emit("comment", "modified", { startLine: 1, endLine: 1 }) }, "Comment"),
      h("button", { onClick: () => emit("open", comment) }, "Edit in diff"),
      h("button", { onClick: () => emit("reply", comment) }, "Reply in diff"),
      h("button", { onClick: () => emit("composerCancel") }, "Cancel comment"),
      h("button", { onClick: () => emit("composerSave", props.composer.body) }, "Save comment"),
      props.composer &&
        h("textarea", {
          value: props.composer.body,
          onInput: (e: Event) => emit("composerInput", (e.target as HTMLTextAreaElement).value),
        }),
    ],
  }),
}));
vi.mock("./ThreadCard.vue", () => ({
  default: defineComponent({
    props: ["comment", "options"],
    setup: (props) => () => [
      h("button", { onClick: () => props.options.reply() }, "Reply"),
      h("button", { onClick: () => props.options.actions.edit() }, "Edit"),
    ],
  }),
}));

const { default: ReviewView } = await import("./ReviewView.vue");
const session = { id: "s", branchName: "b", baseBranch: "main", status: "IDLE" } as Session;

let app: App;
let root: HTMLElement;
const button = (label: string) =>
  [...root.querySelectorAll("button")].find((b) => b.textContent?.trim() === label);
async function press(label: string) {
  await vi.waitFor(() => expect(button(label), label).toBeDefined());
  button(label)!.click();
  await nextTick();
}

function open(s = session) {
  root = document.body.appendChild(document.createElement("div"));
  app = createApp({ setup: () => () => h(ReviewView, { session: s }) });
  app.mount(root);
}
function close() {
  app.unmount();
  root.remove();
}
const diff = () => root.querySelector("output")?.textContent;
const shows = (text: string) => vi.waitFor(() => expect(diff()).toBe(text));
/** Picks a range with the switch above the file list, and a commit with its dropdown. */
async function pick(range: string) {
  const kind = range.startsWith("commit:") ? "commit" : range;
  root.querySelector<HTMLElement>(`[role=radiogroup] [role=radio]:nth-child(${["all", "uncommitted", "commit"].indexOf(kind) + 1})`)!.click();
  // Commit starts on the newest; only another one needs the dropdown.
  if (kind !== "commit" || range === `commit:${commits[0]?.sha}`) return;
  const select = await vi.waitFor(() => {
    const found = root.querySelector("select");
    if (!found) throw new Error("no commit dropdown yet");
    return found;
  });
  select.value = range;
  select.dispatchEvent(new Event("change"));
}
/** Picks the commit, then its second file. */
async function pickInCommit() {
  await pick("commit:abc123");
  await shows("commit:abc123 a.ts");
  root.querySelector<HTMLElement>('button[title="b.ts"]')!.click();
  await shows("commit:abc123 b.ts");
}

beforeEach(async () => {
  comments = [comment];
  commits = [commit];
  files = { all: ["a.ts", "b.ts", "c.ts"], uncommitted: ["c.ts"], "commit:abc123": ["a.ts", "b.ts"] };
  open();
  await vi.waitFor(() => expect(button("Comment")).toBeDefined());
});
afterEach(() => {
  close();
  dropReviewPlace("s");
  dropReviewPlace("other");
});

// Listing them again would read the changes again: several git runs (task 52).
it("gets its comments with the changes, without listing them", async () => {
  close();
  api.listComments.mockClear();
  comments = [{ ...comment, status: "submitted", missedReply: true }];
  open();
  await shows("uncommitted c.ts");
  // The header's count of unanswered threads, which comes from the comments.
  const more = () => root.querySelector<HTMLElement>("header [aria-haspopup=menu]")?.textContent ?? "";
  await vi.waitFor(() => expect(more()).toMatch(/More\s*1/));
  expect(api.listComments).not.toHaveBeenCalled();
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
  await pick("commit:abc123");
  await new Promise((r) => setTimeout(r));
  close();
  held = null;
  open();
  await shows("commit:abc123 a.ts");
  await pick("all");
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

const box = () => root.querySelector("textarea");
async function type(text: string) {
  await vi.waitFor(() => expect(box()).not.toBeNull());
  box()!.value = text;
  box()!.dispatchEvent(new Event("input"));
  await nextTick();
}
async function reopen() {
  close();
  open();
  await vi.waitFor(() => expect(button("Comment") ?? button("Reply") ?? box()).toBeTruthy());
}

describe("text being typed", () => {
  // The comment's file is the one shown.
  beforeEach(async () => {
    vi.clearAllMocks();
    await pick("all");
    await shows("all c.ts");
    root.querySelector<HTMLElement>('button[title="a.ts"]')!.click();
    await shows("all a.ts");
  });

  it.each(["Comment", "Edit in diff", "Reply in diff"])("is kept after leaving: %s", async (start) => {
    await press(start);
    expect(box()!.value).toBe(start === "Edit in diff" ? "why?" : "");
    await type("half a thought");
    await reopen();
    await vi.waitFor(() => expect(box()?.value).toBe("half a thought"));
    await press("Save comment");
    await vi.waitFor(() => expect(box()).toBeNull());
    const saved = { Comment: api.addComment, "Edit in diff": api.editComment, "Reply in diff": api.replyToComment }[start]!;
    expect(saved).toHaveBeenCalledOnce();
    expect(JSON.stringify(saved.mock.calls[0])).toContain("half a thought");
    await reopen();
    await shows("all a.ts");
    expect(box()).toBeNull();
  });

  it.each(["Reply", "Edit"])("is kept after leaving the Conversation view: %s", async (start) => {
    await press("Conversation");
    await press(start);
    expect(box()!.value).toBe(start === "Edit" ? "why?" : "");
    await type("half a thought");
    await reopen();
    await vi.waitFor(() => expect(box()?.value).toBe("half a thought"));
    await press(start === "Edit" ? "Save" : "Send reply");
    await vi.waitFor(() => expect(box()).toBeNull());
    const saved = start === "Edit" ? api.editComment : api.replyToComment;
    expect(JSON.stringify(saved.mock.calls[0])).toContain("half a thought");
  });

  it("is kept in the submit panel after leaving, and across the tabs", async () => {
    await press("Approve");
    await type("nice work");
    await reopen();
    await vi.waitFor(() => expect(box()?.value).toBe("nice work"));
    await press("Conversation");
    await vi.waitFor(() => expect(box()?.value).toBe("nice work"));
    await press("Cancel");
    expect(box()).toBeNull();
    await press("Approve");
    expect(box()!.value).toBe("");
  });

  it("is gone once cancelled", async () => {
    await press("Comment");
    await type("never mind");
    await press("Cancel comment");
    await reopen();
    await shows("all a.ts");
    expect(box()).toBeNull();
  });

  it("stays when the same lines are asked for again", async () => {
    await press("Comment");
    await type("half a thought");
    await press("Comment");
    expect(box()!.value).toBe("half a thought");
  });

  it("is still being sent when the review is reopened meanwhile", async () => {
    let finish = () => {};
    api.replyToComment.mockReturnValueOnce(new Promise<void>((r) => (finish = r)));
    await press("Conversation");
    await press("Reply");
    await type("answer");
    await press("Send reply");
    await reopen();
    await vi.waitFor(() => expect(button("Send reply")?.disabled).toBe(true));
    comments = [comment, { ...comment, id: "d", status: "draft" }];
    finish();
    await vi.waitFor(() => expect(box()).toBeNull());
    // What was saved shows here too.
    await vi.waitFor(() =>
      expect([...root.querySelectorAll("button")].filter((b) => b.textContent === "Reply")).toHaveLength(2),
    );
  });
});

describe("a comment whose file leaves the changes", () => {
  const copied = vi.fn(async (_: string) => {});
  beforeEach(async () => {
    vi.clearAllMocks();
    vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText: copied } });
    files.uncommitted = ["a.ts", "b.ts"];
    await press("Refresh");
    await shows("uncommitted a.ts");
  });
  afterEach(() => vi.unstubAllGlobals());

  it("has its text set aside to copy or discard", async () => {
    await press("Comment");
    await type("half a thought");
    close();
    files.uncommitted = [];
    open();
    await shows("all a.ts");
    expect(box()).toBeNull();
    expect(root.textContent).toContain("Your unsaved comment on a.ts, line 1,");
    expect(root.textContent).toContain("half a thought");
    await press("Copy");
    await vi.waitFor(() => expect(button("Copied")).toBeDefined());
    expect(copied).toHaveBeenCalledWith("half a thought");
    await reopen();
    expect(root.textContent).toContain("half a thought");
    await press("Discard");
    expect(root.textContent).not.toContain("half a thought");
  });

  it("is set aside when only its file is gone, or its commit", async () => {
    await press("Comment");
    await type("first");
    files.uncommitted = ["b.ts"];
    await press("Refresh");
    await shows("uncommitted b.ts");
    expect(root.textContent).toContain("first");
    await pick("commit:abc123");
    await shows("commit:abc123 b.ts");
    await press("Comment");
    await type("second");
    commits = [];
    await press("Refresh");
    await shows("uncommitted b.ts");
    expect(root.textContent).toContain("first");
    expect(root.textContent).toContain("second");
  });

  it("isn't set aside with nothing new in it", async () => {
    await press("Edit in diff");
    files.uncommitted = [];
    await press("Refresh");
    await shows("all a.ts");
    expect(button("Discard")).toBeUndefined();
  });

  it("holds the range while its file is still there", async () => {
    files.uncommitted = [];
    await press("Refresh");
    await shows("all a.ts");
    await press("Comment");
    await type("half a thought");
    files.uncommitted = ["c.ts"];
    await press("Refresh");
    await new Promise((r) => setTimeout(r));
    expect(diff()).toBe("all a.ts");
    expect(box()!.value).toBe("half a thought");
  });

  it("is dropped from there if it was being saved and that worked", async () => {
    let finish = () => {};
    api.addComment.mockReturnValueOnce(new Promise<void>((r) => (finish = r)));
    await press("Comment");
    await type("half a thought");
    await press("Save comment");
    files.uncommitted = [];
    await press("Refresh");
    await shows("all a.ts");
    expect(button("Discard")).toBeDefined();
    finish();
    await vi.waitFor(() => expect(button("Discard")).toBeUndefined());
  });
});

describe("More, for a narrow header", () => {
  const more = () =>
    [...root.querySelectorAll<HTMLElement>("header [aria-haspopup=menu]")].find((b) => b.textContent?.includes("More"))!;
  async function items() {
    if (more().getAttribute("aria-expanded") !== "true") more().click();
    await nextTick();
    return [...root.querySelectorAll<HTMLElement>("header [role=menu] button")];
  }
  const labels = async () =>
    (await items()).map((e) => `${e.textContent?.trim()}${e.getAttribute("aria-checked") === "true" ? " *" : ""}`);
  async function choose(label: string) {
    (await items()).find((e) => e.textContent?.trim().startsWith(label))!.click();
    await nextTick();
  }
  afterEach(() => localStorage.clear());

  it("switches the layout and the view, marking the current ones", async () => {
    await choose("Split");
    expect(await labels()).toEqual(["Files *", "Conversation", "Split *", "Inline", "Refresh"]);
    await choose("Inline");
    expect(await labels()).toEqual(["Files *", "Conversation", "Split", "Inline *", "Refresh"]);
    await choose("Conversation");
    expect(diff()).toBeUndefined();
    // The layout is the diff's, so it's only offered with the files.
    expect(await labels()).toEqual(["Files", "Conversation *", "Refresh"]);
    await choose("Files");
    await shows("uncommitted c.ts");
  });

  it("groups what is a choice of one, apart from the rest", async () => {
    await items();
    const groups = [...root.querySelectorAll("header [role=menu] [role=group]")].map((g) => [
      g.getAttribute("aria-label"),
      ...[...g.querySelectorAll("[role=menuitemradio]")].map((e) => e.textContent?.trim()),
    ]);
    expect(groups).toEqual([
      ["Show", "Files", "Conversation"],
      ["Diff layout", "Split", "Inline"],
    ]);
    expect([...root.querySelectorAll("header [role=menuitem]")].map((e) => e.textContent?.trim())).toEqual(["Refresh"]);
  });

  it("refreshes", async () => {
    files.uncommitted = ["b.ts"];
    await choose("Refresh");
    await shows("uncommitted b.ts");
  });

  it("shows how many threads went unanswered", async () => {
    expect(more().textContent?.trim()).toBe("More");
    comments = [{ ...comment, status: "submitted", missedReply: true }];
    await choose("Refresh");
    await vi.waitFor(() => expect(more().textContent).toMatch(/More\s*1/));
    expect((await labels())[1]).toBe("Conversation (1)");
  });
});

it("reloads the comments when the agent replies or a turn ends, for its own session only", async () => {
  const { dispatch } = await import("../sessionEvents");
  const loads = vi.spyOn(api, "listComments");
  dispatch({ name: "review-reply", sessionId: "other" });
  dispatch({ name: "session-turn", sessionId: "other" });
  await nextTick();
  expect(loads).not.toHaveBeenCalled();
  dispatch({ name: "review-reply", sessionId: "s" });
  await vi.waitFor(() => expect(loads).toHaveBeenCalledTimes(1));
  dispatch({ name: "session-turn", sessionId: "s" });
  await vi.waitFor(() => expect(loads).toHaveBeenCalledTimes(2));
  loads.mockRestore();
});

describe("the range switch", () => {
  const radio = (label: string) =>
    [...root.querySelectorAll<HTMLButtonElement>("[role=radiogroup] [role=radio]")].find((b) => b.textContent?.trim() === label)!;

  it("marks the range shown, and offers the commits only on Commit", async () => {
    await shows("uncommitted c.ts");
    expect(radio("Uncommitted").getAttribute("aria-checked")).toBe("true");
    expect(root.querySelector("select")).toBeNull();
    radio("Commit").click();
    await shows("commit:abc123 a.ts");
    expect(radio("Commit").getAttribute("aria-checked")).toBe("true");
    expect(root.querySelector("select")!.value).toBe("commit:abc123");
    radio("All").click();
    await shows("all a.ts");
    expect(root.querySelector("select")).toBeNull();
  });

  it("can't pick Commit on a branch with no commits of its own", async () => {
    close();
    commits = [];
    open();
    await shows("uncommitted c.ts");
    expect(radio("Commit").disabled).toBe(true);
  });
});
