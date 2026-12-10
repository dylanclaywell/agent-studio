<script setup lang="ts">
import { createApp, h, onBeforeUnmount, onMounted, reactive, ref, shallowRef, watch, type App } from "vue";
import InlineComposer from "./InlineComposer.vue";
import type * as Monaco from "monaco-editor";
import { api, errorMessage } from "../api";
import { accentColors, isDark } from "../settings";
import {
  commentActions,
  commentRange,
  languageFor,
  linesLabel,
  pinnedLabel,
  menuPosition,
  statusLook,
  timeAgo,
  type CommentAction,
  type DiffLayout,
  type LineRange,
} from "../review";
import type { ChangedFile, CommentSide, FileDiff, ReviewComment, ReviewRange } from "../types";

const props = defineProps<{
  sessionId: string;
  file: ChangedFile;
  layout: DiffLayout;
  /** The part of the changes shown. */
  range: ReviewRange;
  /** Changes when the change set reloads, so the open file is read again. */
  version: number;
  /** This file's comments. */
  comments: ReviewComment[];
  /** The comment being written or edited here, shown under its lines. */
  composer: {
    /** `new` and `edit` write a draft; `reply` answers in a sent comment's thread. */
    mode: "new" | "edit" | "reply";
    /** The comment edited (its thread is hidden meanwhile) or replied to. */
    commentId: string | null;
    side: CommentSide;
    range: LineRange;
    initialBody: string;
    error: string | null;
    busy: boolean;
  } | null;
}>();
const emit = defineEmits<{
  /** Start a comment on these lines; `snippet` is their text, for the composer. */
  comment: [side: CommentSide, range: LineRange, snippet: string];
  /** Edit an existing comment. */
  open: [comment: ReviewComment];
  delete: [comment: ReviewComment];
  resolve: [comment: ReviewComment];
  /** Answer in a sent comment's thread. */
  reply: [comment: ReviewComment];
  composerSave: [body: string];
  composerDelete: [];
  composerCancel: [];
  /** Show the terminal, where an answer that missed its thread went. */
  openTerminal: [];
}>();

const host = ref<HTMLElement | null>(null);
const diff = ref<FileDiff | null>(null);
const error = ref<string | null>(null);
// Monaco objects aren't made reactive (design doc §5.5).
const monaco = shallowRef<typeof Monaco | null>(null);
const editor = shallowRef<Monaco.editor.IStandaloneDiffEditor | null>(null);
let models: Monaco.editor.ITextModel[] = [];
let latest = 0;

/**
 * Per side: the hover "+" decoration, comment markers, and the comment cards. A card is
 * an overlay widget placed over an empty view zone that keeps room for it under the
 * lines: a view zone scrolls sideways with the code and Monaco takes mouse presses in
 * it, while an overlay widget fits the pane and takes clicks like the find box does.
 */
interface SideState {
  side: CommentSide;
  editor: Monaco.editor.IStandaloneCodeEditor;
  hover: Monaco.editor.IEditorDecorationsCollection;
  markers: Monaco.editor.IEditorDecorationsCollection;
  zones: string[];
  cards: Monaco.editor.IOverlayWidget[];
}
let sides: SideState[] = [];

const theme = () => (isDark.value ? "studio-dark" : "studio-light");
// Set once the editor module has loaded.
let defineThemes: ((accent: string) => void) | null = null;
watch([isDark, accentColors], () => {
  defineThemes?.(accentColors.value.base);
  monaco.value?.editor.setTheme(theme());
});

function startComment(s: SideState, line: number) {
  const model = s.editor.getModel();
  if (!model) return;
  const range = commentRange(line, s.editor.getSelection());
  const snippet = model.getValueInRange({
    startLineNumber: range.startLine,
    startColumn: 1,
    endLineNumber: range.endLine,
    endColumn: model.getLineMaxColumn(range.endLine),
  });
  emit("comment", s.side, range, snippet);
}

function wireSide(m: typeof Monaco, side: CommentSide, ed: Monaco.editor.IStandaloneCodeEditor): SideState {
  const s: SideState = {
    side,
    editor: ed,
    hover: ed.createDecorationsCollection(),
    markers: ed.createDecorationsCollection(),
    zones: [],
    cards: [],
  };
  // A different width wraps the text differently, so the threads are measured again.
  let width = ed.getLayoutInfo().contentWidth;
  ed.onDidLayoutChange((l) => {
    if (l.contentWidth === width) return;
    width = l.contentWidth;
    renderComments();
    if (open?.side === s) fitCard(s.editor, open.node);
  });
  // Monaco only reports the position of zones on screen, so a card whose zone scrolled
  // out of view would stay behind over the code. Hide them all; the next render shows
  // the visible ones again (onDomNodeTop).
  ed.onDidScrollChange((e) => {
    closeMenu();
    if (!e.scrollTopChanged) return;
    s.cards.forEach((w) => (w.getDomNode().style.display = "none"));
    // Hidden elements lose focus, so the composer is moved away instead.
    if (open?.side === s) open.node.style.top = "-100000px";
  });
  const gutter = (t: Monaco.editor.MouseTargetType) =>
    t === m.editor.MouseTargetType.GUTTER_GLYPH_MARGIN ||
    t === m.editor.MouseTargetType.GUTTER_LINE_NUMBERS;
  ed.onMouseMove((e) => {
    const line = e.target.position?.lineNumber;
    if (!line || !gutter(e.target.type)) {
      s.hover.clear();
      return;
    }
    s.hover.set([
      {
        range: new m.Range(line, 1, line, 1),
        options: { glyphMarginClassName: "comment-add-glyph", glyphMarginHoverMessage: { value: "Add a comment" } },
      },
    ]);
  });
  ed.onMouseLeave(() => s.hover.clear());
  ed.onMouseDown((e) => {
    const line = e.target.position?.lineNumber;
    if (line && e.target.type === m.editor.MouseTargetType.GUTTER_GLYPH_MARGIN) startComment(s, line);
  });
  ed.addAction({
    id: "agent-studio.add-comment",
    label: "Add comment",
    contextMenuGroupId: "navigation",
    contextMenuOrder: 0,
    run: (e) => {
      const line = e.getSelection()?.startLineNumber ?? e.getPosition()?.lineNumber;
      if (line) startComment(s, line);
    },
  });
  return s;
}

async function ensureEditor() {
  if (editor.value || !host.value) return;
  const loaded = await import("../monaco");
  if (!host.value || editor.value) return;
  const m = loaded.monaco;
  defineThemes = loaded.defineStudioThemes;
  defineThemes(accentColors.value.base);
  monaco.value = m;
  const ed = m.editor.createDiffEditor(host.value, {
    readOnly: true,
    originalEditable: false,
    automaticLayout: true,
    renderSideBySide: props.layout === "split",
    // Keep the layout the user picked, even in a narrow window.
    useInlineViewWhenSpaceIsLimited: false,
    renderMarginRevertIcon: false,
    renderGutterMenu: false,
    glyphMargin: true,
    scrollBeyondLastLine: false,
    minimap: { enabled: false },
    theme: theme(),
  });
  editor.value = ed;
  sides = [
    wireSide(m, "original", ed.getOriginalEditor()),
    wireSide(m, "modified", ed.getModifiedEditor()),
  ];
}

/** Places a thread across the visible width of the code, left of the scrollbar. */
function fitCard(ed: Monaco.editor.ICodeEditor, card: HTMLElement) {
  const layout = ed.getLayoutInfo();
  card.style.left = `${layout.contentLeft + 8}px`;
  card.style.width = `${Math.max(160, layout.contentWidth - layout.verticalScrollbarWidth - 24)}px`;
}

/**
 * The open composer: a Vue component mounted in an overlay widget over a view zone, like
 * a thread. The zone follows the composer's height as its text box grows.
 */
let open: {
  key: string;
  side: SideState;
  node: HTMLElement;
  widget: Monaco.editor.IOverlayWidget;
  zone: Monaco.editor.IViewZone;
  zoneId: string;
  app: App;
  observer: ResizeObserver;
  state: { error: string | null; busy: boolean };
} | null = null;

const composerKey = (c: NonNullable<typeof props.composer>) =>
  `${c.mode}:${c.side}:${c.commentId ?? "new"}:${c.range.startLine}-${c.range.endLine}`;

function closeComposer() {
  if (!open) return;
  const o = open;
  open = null;
  o.observer.disconnect();
  o.app.unmount();
  o.side.editor.removeOverlayWidget(o.widget);
  o.side.editor.changeViewZones((zones) => zones.removeZone(o.zoneId));
}

/** Opens the composer the props describe (closing any other), or just closes it. */
function renderComposer() {
  closeComposer();
  const c = props.composer;
  const s = sides.find((x) => x.side === c?.side);
  if (!c || !s || !s.editor.getModel()) return;

  const node = document.createElement("div");
  node.style.position = "absolute";
  node.style.visibility = "hidden";
  fitCard(s.editor, node);
  const state = reactive({ error: c.error, busy: c.busy });
  const app = createApp({
    render: () =>
      h(InlineComposer, {
        where: linesLabel(c.range),
        mode: c.mode,
        tone: statusLook(props.comments.find((x) => x.id === c.commentId)?.status ?? "submitted").tone,
        initialBody: c.initialBody,
        error: state.error,
        busy: state.busy,
        onSave: (body: string) => emit("composerSave", body),
        onDelete: () => emit("composerDelete"),
        onCancel: () => emit("composerCancel"),
      }),
  });
  app.mount(node);
  const widget: Monaco.editor.IOverlayWidget = {
    getId: () => "agent-studio.comment-composer",
    getDomNode: () => node,
    getPosition: () => null,
  };
  s.editor.addOverlayWidget(widget);
  const zone: Monaco.editor.IViewZone = {
    afterLineNumber: c.range.endLine,
    ordinal: 1,
    heightInPx: node.offsetHeight + 2 * THREAD_GAP,
    domNode: document.createElement("div"),
    onDomNodeTop: (top) => {
      node.style.top = `${top + THREAD_GAP}px`;
      node.style.visibility = "";
      if (!focused) {
        focused = true;
        // A hidden text box can't take focus, so it's focused once it's first shown.
        const box = node.querySelector("textarea");
        box?.focus({ preventScroll: true });
        box?.setSelectionRange(box.value.length, box.value.length);
      }
    },
  };
  let focused = false;
  let zoneId = "";
  s.editor.changeViewZones((zones) => (zoneId = zones.addZone(zone)));
  const observer = new ResizeObserver(() => {
    const height = node.offsetHeight + 2 * THREAD_GAP;
    if (!open || open.node !== node || height === zone.heightInPx) return;
    zone.heightInPx = height;
    s.editor.changeViewZones((zones) => zones.layoutZone(zoneId));
  });
  observer.observe(node);
  open = { key: composerKey(c), side: s, node, widget, zone, zoneId, app, observer, state };
  s.editor.revealLinesInCenterIfOutsideViewport(c.range.startLine, c.range.endLine + 1);
}

/** Space kept above and below each thread, so it doesn't touch the code. */
const THREAD_GAP = 6;
/** Resolved threads the user has opened again; the rest show as one line. */
const expanded = new Set<string>();

/** Shows each comment as a gutter marker and a card under its last line. */
function renderComments() {
  closeMenu();
  const m = monaco.value;
  if (!m) return;
  for (const s of sides) {
    const mine = props.comments.filter((c) => c.side === s.side);
    const editing = props.composer?.mode === "edit" ? props.composer.commentId : null;
    const shown = mine.filter((c) => c.id !== editing);
    s.markers.set(
      mine.map((c) => ({
        range: new m.Range(c.startLine, 1, c.endLine, 1),
        options: { isWholeLine: true, className: "comment-line", glyphMarginClassName: "comment-glyph" },
      })),
    );
    s.cards.forEach((w) => s.editor.removeOverlayWidget(w));
    s.cards = shown.map((c) => {
      const node = commentCard(c);
      node.style.position = "absolute";
      // Laid out but unseen, so it can be measured; shown once its zone is placed.
      node.style.visibility = "hidden";
      fitCard(s.editor, node);
      const widget: Monaco.editor.IOverlayWidget = {
        getId: () => `agent-studio.comment.${s.side}.${c.id}`,
        getDomNode: () => node,
        // Placed by hand, from the view zone's position.
        getPosition: () => null,
      };
      s.editor.addOverlayWidget(widget);
      return widget;
    });
    // Monaco puts a widget in the page as it's added, so its real height can be read.
    const heights = s.cards.map((w) => w.getDomNode().offsetHeight);
    s.editor.changeViewZones((zones) => {
      s.zones.forEach((id) => zones.removeZone(id));
      s.zones = shown.map((c, i) => {
        const card = s.cards[i].getDomNode();
        return zones.addZone({
          afterLineNumber: c.endLine,
          heightInPx: heights[i] + 2 * THREAD_GAP,
          // Before a composer under the same line, so a reply box sits under its thread.
          ordinal: 0,
          domNode: document.createElement("div"),
          onDomNodeTop: (top) => {
            card.style.top = `${top + THREAD_GAP}px`;
            card.style.display = "";
            card.style.visibility = "";
          },
        });
      });
    });
  }
}

/**
 * A comment card's menu (Edit and Delete for a draft, Resolve for a sent comment), opened
 * by ⋯ or a right-click. Plain DOM on the
 * page body, so the editor's overflow doesn't clip it. One at a time; it closes on a
 * pick, a press elsewhere, Escape, scrolling, or the window losing focus.
 */
let menu: { comment: string; node: HTMLElement } | null = null;

function closeMenu() {
  if (!menu) return;
  menu.node.remove();
  menu = null;
  document.removeEventListener("mousedown", onPressOutside, true);
  document.removeEventListener("keydown", onMenuKey, true);
  window.removeEventListener("blur", closeMenu);
}
function onPressOutside(e: MouseEvent) {
  const t = e.target as Element;
  // Its own ⋯ button toggles it on click; closing here would reopen it.
  if (menu && !menu.node.contains(t) && !t.closest?.(`[data-menu-for="${menu.comment}"]`)) closeMenu();
}
function onMenuKey(e: KeyboardEvent) {
  if (e.key === "Escape") {
    e.stopPropagation();
    closeMenu();
  }
}

/** Opens at (x, y); `alignRight` puts its right edge there instead of its left. */
function showMenu(c: ReviewComment, x: number, y: number, alignRight: boolean) {
  closeMenu();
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
      closeMenu();
      action();
    });
    return b;
  };
  const items: Record<CommentAction, () => HTMLButtonElement> = {
    edit: () => item("Edit", () => emit("open", c)),
    delete: () => item("Delete", () => emit("delete", c), true),
    resolve: () => item("Resolve", () => emit("resolve", c)),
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
  menu = { comment: c.id, node };
  document.addEventListener("mousedown", onPressOutside, true);
  document.addEventListener("keydown", onMenuKey, true);
  window.addEventListener("blur", closeMenu);
}

/**
 * A comment shown under its lines as a review thread: your comment, then the agent's
 * reply once it has answered. A resolved thread folds to one line until opened again.
 * Plain DOM, since it's a Monaco overlay widget.
 */
function commentCard(c: ReviewComment): HTMLElement {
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
  const look = statusLook(c.status);
  const thread = el("div", `thread thread-${look.tone}`);

  // Right-clicking it would otherwise open the webview's own menu.
  thread.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    e.stopPropagation();
    if (commentActions(c.status).length) showMenu(c, e.clientX, e.clientY, false);
  });

  const toggle = (open: boolean) => {
    if (open) expanded.add(c.id);
    else expanded.delete(c.id);
    renderComments();
  };

  if (c.status === "resolved" && !expanded.has(c.id)) {
    const folded = el("button", "thread-folded");
    folded.title = "Show this conversation";
    folded.append(
      el("span", "thread-pill", look.label),
      el("span", "thread-folded-text", c.body.split("\n")[0]),
      el("span", "thread-folded-open", "Show"),
    );
    onPress(folded, () => toggle(true));
    thread.append(folded);
    return thread;
  }

  // One entry: an avatar, a line with the author and what happened, and the text.
  const entry = (who: "you" | "agent", name: string, meta: HTMLElement[], body: string) => {
    const row = el("div", `thread-entry thread-entry-${who}`);
    const avatar = el("span", "thread-avatar", who === "you" ? "You" : ">_");
    avatar.setAttribute("aria-hidden", "true");
    const main = el("div", "thread-main");
    const head = el("div", "thread-head");
    head.append(el("span", "thread-author", name), ...meta);
    main.append(head, el("div", "thread-body", body));
    row.append(avatar, main);
    return { row, head };
  };

  const time = el("span", "thread-time", timeAgo(c.createdAt));
  time.title = new Date(c.createdAt).toLocaleString();
  const meta = [el("span", "thread-pill", look.label), time];
  const pinned = pinnedLabel(c);
  if (pinned) {
    const tag = el("span", "thread-time", pinned);
    tag.title = `Written on commit ${c.textRef?.commit}; the agent gets its line numbers there`;
    meta.push(tag);
  }
  const mine = entry("you", "You", meta, c.body);
  if (commentActions(c.status).length) {
    const more = el("button", "thread-more", "⋯");
    more.title = c.status === "draft" ? "Edit or delete" : "Resolve";
    more.setAttribute("aria-label", more.title);
    more.dataset.menuFor = c.id;
    onPress(more, () => {
      if (menu?.comment === c.id) return closeMenu();
      const r = more.getBoundingClientRect();
      showMenu(c, r.right, r.bottom + 2, true);
    });
    mine.head.append(more);
  } else if (c.status === "resolved") {
    const fold = el("button", "thread-fold", "Hide");
    fold.title = "Fold this resolved conversation";
    onPress(fold, () => toggle(false));
    mine.head.append(fold);
  }
  thread.append(mine.row);

  // The conversation since: the agent's replies and your answers, oldest first.
  for (const [i, m] of c.thread.entries()) {
    const when = el("span", "thread-time", timeAgo(m.createdAt));
    when.title = new Date(m.createdAt).toLocaleString();
    const agent = m.author === "agent";
    const meta = agent && i === 0 && c.label ? [el("span", "thread-time", `replying to ${c.label}`), when] : [when];
    thread.append(entry(agent ? "agent" : "you", agent ? "Agent" : "You", meta, m.body).row);
  }

  if (c.status === "submitted" && c.missedReply) {
    // Nothing blocks silently: the turn ended, so the answer went somewhere else.
    const note = el("div", "thread-waiting thread-missed", "The agent's turn ended without a reply here. ");
    const link = el("button", "thread-link", "Look in the Agent tab");
    onPress(link, () => emit("openTerminal"));
    note.append(link);
    thread.append(note);
  } else if (c.status === "submitted") {
    const text = c.thread.length
      ? "Waiting for the agent's reply."
      : `Sent as ${c.label ?? "part of a review"}. The agent's reply will show here.`;
    thread.append(el("div", "thread-waiting", text));
  }

  const replying = props.composer?.mode === "reply" && props.composer.commentId === c.id;
  if ((c.status === "submitted" || c.status === "addressed") && !replying) {
    const reply = el("button", "thread-reply", "Reply…");
    reply.title = "Answer in this thread; it's sent to the agent right away";
    onPress(reply, () => emit("reply", c));
    thread.append(reply);
  }
  return thread;
}

async function load() {
  const run = ++latest;
  try {
    const d = await api.fileDiff(props.sessionId, props.file.path, props.range);
    if (run !== latest) return;
    diff.value = d;
    error.value = null;
    if (d.binary || d.tooLarge) return;
    await ensureEditor();
    const m = monaco.value;
    if (run !== latest || !m || !editor.value) return;
    const language = languageFor(d.path);
    const next = [
      m.editor.createModel(d.original ?? "", language),
      m.editor.createModel(d.modified ?? "", language),
    ];
    editor.value.setModel({ original: next[0], modified: next[1] });
    models.forEach((model) => model.dispose());
    models = next;
    renderComments();
    renderComposer();
  } catch (e) {
    if (run === latest) error.value = errorMessage(e);
  }
}

onMounted(load);
watch(() => [props.file.path, props.version], load);
watch(() => props.comments, renderComments);
// A different comment, side or lines opens a new composer; an error or busy state only
// updates the open one.
watch(
  () => (props.composer ? composerKey(props.composer) : null),
  (key) => {
    if (key === open?.key) return;
    renderComposer();
    renderComments();
  },
);
watch(
  () => [props.composer?.error, props.composer?.busy] as const,
  ([error, busy]) => {
    if (!open) return;
    open.state.error = error ?? null;
    open.state.busy = busy ?? false;
  },
);
watch(
  () => props.layout,
  (layout) => editor.value?.updateOptions({ renderSideBySide: layout === "split" }),
);
onBeforeUnmount(() => {
  closeMenu();
  closeComposer();
  editor.value?.dispose();
  models.forEach((model) => model.dispose());
});
</script>

<template>
  <div class="relative min-h-0 flex-1">
    <p v-if="error" class="p-6 text-sm text-red-600 dark:text-red-400">{{ error }}</p>
    <p v-else-if="diff?.binary" class="p-6 text-sm text-ink-500">Binary file; no text diff.</p>
    <p v-else-if="diff?.tooLarge" class="p-6 text-sm text-ink-500">
      This file is over 2 MB, too large to show here.
    </p>
    <!-- Kept mounted (just hidden) so the editor survives switching to a binary file. -->
    <div
      ref="host"
      class="absolute inset-0"
      :class="error || diff?.binary || diff?.tooLarge ? 'invisible' : ''"
    />
  </div>
</template>

<style>
/* Monaco decorations and view zones live outside Vue's scoping. Plain styles. */
.comment-add-glyph::before {
  content: "+";
  display: flex;
  height: 100%;
  align-items: center;
  justify-content: center;
  border-radius: 3px;
  background: rgb(37 99 235);
  color: white;
  font-weight: 600;
  cursor: pointer;
}
.comment-glyph::before {
  content: "●";
  display: flex;
  height: 100%;
  align-items: center;
  justify-content: center;
  color: rgb(217 119 6);
  font-size: 10px;
}
.comment-line {
  background: rgb(217 119 6 / 0.08);
}
/*
 * Tooltips on Monaco's buttons (the find box's, for one) only show text, so they let the
 * mouse through. At a UI scale above 100% Monaco places one a few pixels over its button;
 * a pointer there was "on" the tooltip, which closed it, which put the pointer back on the
 * button, which opened it again: a flashing loop that swallowed clicks.
 */
.context-view:has(> .workbench-hover-container),
.context-view:has(> .workbench-hover-container) * {
  pointer-events: none;
}
/*
 * Review threads. Colours come from Monaco's theme where it has one, so a thread sits in
 * the editor in light and dark alike; the status colour marks the thread's edge and pill.
 */
.thread {
  --thread-tone: rgb(154 103 0);
  box-sizing: border-box;
  max-height: 360px;
  overflow: auto;
  border: 1px solid var(--vscode-editorWidget-border, rgb(208 215 222));
  border-left: 3px solid var(--thread-tone);
  border-radius: 6px;
  background: var(--vscode-editorWidget-background, rgb(246 248 250));
  color: var(--vscode-editor-foreground, rgb(31 35 40));
  font-family: "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif;
  font-size: 13px;
  line-height: 1.5;
  cursor: auto;
}
.thread-sent {
  --thread-tone: rgb(9 105 218);
}
.thread-answered {
  --thread-tone: rgb(26 127 55);
}
.thread-done {
  --thread-tone: rgb(110 119 129);
}
.dark .thread {
  --thread-tone: rgb(210 153 34);
}
.dark .thread-sent {
  --thread-tone: rgb(68 147 248);
}
.dark .thread-answered {
  --thread-tone: rgb(63 185 80);
}
.dark .thread-done {
  --thread-tone: rgb(145 152 161);
}
.thread-entry {
  position: relative;
  display: flex;
  gap: 10px;
  padding: 10px 12px;
}
/* The line from your avatar down to the agent's: the reply answers the comment. */
.thread-entry + .thread-entry::before {
  content: "";
  position: absolute;
  top: -10px;
  left: 25px;
  height: 20px;
  border-left: 2px solid var(--vscode-editorWidget-border, rgb(208 215 222));
}
.thread-entry + .thread-entry {
  border-top: 1px solid var(--vscode-editorWidget-border, rgb(208 215 222));
}
.thread-avatar {
  display: flex;
  flex: none;
  width: 28px;
  height: 28px;
  align-items: center;
  justify-content: center;
  border-radius: 50%;
  background: var(--thread-tone);
  color: white;
  font-size: 10px;
  font-weight: 600;
}
.thread-entry-agent .thread-avatar {
  border-radius: 7px;
  background: var(--vscode-editor-foreground, rgb(31 35 40));
  color: var(--vscode-editor-background, white);
  font-family: var(--vscode-editor-font-family, monospace);
  font-size: 11px;
}
.thread-main {
  min-width: 0;
  flex: 1;
}
.thread-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px 8px;
}
.thread-author {
  font-weight: 600;
}
.thread-time {
  color: var(--vscode-descriptionForeground, rgb(101 109 118));
  font-size: 12px;
}
.thread-pill {
  padding: 0 7px;
  border: 1px solid var(--thread-tone);
  border-radius: 999px;
  color: var(--thread-tone);
  font-size: 11.5px;
  font-weight: 600;
  line-height: 18px;
}
.thread-body {
  max-width: 80ch;
  margin-top: 2px;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
.thread-more,
.thread-fold {
  margin-left: auto;
  padding: 0 6px;
  border-radius: 4px;
  color: var(--vscode-descriptionForeground, rgb(101 109 118));
  font-size: 12px;
  line-height: 20px;
  cursor: pointer;
}
.thread-more {
  font-size: 16px;
}
.thread-more:hover,
.thread-fold:hover,
.thread-folded:hover .thread-folded-open {
  background: rgb(127 127 127 / 0.18);
  color: var(--vscode-editor-foreground, rgb(31 35 40));
}
.thread-more:focus-visible,
.thread-fold:focus-visible,
.thread-folded:focus-visible {
  outline: 2px solid var(--vscode-focusBorder, rgb(9 105 218));
  outline-offset: -2px;
}
.thread-waiting {
  padding: 6px 12px 8px 50px;
  border-top: 1px dashed var(--vscode-editorWidget-border, rgb(208 215 222));
  color: var(--vscode-descriptionForeground, rgb(101 109 118));
  font-size: 12px;
}
.thread-input {
  box-sizing: border-box;
  display: block;
  width: 100%;
  max-width: 80ch;
  min-height: 64px;
  margin-top: 6px;
  padding: 6px 8px;
  border: 1px solid var(--vscode-input-border, rgb(208 215 222));
  border-radius: 6px;
  background: var(--vscode-input-background, white);
  color: var(--vscode-input-foreground, rgb(31 35 40));
  font: inherit;
  resize: vertical;
}
.thread-input:focus {
  outline: 2px solid var(--vscode-focusBorder, rgb(9 105 218));
  outline-offset: -1px;
}
.thread-error {
  margin-top: 4px;
  color: var(--vscode-errorForeground, rgb(209 36 47));
  font-size: 12px;
}
.thread-actions {
  display: flex;
  max-width: 80ch;
  align-items: center;
  gap: 8px;
  margin-top: 8px;
}
.thread-hint {
  flex: 1;
  color: var(--vscode-descriptionForeground, rgb(101 109 118));
  font-size: 12px;
  text-align: right;
}
.thread-button {
  padding: 3px 12px;
  border: 1px solid var(--vscode-editorWidget-border, rgb(208 215 222));
  border-radius: 6px;
  font-size: 12.5px;
  font-weight: 600;
  cursor: pointer;
}
.thread-button:hover:not(:disabled) {
  background: rgb(127 127 127 / 0.15);
}
.thread-button:disabled {
  cursor: default;
  opacity: 0.5;
}
.thread-button:focus-visible {
  outline: 2px solid var(--vscode-focusBorder, rgb(9 105 218));
  outline-offset: 1px;
}
.thread-button-primary {
  border-color: transparent;
  background: var(--vscode-button-background, rgb(31 136 61));
  color: var(--vscode-button-foreground, white);
}
.thread-button-primary:hover:not(:disabled) {
  background: var(--vscode-button-hoverBackground, rgb(26 127 55));
}
.thread-button-danger {
  color: var(--vscode-errorForeground, rgb(209 36 47));
}
.thread-missed {
  color: var(--vscode-editorWarning-foreground, rgb(154 103 0));
}
.thread-link {
  color: var(--vscode-textLink-foreground, rgb(9 105 218));
  text-decoration: underline;
  cursor: pointer;
}
.thread-reply {
  display: block;
  box-sizing: border-box;
  /* A button doesn't stretch to fill; the width leaves room for both margins. */
  width: calc(100% - 62px);
  max-width: 80ch;
  margin: 0 12px 10px 50px;
  padding: 5px 8px;
  border: 1px solid var(--vscode-input-border, rgb(208 215 222));
  border-radius: 6px;
  background: var(--vscode-input-background, white);
  color: var(--vscode-input-placeholderForeground, rgb(101 109 118));
  text-align: left;
  cursor: text;
}
.thread-reply:hover {
  border-color: var(--vscode-focusBorder, rgb(9 105 218));
}
.thread-reply:focus-visible {
  outline: 2px solid var(--vscode-focusBorder, rgb(9 105 218));
  outline-offset: -1px;
}
/* A reply box reads as the end of the thread above it. */
.thread-reply-box {
  margin-left: 24px;
}
.thread-folded {
  display: flex;
  width: 100%;
  align-items: center;
  gap: 10px;
  padding: 6px 12px;
  text-align: left;
  cursor: pointer;
}
.thread-folded-text {
  min-width: 0;
  flex: 1;
  overflow: hidden;
  color: var(--vscode-descriptionForeground, rgb(101 109 118));
  text-overflow: ellipsis;
  white-space: nowrap;
}
.thread-folded-open {
  padding: 0 6px;
  border-radius: 4px;
  color: var(--vscode-descriptionForeground, rgb(101 109 118));
  font-size: 12px;
  line-height: 20px;
}
.comment-menu {
  position: fixed;
  z-index: 50;
  display: flex;
  min-width: 120px;
  flex-direction: column;
  padding: 4px 0;
  border: 1px solid var(--color-ink-300);
  border-radius: 6px;
  background: white;
  color: var(--color-ink-900);
  box-shadow: 0 4px 12px rgb(0 0 0 / 0.15);
  font-family: ui-sans-serif, system-ui, sans-serif;
  font-size: 12px;
}
.comment-menu-item {
  padding: 4px 12px;
  text-align: left;
  cursor: pointer;
}
.comment-menu-item:hover {
  background: var(--color-ink-100);
}
.comment-menu-danger {
  color: rgb(220 38 38);
}
.dark .comment-menu {
  border-color: var(--color-ink-700);
  background: var(--color-ink-900);
  color: var(--color-ink-100);
}
.dark .comment-menu-item:hover {
  background: var(--color-ink-800);
}
.dark .comment-menu-danger {
  color: rgb(248 113 113);
}
</style>
