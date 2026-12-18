import { describe, expect, it, vi } from "vitest";
import { createLoader } from "./monacoLoader";

describe("loading Monaco once", () => {
  it("preloads when idle, and a view's load reuses it rather than starting another", async () => {
    const importer = vi.fn(async () => "monaco");
    let idle: (() => void) | null = null;
    const loader = createLoader(importer, (fn) => (idle = fn));

    loader.preload();
    expect(importer).not.toHaveBeenCalled();
    idle!();
    expect(importer).toHaveBeenCalledTimes(1);

    expect(await loader.load()).toBe("monaco");
    expect(await loader.load()).toBe("monaco");
    expect(importer).toHaveBeenCalledTimes(1);
  });

  it("starts a failed load again for the next caller", async () => {
    const importer = vi.fn().mockRejectedValueOnce(new Error("offline")).mockResolvedValue("monaco");
    let idle: (() => void) | null = null;
    const loader = createLoader(importer, (fn) => (idle = fn));

    loader.preload();
    idle!();
    // The preload's failure isn't anyone's error.
    await new Promise((r) => setTimeout(r, 0));
    expect(await loader.load()).toBe("monaco");
    expect(importer).toHaveBeenCalledTimes(2);
  });
});
