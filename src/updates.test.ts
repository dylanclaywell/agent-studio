import { describe, expect, it, vi } from "vitest";
import {
  NO_DOWNLOAD,
  createUpdateChecker,
  downloadLabel,
  onDownloadEvent,
  type DownloadEvent,
} from "./updates";

function run(events: DownloadEvent[]) {
  return events.reduce(onDownloadEvent, NO_DOWNLOAD);
}

describe("update download", () => {
  it("counts progress against the size the server sent", () => {
    const d = run([
      { event: "Started", data: { contentLength: 200 } },
      { event: "Progress", data: { chunkLength: 50 } },
      { event: "Progress", data: { chunkLength: 35 } },
    ]);
    expect(d).toEqual({ received: 85, total: 200, finished: false });
    expect(downloadLabel(d)).toBe("Downloading… 42%");
  });

  it("shows the amount received when there's no size, then installing", () => {
    const d = run([
      { event: "Started", data: {} },
      { event: "Progress", data: { chunkLength: 3 * 1048576 } },
    ]);
    expect(downloadLabel(d)).toBe("Downloading… 3.0 MB");
    expect(downloadLabel(onDownloadEvent(d, { event: "Finished" }))).toBe("Installing…");
  });
});

// Stands in for the plugin's Update: a class with a private field, like its Resource.
class FakeUpdate {
  #rid = 7;
  constructor(public version: string) {}
  rid() {
    return this.#rid;
  }
}

describe("update checks", () => {
  it("offers a newer release, keeping the plugin's object as it is", async () => {
    const found = new FakeUpdate("0.3.0");
    const { state, run } = createUpdateChecker(async () => found);
    await run();
    expect(state.status).toEqual({ kind: "available", version: "0.3.0" });
    expect(state.update).toBe(found);
    // A deep proxy would make this throw.
    expect(state.update!.rid()).toBe(7);
  });

  it("says when the app is up to date", async () => {
    const { state, run } = createUpdateChecker(async () => null);
    await run();
    expect(state.status).toEqual({ kind: "current" });
    expect(state.update).toBeNull();
  });

  it("reports a failed check that was asked for", async () => {
    const { state, run } = createUpdateChecker(
      async () => Promise.reject(new Error("offline")),
      (e) => (e as Error).message,
    );
    await run();
    expect(state.status).toEqual({ kind: "failed", message: "offline" });
  });

  it("keeps quiet about a failed check at startup", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const { state, run } = createUpdateChecker(async () => Promise.reject(new Error("offline")));
    await run(true);
    expect(state.status).toEqual({ kind: "idle" });
    warn.mockRestore();
  });

  it("shows a dismissed update again when a check is asked for", async () => {
    const { state, run } = createUpdateChecker(async () => new FakeUpdate("0.3.0"));
    await run(true);
    state.dismissed = true;
    await run(true);
    expect(state.dismissed).toBe(true);
    await run();
    expect(state.dismissed).toBe(false);
  });

  it("runs one check at a time", async () => {
    let resolve!: (u: FakeUpdate | null) => void;
    const check = vi.fn(() => new Promise<FakeUpdate | null>((r) => (resolve = r)));
    const { state, run } = createUpdateChecker(check);
    const first = run();
    await run();
    expect(check).toHaveBeenCalledTimes(1);
    resolve(null);
    await first;
    expect(state.status).toEqual({ kind: "current" });
  });
});
