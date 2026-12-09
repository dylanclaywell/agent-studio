// The installed fonts offered for the terminal, and what to say about the one chosen.

import type { FontFamily } from "./types";

/**
 * The fonts in the two groups the picker shows: monospaced, as a terminal wants, and the
 * rest, which still holds coding fonts Windows doesn't mark monospaced. Order is kept.
 */
export function groupFonts(families: FontFamily[]): { monospace: string[]; other: string[] } {
  return {
    monospace: families.filter((f) => f.monospace).map((f) => f.name),
    other: families.filter((f) => !f.monospace).map((f) => f.name),
  };
}

/**
 * Whether the font is installed and monospaced: `missing` falls back to Consolas,
 * `proportional` may make the terminal look uneven. `unknown` while the list hasn't loaded.
 */
export function fontStatus(
  font: string,
  families: FontFamily[] | null,
): "unknown" | "missing" | "proportional" | "ok" {
  if (!families) return "unknown";
  const found = families.find((f) => f.name.toLowerCase() === font.trim().toLowerCase());
  if (!found) return "missing";
  return found.monospace ? "ok" : "proportional";
}
