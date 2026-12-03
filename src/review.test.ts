import { describe, expect, it } from "vitest";
import {
  fileName,
  folderOf,
  groupByFolder,
  keepSelection,
  languageFor,
  saveLayout,
  savedLayout,
  statusLetter,
  totals,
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
