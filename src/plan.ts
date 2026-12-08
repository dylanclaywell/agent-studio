// The Plan view: spec files a planning skill writes to `.claude/specs/` in the worktree
// (design doc §5.6). Pure helpers, tested without the app.

import MarkdownIt from "markdown-it";

// Raw HTML in a spec is shown as text, never as markup: the app's webview isn't a place
// for agent-written HTML. markdown-it also refuses javascript: and similar links.
const md = new MarkdownIt({ html: false, linkify: true, breaks: false });

export function renderMarkdown(text: string): string {
  return md.render(text);
}

/** Links in a rendered spec open in the browser; only web and mail links. */
export function externalLink(href: string | null): string | null {
  if (!href) return null;
  return /^(https?:|mailto:)/i.test(href) ? href : null;
}
