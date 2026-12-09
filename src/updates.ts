// Updating the app from its GitHub releases (design doc §11). The check and the install
// are the updater plugin's; this keeps track of the checks and the download's progress.
import { shallowReactive } from "vue";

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

/** Where the last update check got to. */
export type CheckStatus =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "current" }
  | { kind: "available"; version: string }
  | { kind: "failed"; message: string };

/**
 * The app's update checks: the quiet one at startup and the ones asked for in Settings.
 * `check` is the updater plugin's (null when there's nothing newer); taken as an
 * argument so the bookkeeping can be tested without Tauri.
 */
export function createUpdateChecker<U extends { version: string }>(
  check: () => Promise<U | null>,
  errorMessage: (e: unknown) => string = String,
) {
  // Shallow: the plugin's Update has private fields, which a deep proxy would break.
  const state = shallowReactive({
    status: { kind: "idle" } as CheckStatus,
    /** The newer release, once a check has found one. */
    update: null as U | null,
    /** The update card was closed with "Later"; a check asked for shows it again. */
    dismissed: false,
  });

  /**
   * Asks GitHub for a newer release. A quiet check (at startup) that fails leaves the
   * status as it was, since being offline isn't worth reporting unasked.
   */
  async function run(quiet = false) {
    if (state.status.kind === "checking") return;
    const before = state.status;
    state.status = { kind: "checking" };
    try {
      const found = await check();
      state.update = found;
      state.status = found ? { kind: "available", version: found.version } : { kind: "current" };
      if (!quiet) state.dismissed = false;
    } catch (e) {
      state.status = quiet ? before : { kind: "failed", message: errorMessage(e) };
      if (quiet) console.warn("update check failed", e);
    }
  }

  return { state, run };
}
