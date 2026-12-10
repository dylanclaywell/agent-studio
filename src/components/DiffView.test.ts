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
const stub: any = new Proxy(function () {}, {
  get: (_t, p) => (p === "then" ? undefined : stub),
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

function mount() {
  const props = reactive({ file: file("a.ts"), version: 0 });
  const root = document.createElement("div");
  document.body.append(root);
  const app = createApp({
    render: () =>
      h(DiffView, {
        sessionId: "s",
        file: props.file,
        layout: "split",
        range: { kind: "all" },
        version: props.version,
        comments: [],
        composer: null,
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
    fileDiff.mockImplementation(async (_s: string, path: string) => {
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

  it("says a picked file is loading instead of leaving the last one up", async () => {
    let finish!: (d: FileDiff) => void;
    fileDiff.mockImplementation(async (_s: string, path: string) =>
      path === "big.ts" ? new Promise<FileDiff>((r) => (finish = r)) : text(path),
    );
    const { root, props, host } = mount();
    await settle();
    expect(root.textContent).not.toContain("Loading");

    props.file = file("big.ts");
    await settle();
    expect(root.textContent).toContain("Loading big.ts");
    expect(host().style.display).toBe("none");

    finish(text("big.ts"));
    await settle();
    expect(root.textContent).not.toContain("Loading");
    expect(host().style.display).toBe("");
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

  it("hides the editor for a binary file after a text one", async () => {
    fileDiff.mockImplementation(async (_s: string, path: string) =>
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
