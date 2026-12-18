/**
 * A review comment's thread card, and the menu its ⋯ opens. Plain DOM rather than a Vue
 * component, since the diff shows the card as a Monaco overlay widget.
 */
import "./threadCard.css";
import { commentActions, commentLook, menuPosition, pinnedLabel, timeAgo, type CommentAction } from "./review";
import type { ReviewComment } from "./types";

/**
 * A comment card's menu (Edit and Delete for a draft, Resolve for a sent comment), opened
 * by ⋯ or a right-click. Plain DOM on the page body, so a scrolling parent doesn't clip
 * it. One at a time; it closes on a pick, a press elsewhere, Escape, or the window losing
 * focus.
 */
export class CommentMenu {
  private open: { comment: string; node: HTMLElement } | null = null;

  /** The comment whose menu is open, if any. */
  get openFor(): string | null {
    return this.open?.comment ?? null;
  }

  close = () => {
    if (!this.open) return;
    this.open.node.remove();
    this.open = null;
    document.removeEventListener("mousedown", this.onPressOutside, true);
    document.removeEventListener("keydown", this.onKey, true);
    window.removeEventListener("blur", this.close);
  };

  private onPressOutside = (e: MouseEvent) => {
    const t = e.target as Element;
    const open = this.open;
    // Its own ⋯ button toggles it on click; closing here would reopen it.
    if (open && !open.node.contains(t) && !t.closest?.(`[data-menu-for="${open.comment}"]`)) this.close();
  };

  private onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.stopPropagation();
      this.close();
    }
  };

  /** Opens at (x, y); `alignRight` puts its right edge there instead of its left. */
  show(c: ReviewComment, x: number, y: number, alignRight: boolean, actions: Record<CommentAction, () => void>) {
    this.close();
    const node = document.createElement("div");
    node.className = "comment-menu";
    node.setAttribute("role", "menu");
    const item = (label: string, action: () => void, danger = false) => {
      const b = document.createElement("button");
      b.className = danger ? "comment-menu-item comment-menu-danger" : "comment-menu-item";
      b.setAttribute("role", "menuitem");
      b.textContent = label;
      b.addEventListener("click", (e) => {
        e.stopPropagation();
        this.close();
        action();
      });
      return b;
    };
    const items: Record<CommentAction, () => HTMLButtonElement> = {
      edit: () => item("Edit", actions.edit),
      delete: () => item("Delete", actions.delete, true),
      resolve: () => item("Resolve", actions.resolve),
    };
    node.append(...commentActions(c.status).map((a) => items[a]()));
    node.addEventListener("contextmenu", (e) => e.preventDefault());
    node.style.visibility = "hidden";
    document.body.append(node);
    const pos = menuPosition(
      { x, y, alignRight },
      { width: node.offsetWidth, height: node.offsetHeight },
      { width: window.innerWidth, height: window.innerHeight },
    );
    node.style.left = `${pos.left}px`;
    node.style.top = `${pos.top}px`;
    node.style.visibility = "";
    this.open = { comment: c.id, node };
    document.addEventListener("mousedown", this.onPressOutside, true);
    document.addEventListener("keydown", this.onKey, true);
    window.addEventListener("blur", this.close);
  }
}

/** Lucide's check, for the resolve button (plain DOM, so not the Vue component). */
const CHECK_ICON =
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6 9 17l-5-5"/></svg>';

export interface CardOptions {
  menu: CommentMenu;
  /** A resolved thread the user has opened again; otherwise it shows as one line. */
  expanded: boolean;
  /** A reply box is open under this thread, so its Reply… button is hidden. */
  replying: boolean;
  /** What the menu's items do. */
  actions: Record<CommentAction, () => void>;
  /** Unfold (true) or fold (false) a resolved thread. */
  toggle: (open: boolean) => void;
  reply: () => void;
  /** Show the terminal, where an answer that missed its thread went. */
  openTerminal: () => void;
}

/**
 * A comment shown as a review thread: your comment, then the agent's reply once it has
 * answered. A resolved thread folds to one line until opened again.
 */
export function commentCard(c: ReviewComment, o: CardOptions): HTMLElement {
  const el = <K extends keyof HTMLElementTagNameMap>(tag: K, className: string, text = "") => {
    const node = document.createElement(tag);
    node.className = className;
    node.textContent = text;
    return node;
  };
  const onPress = (node: HTMLElement, action: () => void) =>
    node.addEventListener("click", (e) => {
      e.stopPropagation();
      action();
    });
  const look = commentLook(c);
  const thread = el("div", `thread thread-${look.tone}${o.replying ? " thread-replying" : ""}`);

  // Right-clicking it would otherwise open the webview's own menu.
  thread.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    e.stopPropagation();
    if (commentActions(c.status).length) o.menu.show(c, e.clientX, e.clientY, false, o.actions);
  });

  if (c.status === "resolved" && !o.expanded) {
    const folded = el("button", "thread-folded");
    folded.title = "Show this conversation";
    folded.append(
      el("span", "thread-pill", look.label),
      el("span", "thread-folded-text", c.body.split("\n")[0]),
      el("span", "thread-folded-open", "Show"),
    );
    onPress(folded, () => o.toggle(true));
    thread.append(folded);
    return thread;
  }

  // The thread's head: its status, where it is and how long it is, then its buttons.
  const top = el("div", "thread-top");
  const where = c.startLine === c.endLine ? `Line ${c.startLine}` : `Lines ${c.startLine}–${c.endLine}`;
  const count = 1 + c.thread.length;
  top.append(
    el("span", "thread-pill", look.label),
    el("span", "thread-where", c.outdated ? `Was ${where.toLowerCase()}` : where),
    el("span", "thread-count", `· ${count} comment${count === 1 ? "" : "s"}`),
  );
  const tools = el("span", "thread-tools");
  if (commentActions(c.status).includes("resolve")) {
    // One click for the usual end of a thread; the menu offers it too.
    const resolve = el("button", "thread-icon thread-resolve");
    resolve.title = "Resolve this thread";
    resolve.setAttribute("aria-label", resolve.title);
    resolve.innerHTML = CHECK_ICON;
    onPress(resolve, o.actions.resolve);
    tools.append(resolve);
  }
  if (commentActions(c.status).length) {
    const more = el("button", "thread-icon thread-more", "⋯");
    more.title = c.status === "draft" ? "Edit or delete" : "Resolve";
    more.setAttribute("aria-label", more.title);
    more.dataset.menuFor = c.id;
    onPress(more, () => {
      if (o.menu.openFor === c.id) return o.menu.close();
      const r = more.getBoundingClientRect();
      o.menu.show(c, r.right, r.bottom + 2, true, o.actions);
    });
    tools.append(more);
  } else if (c.status === "resolved") {
    const fold = el("button", "thread-fold", "Hide");
    fold.title = "Fold this resolved conversation";
    onPress(fold, () => o.toggle(false));
    tools.append(fold);
  }
  top.append(tools);
  thread.append(top);

  // One message: an avatar, then a small line with who and when, then the text.
  const message = (who: "you" | "agent", at: string, extra: { text: string; title?: string }[], body: string) => {
    const row = el("div", `thread-entry thread-entry-${who}`);
    const avatar = el("span", "thread-avatar", who === "you" ? "You" : ">_");
    avatar.setAttribute("aria-hidden", "true");
    const main = el("div", "thread-main");
    const line = el("div", "thread-who");
    const time = el("span", "", timeAgo(at));
    time.title = new Date(at).toLocaleString();
    line.append(el("span", "thread-author", who === "you" ? "You" : "Agent"), " · ", time);
    for (const x of extra) {
      const tag = el("span", "", x.text);
      if (x.title) tag.title = x.title;
      line.append(" · ", tag);
    }
    main.append(line, el("div", "thread-body", body));
    row.append(avatar, main);
    return row;
  };

  const pinned = pinnedLabel(c);
  thread.append(
    message(
      "you",
      c.createdAt,
      pinned ? [{ text: pinned, title: `Written on commit ${c.textRef?.commit}; the agent gets its line numbers there` }] : [],
      c.body,
    ),
  );

  // The conversation since: the agent's replies and your answers, oldest first.
  for (const [i, m] of c.thread.entries()) {
    const agent = m.author === "agent";
    const extra = agent && i === 0 && c.label ? [{ text: `replying to ${c.label}` }] : [];
    thread.append(message(agent ? "agent" : "you", m.createdAt, extra, m.body));
  }

  if (c.status === "submitted" && c.missedReply) {
    // Nothing blocks silently: the turn ended, so the answer went somewhere else.
    const note = el("div", "thread-waiting thread-missed", "The agent's turn ended without a reply here. ");
    const link = el("button", "thread-link", "Look in the Agent tab");
    onPress(link, o.openTerminal);
    note.append(link);
    thread.append(note);
  } else if (c.status === "submitted" && look.tone === "sent") {
    // Not yet answered (once it is, it looks replied: see commentLook).
    const text = c.thread.length
      ? "Waiting for the agent's reply."
      : `Sent as ${c.label ?? "part of a review"}. The agent's reply will show here.`;
    thread.append(el("div", "thread-waiting", text));
  }

  if ((c.status === "submitted" || c.status === "addressed") && !o.replying) {
    const foot = el("div", "thread-foot");
    const reply = el("button", "thread-reply", "Reply…");
    reply.title = "Answer in this thread; it's sent to the agent right away";
    onPress(reply, o.reply);
    foot.append(reply);
    thread.append(foot);
  }
  return thread;
}
