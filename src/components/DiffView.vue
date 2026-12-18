<script setup lang="ts">
import { computed, createApp, h, onBeforeUnmount, onMounted, reactive, ref, shallowRef, watch, type App } from "vue";
import InlineComposer from "./InlineComposer.vue";
import type * as Monaco from "monaco-editor";
import { api, errorMessage } from "../api";
import { now, span } from "../perf";
import { loadMonaco } from "../monacoLoader";
import { accentColors, isDark } from "../settings";
import {
  commentLook,
  commentRange,
  languageFor,
  linesLabel,
  modifiedLine,
  rangeKey,
  type DiffLayout,
  type LineRange,
} from "../review";
import { CommentMenu, commentCard } from "../threadCard";
import { ThreadScroll } from "../threadScroll";
import type { ChangedFile, ChangeSet, CommentSide, FileDiff, ReviewComment, ReviewRange } from "../types";
import { keepWheelInside } from "../wheelInside";

const props = defineProps<{
  sessionId: string;
  file: ChangedFile;
  layout: DiffLayout;
  /** The part of the changes shown. */
  range: ReviewRange;
  /** The sides of the change set `file` is in, which the file is read from. */
  sides: Pick<ChangeSet, "from" | "to">;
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
    /** Its text, kept by the review screen as it's typed. */
    body: string;
    error: string | null;
    busy: boolean;
  } | null;
  /** Lines to scroll to (in this range's diff) once their file is shown; `n` tells requests apart. */
  reveal?: { n: number; path: string; side: CommentSide; range: LineRange } | null;
}>();
const emit = defineEmits<{
  /** Start a comment on these lines. */
  comment: [side: CommentSide, range: LineRange];
  /** Edit an existing comment. */
  open: [comment: ReviewComment];
  delete: [comment: ReviewComment];
  resolve: [comment: ReviewComment];
  /** Answer in a sent comment's thread. */
  reply: [comment: ReviewComment];
  composerInput: [body: string];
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
// Which file (in which range) is shown, and which is being read. While they differ, the
// last file's diff stays up but takes no clicks, so a quick switch (most take ~80 ms)
// doesn't flash a message. A slow one hides it behind a loading message after a moment,
// rather than leave another file's diff under this file's name. A reload of the same
// file keeps it up throughout.
const shown = ref<string | null>(null);
const pending = ref<string | null>(null);
const switching = computed(() => pending.value !== shown.value);
const SLOW_SWITCH_MS = 250;
const slow = ref(false);
let slowTimer: ReturnType<typeof setTimeout> | undefined;
watch(switching, (on) => {
  clearTimeout(slowTimer);
  slow.value = false;
  if (on) slowTimer = setTimeout(() => (slow.value = true), SLOW_SWITCH_MS);
});
// With nothing shown yet there's no diff to keep up.
const loading = computed(() => switching.value && (slow.value || shown.value === null));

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
/** The side the cursor was last placed on. */
let cursorSide: CommentSide = "modified";

/**
 * The worktree-side line the cursor or selection starts on: a line picked on the
 * original side is mapped across the diff. Null when no text diff is shown.
 */
function cursorLine(): number | null {
  const s = sides.find((x) => x.side === cursorSide);
  if (!s?.editor.getModel() || loading.value || !editor.value) return null;
  const line = s.editor.getSelection()?.startLineNumber ?? s.editor.getPosition()?.lineNumber ?? 1;
  return s.side === "modified" ? line : modifiedLine(line, editor.value.getLineChanges() ?? []);
}
defineExpose({ cursorLine });

const theme = () => (isDark.value ? "studio-dark" : "studio-light");
// Set once the editor module has loaded.
let defineThemes: ((accent: string) => void) | null = null;
watch([isDark, accentColors], () => {
  defineThemes?.(accentColors.value.base);
  monaco.value?.editor.setTheme(theme());
});

function startComment(s: SideState, line: number) {
  // The diff up while switching is the last file's, so its lines aren't this file's.
  if (switching.value || !s.editor.getModel()) return;
  emit("comment", s.side, commentRange(line, s.editor.getSelection()));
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
    menu.close();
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
  ed.onDidFocusEditorText(() => (cursorSide = side));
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
  const loaded = await loadMonaco();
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
  state: { body: string; error: string | null; busy: boolean };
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
  const c = props.composer;
  // A reload of the diff draws the same composer again, perhaps mid-sentence.
  const typing = c && open?.key === composerKey(c) ? open.node.querySelector("textarea") : null;
  const caret = typing && ([typing.selectionStart, typing.selectionEnd] as const);
  closeComposer();
  const s = sides.find((x) => x.side === c?.side);
  if (!c || !s || !s.editor.getModel()) return;

  const node = document.createElement("div");
  node.style.position = "absolute";
  node.style.visibility = "hidden";
  keepWheelInside(node);
  fitCard(s.editor, node);
  const state = reactive({ body: c.body, error: c.error, busy: c.busy });
  const app = createApp({
    render: () =>
      h(InlineComposer, {
        where: linesLabel(c.range),
        mode: c.mode,
        tone: commentLook(props.comments.find((x) => x.id === c.commentId) ?? { status: "submitted", thread: [] }).tone,
        body: state.body,
        "onUpdate:body": (body: string) => {
          state.body = body;
          emit("composerInput", body);
        },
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
        box?.setSelectionRange(...(caret ?? ([box.value.length, box.value.length] as const)));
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
/** Where each thread was scrolled to, so a redraw puts it back there. */
const scrolls = new ThreadScroll();
/** The open card menu; it closes when the code scrolls or the cards are drawn again. */
const menu = new CommentMenu();

/** Shows each comment as a gutter marker and a card under its last line. */
function renderComments() {
  menu.close();
  const m = monaco.value;
  // The comments are the next file's; they're drawn once its diff is in.
  if (!m || switching.value) return;
  scrolls.keep(props.comments.map((c) => c.id));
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
      const node = threadCard(c);
      keepWheelInside(node);
      node.addEventListener("scroll", () => scrolls.record(c.id, node));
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
    // Laid out but still hidden, so it's back where it was before it's seen.
    s.cards.forEach((w, i) => scrolls.restore(shown[i].id, w.getDomNode()));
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

/** The thread card in this diff: its menu acts on the comment, and folding redraws. */
function threadCard(c: ReviewComment): HTMLElement {
  return commentCard(c, {
    menu,
    expanded: expanded.has(c.id),
    replying: props.composer?.mode === "reply" && props.composer.commentId === c.id,
    actions: {
      edit: () => emit("open", c),
      delete: () => emit("delete", c),
      resolve: () => emit("resolve", c),
    },
    toggle: (open) => {
      if (open) expanded.add(c.id);
      else expanded.delete(c.id);
      renderComments();
    },
    reply: () => emit("reply", c),
    openTerminal: () => emit("openTerminal"),
  });
}

async function load() {
  const run = ++latest;
  const key = `${rangeKey(props.range)}:${props.file.path}`;
  pending.value = key;
  const start = now();
  try {
    const d = await api.fileDiff(props.sessionId, props.file, props.sides);
    if (run !== latest) return;
    let t = span("diff:fetch", start);
    diff.value = d;
    error.value = null;
    if (d.binary || d.tooLarge) {
      shown.value = key;
      return;
    }
    await ensureEditor();
    const m = monaco.value;
    if (run !== latest || !m || !editor.value) return;
    t = span("diff:editor", t);
    const language = languageFor(d.path);
    const next = [
      m.editor.createModel(d.original ?? "", language),
      m.editor.createModel(d.modified ?? "", language),
    ];
    // The diff itself is computed in a worker after the models are set.
    const diffDone = editor.value.onDidUpdateDiff(() => {
      diffDone.dispose();
      if (run === latest) span("diff:computed", t);
    });
    editor.value.setModel({ original: next[0], modified: next[1] });
    models.forEach((model) => model.dispose());
    models = next;
    shown.value = key;
    t = span("diff:models", t);
    renderComments();
    renderComposer();
    revealLines();
    span("diff:comments", t);
    span("diff:load", start);
  } catch (e) {
    if (run !== latest) return;
    error.value = errorMessage(e);
    shown.value = key;
  }
}

/** The last `reveal` request scrolled to, so a reload doesn't scroll back to it. */
let revealed: number | null = null;

/** Scrolls to the lines `reveal` asks for, once, if their file is the one loaded. */
function revealLines() {
  const r = props.reveal;
  if (!r || r.n === revealed || r.path !== diff.value?.path || !editor.value) return;
  const s = sides.find((x) => x.side === r.side);
  if (!s?.editor.getModel()) return;
  revealed = r.n;
  s.editor.revealLinesInCenter(r.range.startLine, r.range.endLine);
}

onMounted(load);
watch(() => props.reveal, revealLines);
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
  clearTimeout(slowTimer);
  menu.close();
  closeComposer();
  editor.value?.dispose();
  models.forEach((model) => model.dispose());
});
</script>

<template>
  <div class="relative min-h-0 flex-1">
    <p v-if="loading" class="p-6 text-sm text-ink-500">Loading {{ file.path }}…</p>
    <p v-else-if="error" class="p-6 text-sm text-red-600 dark:text-red-400">{{ error }}</p>
    <p v-else-if="diff?.binary" class="p-6 text-sm text-ink-500">Binary file; no text diff.</p>
    <p v-else-if="diff?.tooLarge" class="p-6 text-sm text-ink-500">
      This file is over 2 MB, too large to show here.
    </p>
    <!-- Kept mounted so the editor survives switching to a binary file. Hidden with
         display: none, not visibility: Monaco sets visibility: visible on its panes, so
         they would stay over the message, still showing the last file. -->
    <div
      v-show="!(loading || error || diff?.binary || diff?.tooLarge)"
      ref="host"
      data-testid="diff-host"
      class="absolute inset-0"
      :class="{ 'pointer-events-none': switching }"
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
/* A reply box reads as the end of the thread above it. */
.thread-reply-box {
  margin-left: 24px;
}
</style>
