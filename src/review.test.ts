import { describe, expect, it } from "vitest";
import {
  commentRange,
  draftCounts,
  fileName,
  folderOf,
  groupByFolder,
  keepSelection,
  languageFor,
  linesLabel,
  saveLayout,
  savedLayout,
  statusLetter,
  totals,
  menuPosition,
  reviewCounts,
  commentActions,
  statusLook,
  commentLook,
  timeAgo,
  rangeKey,
  rangeFromKey,
  keepRange,
  onViewedLines,
  pinnedLabel,
  modifiedLine,
} from "./review";
import type { ChangedFile } from "./types";

function file(path: string, extra: Partial<ChangedFile> = {}): ChangedFile {
  return {
    path,
    oldPath: null,
    status: "modified",
    untracked: false,
    binary: false,
    additions: 1,
    deletions: 1,
    ...extra,
  };
}

describe("review helpers", () => {
  it("splits paths into folder and name", () => {
    expect(folderOf("src/chat/chat.ts")).toBe("src/chat");
    expect(folderOf("README.md")).toBe("");
    expect(fileName("src/chat/chat.ts")).toBe("chat.ts");
    expect(fileName("README.md")).toBe("README.md");
  });

  it("groups files by folder, top level first", () => {
    const groups = groupByFolder([
      file("src/b.ts"),
      file("README.md"),
      file("src/a.ts"),
      file("docs/guide.md"),
    ]);
    expect(groups.map((g) => [g.folder, g.files.map((f) => fileName(f.path))])).toEqual([
      ["", ["README.md"]],
      ["docs", ["guide.md"]],
      ["src", ["a.ts", "b.ts"]],
    ]);
  });

  it("adds up line counts, skipping binary files", () => {
    expect(
      totals([
        file("a", { additions: 3, deletions: 1 }),
        file("b", { binary: true, additions: null, deletions: null }),
        file("c", { additions: 2, deletions: 0 }),
      ]),
    ).toEqual({ additions: 5, deletions: 1 });
  });

  it("labels statuses like git", () => {
    expect(statusLetter(file("a", { status: "added", untracked: true }))).toBe("U");
    expect(statusLetter(file("a", { status: "added" }))).toBe("A");
    expect(statusLetter(file("a", { status: "renamed" }))).toBe("R");
    expect(statusLetter(file("a", { status: "deleted" }))).toBe("D");
  });

  it("keeps the selected file across reloads when it's still changed", () => {
    const files = [file("src/b.ts"), file("README.md")];
    expect(keepSelection(files, "src/b.ts")).toBe("src/b.ts");
    expect(keepSelection(files, "gone.ts")).toBe("README.md");
    expect(keepSelection(files, null)).toBe("README.md");
    expect(keepSelection([], "x")).toBeNull();
  });
});

describe("diff view helpers", () => {
  it("picks a language from the file name", () => {
    expect(languageFor("src/App.vue")).toBe("html");
    expect(languageFor("src/review.ts")).toBe("typescript");
    expect(languageFor("src-tauri/src/lib.rs")).toBe("rust");
    expect(languageFor("Api/Controllers/Foo.CS")).toBe("csharp");
    expect(languageFor("Dockerfile")).toBe("dockerfile");
    expect(languageFor(".gitignore")).toBe("plaintext");
    expect(languageFor("LICENSE")).toBe("plaintext");
    expect(languageFor("data.unknownext")).toBe("plaintext");
  });

  it("remembers the layout, defaulting to split", () => {
    const store = new Map<string, string>();
    const storage = {
      getItem: (k: string) => store.get(k) ?? null,
      setItem: (k: string, v: string) => void store.set(k, v),
    };
    expect(savedLayout(storage)).toBe("split");
    saveLayout("inline", storage);
    expect(savedLayout(storage)).toBe("inline");
    const broken = {
      getItem: () => {
        throw new Error("blocked");
      },
    };
    expect(savedLayout(broken)).toBe("split");
  });
});

describe("comment helpers", () => {
  const sel = (startLineNumber: number, endLineNumber: number, endColumn = 5) => ({
    startLineNumber,
    endLineNumber,
    endColumn,
  });

  it("comments on the selection when the click is inside it, else the clicked line", () => {
    expect(commentRange(7, null)).toEqual({ startLine: 7, endLine: 7 });
    expect(commentRange(5, sel(4, 6))).toEqual({ startLine: 4, endLine: 6 });
    expect(commentRange(9, sel(4, 6))).toEqual({ startLine: 9, endLine: 9 });
    // A selection ending at the start of line 7 covers lines 4-6.
    expect(commentRange(7, sel(4, 7, 1))).toEqual({ startLine: 7, endLine: 7 });
    expect(commentRange(6, sel(4, 7, 1))).toEqual({ startLine: 4, endLine: 6 });
  });

  it("labels line ranges", () => {
    expect(linesLabel({ startLine: 3, endLine: 3 })).toBe("line 3");
    expect(linesLabel({ startLine: 3, endLine: 5 })).toBe("lines 3–5");
  });

  it("counts drafts per file", () => {
    const counts = draftCounts([
      { filePath: "a.ts", status: "draft" },
      { filePath: "a.ts", status: "draft" },
      { filePath: "b.ts", status: "submitted" },
    ]);
    expect([...counts]).toEqual([["a.ts", 2]]);
  });
});

describe("menuPosition", () => {
  const menu = { width: 100, height: 60 };
  const view = { width: 800, height: 600 };

  it("opens at the point, or with its right edge there", () => {
    expect(menuPosition({ x: 200, y: 100, alignRight: false }, menu, view)).toEqual({ left: 200, top: 100 });
    expect(menuPosition({ x: 200, y: 100, alignRight: true }, menu, view)).toEqual({ left: 100, top: 100 });
  });

  it("flips above the point near the bottom", () => {
    expect(menuPosition({ x: 200, y: 580, alignRight: false }, menu, view)).toEqual({ left: 200, top: 520 });
  });

  it("stays inside the window", () => {
    expect(menuPosition({ x: 790, y: 100, alignRight: false }, menu, view)).toEqual({ left: 696, top: 100 });
    expect(menuPosition({ x: 50, y: 100, alignRight: true }, menu, view)).toEqual({ left: 4, top: 100 });
    expect(menuPosition({ x: 10, y: 30, alignRight: false }, menu, { width: 800, height: 50 })).toEqual({
      left: 10,
      top: 4,
    });
  });
});

describe("reviewCounts", () => {
  it("counts drafts to send and leaves out outdated and submitted ones", () => {
    const c = (status: string, outdated = false) => ({ status, outdated });
    expect(reviewCounts([c("draft"), c("draft"), c("draft", true), c("submitted"), c("submitted", true)])).toEqual({
      toSend: 2,
      outdated: 1,
    });
    expect(reviewCounts([])).toEqual({ toSend: 0, outdated: 0 });
  });
});

describe("comment cards", () => {
  it("offer edit and delete for drafts and resolve for sent comments", () => {
    expect(commentActions("draft")).toEqual(["edit", "delete"]);
    expect(commentActions("submitted")).toEqual(["resolve"]);
    expect(commentActions("addressed")).toEqual(["resolve"]);
    expect(commentActions("resolved")).toEqual([]);
  });

  it("name each status and give it a colour", () => {
    expect(statusLook("draft")).toEqual({ label: "Draft", tone: "draft" });
    expect(statusLook("submitted").tone).toBe("sent");
    expect(statusLook("addressed")).toEqual({ label: "Replied", tone: "answered" });
    expect(statusLook("resolved").tone).toBe("done");
  });

  it("look replied once the agent has answered, before the turn marks it", () => {
    const at = "2026-12-18T10:00:00Z";
    const said = (author: "user" | "agent") => ({ author, body: "x", createdAt: at });
    expect(commentLook({ status: "submitted", thread: [] }).label).toBe("Waiting for reply");
    expect(commentLook({ status: "submitted", thread: [said("agent")] })).toEqual({ label: "Replied", tone: "answered" });
    expect(commentLook({ status: "submitted", thread: [said("agent"), said("user")] }).tone).toBe("sent");
    expect(commentLook({ status: "resolved", thread: [said("agent")] }).tone).toBe("done");
  });

  it("say how long ago a comment was written", () => {
    const now = new Date("2026-12-07T12:00:00Z");
    const ago = (s: number) => timeAgo(new Date(now.getTime() - s * 1000).toISOString(), now);
    expect(ago(10)).toBe("just now");
    expect(ago(60)).toBe("1 minute ago");
    expect(ago(150)).toBe("2 minutes ago");
    expect(ago(2 * 3600 + 5)).toBe("2 hours ago");
    expect(ago(30 * 3600)).toBe("yesterday");
    expect(ago(3 * 86400)).toBe("3 days ago");
    expect(ago(30 * 86400)).toMatch(/2026/);
    expect(timeAgo("not a date", now)).toBe("");
  });
});


describe("review ranges", () => {
  const commit = (sha: string) => ({ sha, shortSha: sha.slice(0, 7), subject: "s", date: "" });

  it("round-trips ranges through the picker's keys", () => {
    for (const r of [
      { kind: "all" } as const,
      { kind: "uncommitted" } as const,
      { kind: "commit", sha: "abc123" } as const,
    ]) {
      expect(rangeFromKey(rangeKey(r))).toEqual(r);
    }
    expect(rangeKey({ kind: "commit", sha: "abc" })).toBe("commit:abc");
    expect(rangeFromKey("nonsense")).toEqual({ kind: "all" });
  });

  it("keeps a picked range unless its commit is gone", () => {
    const picked = { kind: "commit", sha: "aaa" } as const;
    expect(keepRange(picked, [commit("aaa"), commit("bbb")])).toEqual(picked);
    expect(keepRange(picked, [commit("bbb")])).toBeNull();
    expect(keepRange({ kind: "uncommitted" }, [])).toEqual({ kind: "uncommitted" });
    expect(keepRange(null, [commit("aaa")])).toBeNull();
  });

  it("shows a file's comments on their lines in the viewed diff", () => {
    const at = (id: string, filePath: string, viewLines: [number, number] | null) =>
      ({ id, filePath, startLine: 10, endLine: 11, viewLines });
    const comments = [at("here", "a.ts", [3, 4]), at("elsewhere", "a.ts", null), at("other", "b.ts", [1, 1])];
    expect(onViewedLines(comments, "a.ts")).toEqual([
      { id: "here", filePath: "a.ts", startLine: 3, endLine: 4, viewLines: [3, 4] },
    ]);
    expect(onViewedLines(comments, null)).toEqual([]);
    // The comments themselves keep their own lines.
    expect(comments[0].startLine).toBe(10);
  });

  it("labels a comment written on a commit", () => {
    expect(pinnedLabel({ textRef: { commit: "1234567890" } })).toBe("as of 1234567");
    expect(pinnedLabel({ textRef: null })).toBeNull();
  });
});

describe("modifiedLine", () => {
  const change = (o: [number, number], m: [number, number]) => ({
    originalStartLineNumber: o[0],
    originalEndLineNumber: o[1],
    modifiedStartLineNumber: m[0],
    modifiedEndLineNumber: m[1],
  });

  it("keeps lines before any change", () => {
    expect(modifiedLine(3, [change([5, 6], [5, 8])])).toBe(3);
    expect(modifiedLine(3, [])).toBe(3);
  });

  it("moves lines past added and removed lines", () => {
    // Three lines added after line 5.
    expect(modifiedLine(5, [change([5, 0], [6, 8])])).toBe(5);
    expect(modifiedLine(6, [change([5, 0], [6, 8])])).toBe(9);
    // Lines 5-7 removed.
    expect(modifiedLine(8, [change([5, 7], [4, 0])])).toBe(5);
    // Both, one after the other.
    expect(modifiedLine(20, [change([5, 0], [6, 8]), change([10, 11], [12, 0])])).toBe(21);
  });

  it("keeps a changed line's place in its hunk and sends a removed one to the line before", () => {
    expect(modifiedLine(6, [change([5, 6], [5, 8])])).toBe(6);
    expect(modifiedLine(7, [change([5, 7], [5, 5])])).toBe(5);
    expect(modifiedLine(6, [change([5, 7], [4, 0])])).toBe(4);
    expect(modifiedLine(1, [change([1, 2], [0, 0])])).toBe(1);
  });
});
