/**
 * Whether a key event is Ctrl+V (or Ctrl+Shift+V). xterm would send it to the agent as a
 * raw ^V; left to the browser instead, it fires a paste event, which xterm turns into
 * input like any other paste.
 */
export function isPasteKey(e: Pick<KeyboardEvent, "key" | "ctrlKey" | "altKey" | "metaKey">): boolean {
  return e.ctrlKey && !e.altKey && !e.metaKey && e.key.toLowerCase() === "v";
}
