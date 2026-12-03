// Whether the repository sidebar is collapsed, remembered across restarts.

const KEY = "agent-studio.sidebarCollapsed";

export function savedSidebarCollapsed(
  storage: Pick<Storage, "getItem"> | undefined = globalThis.localStorage,
): boolean {
  try {
    return storage?.getItem(KEY) === "true";
  } catch {
    return false;
  }
}

export function saveSidebarCollapsed(
  collapsed: boolean,
  storage: Pick<Storage, "setItem"> | undefined = globalThis.localStorage,
) {
  try {
    storage?.setItem(KEY, String(collapsed));
  } catch {
    // Not remembered; it starts expanded next time.
  }
}
