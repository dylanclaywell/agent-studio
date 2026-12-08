// Updating the app from its GitHub releases (design doc §11). The check and the install
// are the updater plugin's; this keeps the progress shown while it downloads.

/** The updater's download events, as `Update.downloadAndInstall` reports them. */
export type DownloadEvent =
  | { event: "Started"; data: { contentLength?: number } }
  | { event: "Progress"; data: { chunkLength: number } }
  | { event: "Finished" };

export interface Download {
  /** Bytes received so far. */
  received: number;
  /** The size, when the server sent one. */
  total: number | null;
  finished: boolean;
}

export const NO_DOWNLOAD: Download = { received: 0, total: null, finished: false };

export function onDownloadEvent(d: Download, e: DownloadEvent): Download {
  switch (e.event) {
    case "Started":
      return { received: 0, total: e.data.contentLength || null, finished: false };
    case "Progress":
      return { ...d, received: d.received + e.data.chunkLength };
    case "Finished":
      return { ...d, finished: true };
  }
}

/** "Downloading… 42%", or the size so far when the total isn't known. */
export function downloadLabel(d: Download): string {
  if (d.finished) return "Installing…";
  if (d.total) return `Downloading… ${Math.min(100, Math.floor((100 * d.received) / d.total))}%`;
  return `Downloading… ${(d.received / 1048576).toFixed(1)} MB`;
}
