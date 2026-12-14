// The Claude config folder agents run with (CLAUDE_CONFIG_DIR): app-wide in Settings,
// and per repository, which wins. Blank means the next one down applies.

/** A folder as the backend stores it: trimmed, null when blank. */
export function normalizeDir(input: string): string | null {
  const dir = input.trim();
  return dir ? dir : null;
}

/** Whether the field differs from what's saved, ignoring surrounding spaces. */
export function dirChanged(input: string, saved: string | null): boolean {
  return normalizeDir(input) !== saved;
}

/** What a repository left blank falls back to, in words. */
export function inheritedDir(appWide: string | null): string {
  return appWide ? `the app-wide folder, ${appWide}` : "Claude Code's default (.claude in your home folder)";
}
