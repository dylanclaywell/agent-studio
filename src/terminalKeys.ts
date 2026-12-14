/**
 * Whether a key event is Ctrl+V (or Ctrl+Shift+V). xterm would send it to the agent as a
 * raw ^V; left to the browser instead, it fires a paste event, which xterm turns into
 * input like any other paste.
 */
export function isPasteKey(e: Pick<KeyboardEvent, "key" | "ctrlKey" | "altKey" | "metaKey">): boolean {
  return e.ctrlKey && !e.altKey && !e.metaKey && e.key.toLowerCase() === "v";
}

/**
 * Whether a key event copies the terminal's selection: Ctrl+C (or Ctrl+Shift+C) while
 * text is selected, as in Windows Terminal. With nothing selected, Ctrl+C stays the
 * interrupt it always was.
 */
export function isCopyKey(
  e: Pick<KeyboardEvent, "type" | "key" | "ctrlKey" | "altKey" | "metaKey">,
  hasSelection: boolean,
): boolean {
  return hasSelection && e.type === "keydown" && e.ctrlKey && !e.altKey && !e.metaKey && e.key.toLowerCase() === "c";
}
