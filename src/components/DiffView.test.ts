// @vitest-environment happy-dom
import { createApp, h, nextTick, reactive, ref } from "vue";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ChangedFile, FileDiff } from "../types";

const fileDiff = vi.fn();
vi.mock("../api", () => ({
  api: { fileDiff: (...args: unknown[]) => fileDiff(...args) },
  errorMessage: (e: unknown) => String(e),
}));
vi.mock("../settings", () => ({ isDark: ref(false), accentColors: ref({ base: "#000" }) }));

// Anything Monaco hands back that the view only calls into: every property, call or
// `new` returns the stub again.
const layout = { contentLeft: 0, contentWidth: 800, verticalScrollbarWidth: 10 };
/** The composers and cards put over the code, by widget id. */
const widgets = new Map<string, HTMLElement>();
const stub: any = new Proxy(function () {}, {
  get: (_t, p) => {
    if (p === "then") return undefined;
    if (p === "getLayoutInfo") return () => layout;
    if (p === "addOverlayWidget") return (w: any) => void widgets.set(w.getId(), w.getDomNode());
    if (p === "removeOverlayWidget") return (w: any) => void widgets.delete(w.getId());
    return stub;
  },
  apply: () => stub,
  construct: () => stub,
});
vi.mock("../monaco", () => ({
  defineStudioThemes: () => {},
  monaco: new Proxy(
    {},
    {
      get: (_t, p) =>
        p === "editor"
          ? new Proxy(
              {},
              {
                get: (_e, q) =>
                  q === "createDiffEditor"
                    ? (host: HTMLElement) => {
                        // Like Monaco's diff editor, which sets this on both panes.
                        const pane = document.createElement("div");
                        pane.style.visibility = "visible";
                        host.append(pane);
                        return stub;
                      }
                    : stub,
              },
            )
          : stub,
    },
  ),
}));

const { default: DiffView } = await import("./DiffView.vue");

const file = (path: string): ChangedFile => ({
  path,
  oldPath: null,
  status: "modified",
  untracked: false,
  binary: false,
  additions: 1,
  deletions: 1,
});
const text = (path: string): FileDiff => ({
  path,
  oldPath: null,
  original: "a\n",
  modified: "b\n",
  binary: false,
  tooLarge: false,
});

async function settle() {
  for (let i = 0; i < 10; i++) {
    await new Promise((r) => setTimeout(r, 0));
    await nextTick();
  }
}

let unmount: (() => void) | null = null;
afterEach(() => {
  unmount?.();
  unmount = null;
  fileDiff.mockReset();
});

type Composer = InstanceType<typeof DiffView>["$props"]["composer"];

function mount(composer: Composer = null) {
  const props = reactive({
    file: file("a.ts"),
    sides: { from: "a".repeat(40), to: null as string | null },
    version: 0,
    composer,
  });
  const root = document.createElement("div");
  document.body.append(root);
  const app = createApp({
    render: () =>
      h(DiffView, {
        sessionId: "s",
        file: props.file,
        layout: "split",
        range: { kind: "all" },
        sides: props.sides,
        version: props.version,
        comments: [],
        composer: props.composer,
        onComposerInput: (body: string) => (props.composer!.body = body),
      }),
  });
  app.mount(root);
  unmount = () => {
    app.unmount();
    root.remove();
  };
  const host = () => root.querySelector<HTMLElement>("[data-testid=diff-host]")!;
  return { root, props, host };
}

describe("DiffView", () => {
  it("hides the last file's diff when the next one fails to load", async () => {
    fileDiff.mockImplementation(async (_s: string, { path }: ChangedFile) => {
      if (path === "long.ts") throw "git show failed: Filename too long";
      return text(path);
    });
    const { root, props, host } = mount();
    await settle();
    expect(host().style.display).toBe("");

    props.file = file("long.ts");
    await settle();
    expect(root.textContent).toContain("Filename too long");
    // `display: none`, which Monaco's own `visibility: visible` panes can't override.
    expect(host().style.display).toBe("none");

    props.file = file("a.ts");
    await settle();
    expect(root.textContent).not.toContain("Filename too long");
    expect(host().style.display).toBe("");
  });

  // A switch takes ~80 ms (task 52): blanking the diff for it flashes.
  it("keeps the last diff up, taking no clicks, while a quick switch loads", async () => {
    let finish!: (d: FileDiff) => void;
    fileDiff.mockImplementation(async (_s: string, { path }: ChangedFile) =>
      path === "b.ts" ? new Promise<FileDiff>((r) => (finish = r)) : text(path),
    );
    const { root, props, host } = mount();
    await settle();
    expect(host().classList).not.toContain("pointer-events-none");

    props.file = file("b.ts");
    await settle();
    expect(root.textContent).not.toContain("Loading");
    expect(host().style.display).toBe("");
    expect(host().classList).toContain("pointer-events-none");

    finish(text("b.ts"));
    await settle();
    expect(host().style.display).toBe("");
    expect(host().classList).not.toContain("pointer-events-none");
  });

  it("says a picked file is loading, once it's slow, instead of leaving the last one up", async () => {
    let finish!: (d: FileDiff) => void;
    fileDiff.mockImplementation(async (_s: string, { path }: ChangedFile) =>
      path === "big.ts" ? new Promise<FileDiff>((r) => (finish = r)) : text(path),
    );
    const { root, props, host } = mount();
    await settle();
    expect(root.textContent).not.toContain("Loading");

    props.file = file("big.ts");
    await settle();
    await new Promise((r) => setTimeout(r, 300));
    expect(root.textContent).toContain("Loading big.ts");
    expect(host().style.display).toBe("none");

    finish(text("big.ts"));
    await settle();
    expect(root.textContent).not.toContain("Loading");
    expect(host().style.display).toBe("");
  });

  // The backend reads just the file from the set the view holds, not the set again (task 52).
  it("reads the file from the change set it's in, again when the set reloads", async () => {
    fileDiff.mockImplementation(async (_s: string, { path }: ChangedFile) => text(path));
    const { props } = mount();
    await settle();
    expect(fileDiff).toHaveBeenLastCalledWith("s", file("a.ts"), { from: "a".repeat(40), to: null });

    props.sides = { from: "b".repeat(40), to: "c".repeat(40) };
    props.version += 1;
    await settle();
    expect(fileDiff).toHaveBeenCalledTimes(2);
    expect(fileDiff).toHaveBeenLastCalledWith("s", file("a.ts"), { from: "b".repeat(40), to: "c".repeat(40) });
  });

  it("keeps the diff up while the same file reloads", async () => {
    const { root, props, host } = mount();
    fileDiff.mockResolvedValueOnce(text("a.ts"));
    await settle();
    fileDiff.mockReturnValue(new Promise(() => {}));
    props.version += 1;
    await settle();
    expect(fileDiff).toHaveBeenCalledTimes(2);
    expect(root.textContent).not.toContain("Loading");
    expect(host().style.display).toBe("");
  });

  it("keeps the text being typed while the same file reloads", async () => {
    fileDiff.mockImplementation(async (_s: string, { path }: ChangedFile) => text(path));
    const { props } = mount({
      mode: "new",
      commentId: null,
      side: "modified",
      range: { startLine: 1, endLine: 1 },
      body: "",
      error: null,
      busy: false,
    });
    await settle();
    const box = () => widgets.get("agent-studio.comment-composer")!.querySelector("textarea")!;
    const first = box();
    first.value = "half a thought";
    first.dispatchEvent(new Event("input"));
    await settle();
    props.version += 1;
    await settle();
    expect(box()).not.toBe(first);
    expect(box().value).toBe("half a thought");
  });

  it("hides the editor for a binary file after a text one", async () => {
    fileDiff.mockImplementation(async (_s: string, { path }: ChangedFile) =>
      path === "logo.png" ? { ...text(path), original: null, modified: null, binary: true } : text(path),
    );
    const { root, props, host } = mount();
    await settle();
    props.file = file("logo.png");
    await settle();
    expect(root.textContent).toContain("Binary file");
    expect(host().style.display).toBe("none");
  });
});
