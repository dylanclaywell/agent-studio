// The Plan view: spec files a planning skill writes to `.claude/specs/` in the worktree
// (design doc §5.6). Pure helpers, tested without the app.

import MarkdownIt from "markdown-it";
import type { SliceProgress } from "./types";

// Raw HTML in a spec is shown as text, never as markup: the app's webview isn't a place
// for agent-written HTML. markdown-it also refuses javascript: and similar links.
const md = new MarkdownIt({ html: false, linkify: true, breaks: false });

export function renderMarkdown(text: string): string {
  return md.render(text);
}

/** The dashboard card's progress line: "Slice 3 of 5 · Title", or "All 5 slices done". */
export function progressLine(p: SliceProgress): string {
  if (!p.current) return p.total === 1 ? "The one slice is done" : `All ${p.total} slices done`;
  const head = `Slice ${p.current.number} of ${p.total}`;
  return p.current.title ? `${head} · ${p.current.title}` : head;
}

/** How full the card's progress bar is, as a percentage of slices checked. */
export function progressPercent(p: SliceProgress): number {
  return p.total > 0 ? Math.round((Math.min(p.done, p.total) / p.total) * 100) : 0;
}

/** Links in a rendered spec open in the browser; only web and mail links. */
export function externalLink(href: string | null): string | null {
  if (!href) return null;
  return /^(https?:|mailto:)/i.test(href) ? href : null;
}
