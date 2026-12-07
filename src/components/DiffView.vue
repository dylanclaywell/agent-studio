<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import type * as Monaco from "monaco-editor";
import { api, errorMessage } from "../api";
import {
  cardLines,
  commentActions,
  commentRange,
  languageFor,
  menuPosition,
  type CommentAction,
  type DiffLayout,
  type LineRange,
} from "../review";
import type { ChangedFile, CommentSide, FileDiff, ReviewComment } from "../types";

const props = defineProps<{
  sessionId: string;
  file: ChangedFile;
  layout: DiffLayout;
  /** Changes when the change set reloads, so the open file is read again. */
  version: number;
  /** This file's comments. */
  comments: ReviewComment[];
}>();
const emit = defineEmits<{
  /** Start a comment on these lines; `snippet` is their text, for the composer. */
  comment: [side: CommentSide, range: LineRange, snippet: string];
  /** Edit an existing comment. */
  open: [comment: ReviewComment];
  delete: [comment: ReviewComment];
  resolve: [comment: ReviewComment];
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

const dark = window.matchMedia("(prefers-color-scheme: dark)");
const theme = () => (dark.matches ? "vs-dark" : "vs");
const onScheme = () => monaco.value?.editor.setTheme(theme());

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
  ed.onDidLayoutChange(() => s.cards.forEach((w) => fitCard(s.editor, w.getDomNode())));
  // Monaco only reports the position of zones on screen, so a card whose zone scrolled
  // out of view would stay behind over the code. Hide them all; the next render shows
  // the visible ones again (onDomNodeTop).
  ed.onDidScrollChange((e) => {
    closeMenu();
    if (e.scrollTopChanged) s.cards.forEach((w) => (w.getDomNode().style.display = "none"));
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
  const m = (await import("../monaco")).monaco;
  if (!host.value || editor.value) return;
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

/** Places a card across the visible width of the code, left of the scrollbar. */
function fitCard(ed: Monaco.editor.ICodeEditor, card: HTMLElement) {
  const layout = ed.getLayoutInfo();
  card.style.left = `${layout.contentLeft}px`;
  card.style.width = `${Math.max(120, layout.contentWidth - layout.verticalScrollbarWidth - 16)}px`;
}

/** Shows each comment as a gutter marker and a card under its last line. */
function renderComments() {
  closeMenu();
  const m = monaco.value;
  if (!m) return;
  for (const s of sides) {
    const mine = props.comments.filter((c) => c.side === s.side);
    s.markers.set(
      mine.map((c) => ({
        range: new m.Range(c.startLine, 1, c.endLine, 1),
        options: { isWholeLine: true, className: "comment-line", glyphMarginClassName: "comment-glyph" },
      })),
    );
    s.cards.forEach((w) => s.editor.removeOverlayWidget(w));
    s.cards = mine.map((c) => {
      const node = commentCard(c);
      node.style.position = "absolute";
      node.style.display = "none";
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
    s.editor.changeViewZones((zones) => {
      s.zones.forEach((id) => zones.removeZone(id));
      s.zones = mine.map((c, i) => {
        const card = s.cards[i].getDomNode();
        return zones.addZone({
          afterLineNumber: c.endLine,
          heightInLines: cardLines(c),
          domNode: document.createElement("div"),
          onDomNodeTop: (top) => {
            card.style.top = `${top}px`;
            card.style.display = "";
          },
          onComputedHeight: (height) => {
            card.style.height = `${height}px`;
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

/** A comment shown under its lines: a header (status and a ⋯ menu button) and the text. */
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

  const card = el("div", "comment-card");
  const header = el("div", "comment-card-header");
  const status = c.status === "draft" ? "Draft" : c.status.charAt(0).toUpperCase() + c.status.slice(1);
  header.append(el("span", "comment-card-label", c.label ? `${status} · ${c.label}` : status));
  if (commentActions(c.status).length) {
    const more = el("button", "comment-card-more", "⋯");
    more.title = c.status === "draft" ? "Edit or delete" : "Resolve";
    more.dataset.menuFor = c.id;
    onPress(more, () => {
      if (menu?.comment === c.id) return closeMenu();
      const r = more.getBoundingClientRect();
      showMenu(c, r.right, r.bottom + 2, true);
    });
    header.append(more);
    // The card is outside Monaco's view, so right-clicking it would open the webview's
    // own menu. Open the card's menu instead.
    card.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      e.stopPropagation();
      showMenu(c, e.clientX, e.clientY, false);
    });
  }
  card.append(header, el("div", "comment-card-body", c.body));
  if (c.reply) {
    const reply = el("div", "comment-card-reply");
    reply.append(el("span", "comment-card-reply-label", "Agent: "), c.reply);
    card.append(reply);
  }
  if (c.status === "resolved") card.classList.add("comment-card-resolved");
  return card;
}

async function load() {
  const run = ++latest;
  try {
    const d = await api.fileDiff(props.sessionId, props.file.path);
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
  } catch (e) {
    if (run === latest) error.value = errorMessage(e);
  }
}

onMounted(() => {
  dark.addEventListener("change", onScheme);
  load();
});
watch(() => [props.file.path, props.version], load);
watch(() => props.comments, renderComments);
watch(
  () => props.layout,
  (layout) => editor.value?.updateOptions({ renderSideBySide: layout === "split" }),
);
onBeforeUnmount(() => {
  dark.removeEventListener("change", onScheme);
  closeMenu();
  editor.value?.dispose();
  models.forEach((model) => model.dispose());
});
</script>

<template>
  <div class="relative min-h-0 flex-1">
    <p v-if="error" class="p-6 text-sm text-red-600 dark:text-red-400">{{ error }}</p>
    <p v-else-if="diff?.binary" class="p-6 text-sm text-zinc-500">Binary file; no text diff.</p>
    <p v-else-if="diff?.tooLarge" class="p-6 text-sm text-zinc-500">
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
.comment-card {
  box-sizing: border-box;
  margin-left: 8px;
  padding: 4px 8px;
  overflow: auto;
  border-left: 3px solid rgb(217 119 6);
  /* Opaque: it sits over the editor, in the room its view zone keeps. */
  background: var(--vscode-editor-background, white);
  box-shadow: inset 0 0 0 9999px rgb(127 127 127 / 0.08);
  font-family: ui-sans-serif, system-ui, sans-serif;
  font-size: 12px;
}
.comment-card-header {
  display: flex;
  align-items: center;
  gap: 6px;
}
.comment-card-label {
  flex: 1;
  font-weight: 600;
  text-transform: uppercase;
  font-size: 10px;
  opacity: 0.7;
}
.comment-card-body {
  white-space: pre-wrap;
}
.comment-card-reply {
  margin-top: 4px;
  padding-top: 4px;
  border-top: 1px solid rgb(127 127 127 / 0.25);
  white-space: pre-wrap;
}
.comment-card-reply-label {
  font-weight: 600;
}
.comment-card-resolved {
  border-left-color: rgb(127 127 127 / 0.6);
  opacity: 0.7;
}
.comment-card-more {
  border-radius: 3px;
  padding: 0 6px;
  font-size: 11px;
  cursor: pointer;
}
.comment-card-more:hover {
  background: rgb(127 127 127 / 0.2);
}
.comment-menu {
  position: fixed;
  z-index: 50;
  display: flex;
  min-width: 120px;
  flex-direction: column;
  padding: 4px 0;
  border: 1px solid rgb(212 212 216);
  border-radius: 6px;
  background: white;
  color: rgb(24 24 27);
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
  background: rgb(244 244 245);
}
.comment-menu-danger {
  color: rgb(220 38 38);
}
@media (prefers-color-scheme: dark) {
  .comment-menu {
    border-color: rgb(63 63 70);
    background: rgb(24 24 27);
    color: rgb(244 244 245);
  }
  .comment-menu-item:hover {
    background: rgb(39 39 42);
  }
  .comment-menu-danger {
    color: rgb(248 113 113);
  }
}
</style>
