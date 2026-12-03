// The Plan view: spec files a planning skill writes to `.claude/specs/` in the worktree
// (design doc §5.6). Pure helpers, tested without the app.

import MarkdownIt from "markdown-it";
import type { ChatState } from "./chat/chat";

/** A path the agent wrote to that is a spec: a markdown file directly in `.claude/specs/`. */
export function isSpecPath(path: unknown): boolean {
  if (typeof path !== "string") return false;
  const p = path.replace(/\\/g, "/").toLowerCase();
  return /(^|\/)\.claude\/specs\/[^/]+\.(md|markdown)$/.test(p);
}

const WRITING_TOOLS = new Set(["Write", "Edit", "MultiEdit"]);

/** How many spec writes have finished in this chat; a change means "reload the plan". */
export function specWriteCount(chat: ChatState | undefined): number {
  if (!chat) return 0;
  return chat.items.filter(
    (i) =>
      i.kind === "tool" &&
      i.state === "done" &&
      WRITING_TOOLS.has(i.name) &&
      isSpecPath((i.input as { file_path?: unknown } | null)?.file_path),
  ).length;
}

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
