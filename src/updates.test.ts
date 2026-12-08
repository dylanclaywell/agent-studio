import { describe, expect, it } from "vitest";
import { NO_DOWNLOAD, downloadLabel, onDownloadEvent, type DownloadEvent } from "./updates";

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
