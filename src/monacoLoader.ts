// Loading Monaco (see monaco.ts), shared by the views that show it and a preload once the
// app is idle. Its first load takes some 1.4 s (task 52); once loaded it stays for the
// app's lifetime, so preloading it means no review waits for it.

type MonacoModule = typeof import("./monaco");

/** Calls `fn` once the app is idle, or after a short wait where idle callbacks aren't
 * available (Safari's WebView, on macOS). */
export function whenIdle(fn: () => void) {
  if (typeof requestIdleCallback === "function") requestIdleCallback(fn, { timeout: 5000 });
  else setTimeout(fn, 2000);
}

/** A loader that starts `importer` once and hands every caller the same load; a load
 * that fails is started again by the next caller. */
export function createLoader<T>(importer: () => Promise<T>, idle: (fn: () => void) => void = whenIdle) {
  let loading: Promise<T> | null = null;
  const load = () =>
    (loading ??= importer().catch((e) => {
      loading = null;
      throw e;
    }));
  return {
    load,
    /** Starts the load once the app is idle; a failure is left for `load` to retry. */
    preload: () => idle(() => void load().catch(() => {})),
  };
}

const monaco = createLoader<MonacoModule>(() => import("./monaco"));
export const loadMonaco = monaco.load;
export const preloadMonaco = monaco.preload;
