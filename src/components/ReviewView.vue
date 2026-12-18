<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, toRefs, watch } from "vue";
import { api, errorMessage } from "../api";
import { now, span } from "../perf";
import type {
  BranchCommit,
  ChangedFile,
  ChangeSet,
  CommentSide,
  Review,
  ReviewComment,
  Session,
} from "../types";
import {
  draftCounts,
  onViewedLines,
  keepRange,
  rangeFromKey,
  rangeKey,
  fileName,
  groupByFolder,
  keepSelection,
  linesLabel,
  reviewCounts,
  saveLayout,
  savedLayout,
  statusLetter,
  totals,
  type DiffLayout,
  type LineRange,
} from "../review";
import { reviewPlace, type Composer } from "../reviewPlace";
import DiffView from "./DiffView.vue";
import ConversationView from "./ConversationView.vue";
import { missedReplies } from "../conversation";
import SubmitReview from "./SubmitReview.vue";
import OutboxBanner from "./OutboxBanner.vue";
import { onSessionEvent } from "../sessionEvents";
import {
  ArrowLeft,
  Check,
  Columns2,
  Ellipsis,
  ExternalLink,
  Files,
  MessagesSquare,
  RefreshCw,
  Rows2,
  Send,
} from "@lucide/vue";
import SessionTabs from "./SessionTabs.vue";
import HeaderMenu, { type HeaderMenuChoice, type HeaderMenuItem } from "./HeaderMenu.vue";
import ResizeHandle from "./ResizeHandle.vue";
import { PANEL_WIDTHS, usePanelWidth } from "../panelWidth";

const filesWidth = usePanelWidth(PANEL_WIDTHS.reviewFiles);

const props = defineProps<{ session: Session }>();
const emit = defineEmits<{ back: []; terminal: [] }>();

// These outlive the view, so the review reopens where it was left. App.vue mounts a new
// view for each session.
const { view, selected, picked, range, composer, setAside, threadComposer, submit } = toRefs(
  reviewPlace(props.session.id),
);

const changes = ref<ChangeSet | null>(null);
const error = ref<string | null>(null);
const loading = ref(false);
// Bumped on each reload so the open diff is read again.
const version = ref(0);
const layout = ref<DiffLayout>(savedLayout());
function setLayout(l: DiffLayout) {
  layout.value = l;
  saveLayout(l);
}
// Only the latest load may update the view; a slower earlier one is dropped.
let latest = 0;

// The part of the changes shown (`range`). Until one is picked, it's the uncommitted
// changes if there are any (the change → review → commit loop), else all of them.
const commits = ref<BranchCommit[]>([]);

function pickRange(key: string) {
  picked.value = rangeFromKey(key);
  composer.value = null;
  reload();
}

async function reload() {
  const run = ++latest;
  loading.value = true;
  const start = now();
  // The comments come with the changes; a load of them started meanwhile is newer.
  const commentsRun = ++latestComments;
  try {
    // A comment being written holds the range it's on, which the default might leave. The
    // backend keeps the picked range, or else that one, while they're on the branch, and
    // falls back from an empty default to all the changes.
    const opened = await api.openReview(props.session.id, picked.value, composer.value ? range.value : null);
    if (run !== latest) return;
    span("review:fetch", start);
    commits.value = opened.commits;
    picked.value = keepRange(picked.value, opened.commits);
    const { range: r, changes: set } = opened;
    const c = composer.value;
    if (c && (rangeKey(r) !== rangeKey(range.value) || !set.files.some((f) => f.path === c.filePath))) {
      // An edit not changed yet is still in its comment.
      if (c.body.trim() && (c.reply || c.body !== c.comment?.body)) setAside.value.push(c);
      composer.value = null;
    }
    range.value = r;
    changes.value = set;
    selected.value = keepSelection(set.files, selected.value);
    version.value += 1;
    error.value = null;
    // Placed on the range's diff by the backend, with the change sets it read for it.
    if (commentsRun === latestComments) {
      comments.value = opened.comments;
      reviews.value = opened.reviews;
    }
    span("review:open", start);
  } catch (e) {
    if (run === latest) error.value = errorMessage(e);
  } finally {
    if (run === latest) loading.value = false;
  }
}

// Review comments: drafts until the review is submitted. Loaded with the session's
// reviews, which the Conversation view groups them under.
const comments = ref<ReviewComment[]>([]);
const reviews = ref<Review[]>([]);
// As with the changes, only the latest load is kept: an earlier one may be for another range.
let latestComments = 0;
async function loadComments() {
  const run = ++latestComments;
  try {
    const [list, sent] = await Promise.all([
      api.listComments(props.session.id, range.value),
      api.listReviews(props.session.id),
    ]);
    if (run !== latestComments) return;
    comments.value = list;
    reviews.value = sent;
  } catch (e) {
    if (run === latestComments) error.value = errorMessage(e);
  }
}
// Outdated comments aren't on a line (the Conversation view lists them). The others show
// where their code is in the range's diff, if it's there.
const fileComments = computed(() =>
  onViewedLines(comments.value.filter((c) => !c.outdated), selected.value),
);
// Resolved ones are done with, so they aren't listed.
const outdated = computed(() => comments.value.filter((c) => c.outdated && c.status !== "resolved"));
const drafts = computed(() => draftCounts(comments.value));
const draftTotal = computed(() => [...drafts.value.values()].reduce((a, b) => a + b, 0));
const counts = computed(() => reviewCounts(comments.value));
const missed = computed(() => missedReplies(comments.value));

// Submitting: the drafts go to the agent as one message. The panel and the composer
// share the space under the diff; opening one closes the other.
/** Shown after a review is sent, until the next comment is started. */
const sent = ref<number | null>(null);

function openSubmit(approve: boolean) {
  composer.value = null;
  // Switching between Submit and Approve keeps the message.
  submit.value = { approve, body: submit.value?.body ?? "", error: null, busy: false };
}

async function submitReview(summary: string) {
  const s = submit.value;
  if (!s) return;
  s.busy = true;
  try {
    const approve = s.approve;
    const res = await api.submitReview(props.session.id, summary.trim() || null, approve);
    if (submit.value === s) submit.value = null;
    // After approving, the user carries on with the agent in its terminal.
    if (approve) {
      emit("terminal");
      return;
    }
    sent.value = res.review.commentIds.length;
    await loadComments();
  } catch (e) {
    s.error = errorMessage(e);
  } finally {
    s.busy = false;
  }
}

function showView(v: "files" | "conversation") {
  if (v !== view.value) threadComposer.value = null;
  view.value = v;
  // A composer belongs to the view it was opened in.
  composer.value = null;
}

// The header gives way in steps as it narrows, as the terminal's does (TerminalView.vue):
// secondary buttons drop to their icons, then move into More, the view switch last.
const ICON_ONLY = "@max-[1020px]/header:sr-only";
const ICON = "hidden size-3.5 @max-[1020px]/header:block";
const ONLY_NARROWEST = "@min-[630px]/header:hidden";
const VIEWS = [
  { id: "files", label: "Files", icon: Files, title: "The changed files and their diffs" },
  {
    id: "conversation",
    label: "Conversation",
    icon: MessagesSquare,
    title: "Every review and comment thread of the session",
  },
] as const;
const LAYOUTS = [
  { id: "split", label: "Split", icon: Columns2, title: "Side by side" },
  { id: "inline", label: "Inline", icon: Rows2, title: "One column, removed lines above added ones" },
] as const;
const missedTitle = computed(() => `${missed.value.length} thread(s) the agent's turn ended without answering`);
const moreChoices = computed<HeaderMenuChoice[]>(() => {
  const views = {
    label: "Show",
    class: ONLY_NARROWEST,
    items: VIEWS.map((v) => ({
      ...v,
      label: v.id === "conversation" && missed.value.length ? `${v.label} (${missed.value.length})` : v.label,
      checked: view.value === v.id,
      run: () => showView(v.id),
    })),
  };
  const layouts = {
    label: "Diff layout",
    items: LAYOUTS.map((l) => ({ ...l, checked: layout.value === l.id, run: () => setLayout(l.id) })),
  };
  return view.value === "files" ? [views, layouts] : [views];
});
const moreItems: HeaderMenuItem[] = [
  { label: "Refresh", title: "Reload the changes", icon: RefreshCw, run: reload },
];

/** Lines DiffView scrolls to once their file is open; `n` tells requests apart. */
const reveal = ref<{ n: number; path: string; side: CommentSide; range: LineRange } | null>(null);
function showInDiff(c: ReviewComment) {
  if (!c.viewLines) return;
  showView("files");
  selected.value = c.filePath;
  reveal.value = {
    n: (reveal.value?.n ?? 0) + 1,
    path: c.filePath,
    side: c.side,
    range: { startLine: c.viewLines[0], endLine: c.viewLines[1] },
  };
}

// The comment being written opens inside the diff under its lines. Outdated comments have
// none there; they're answered and edited in the Conversation view.
const inlineComposer = computed(() => {
  const c = composer.value;
  if (!c || c.filePath !== selected.value || c.comment?.outdated) return null;
  const mode = c.reply ? "reply" : c.comment ? "edit" : "new";
  return {
    mode: mode as "new" | "edit" | "reply",
    commentId: c.comment?.id ?? null,
    side: c.side,
    range: c.range,
    body: c.body,
    error: c.error,
    busy: c.busy,
  };
});

/** Drops a comment that was set aside: its text isn't wanted, or it was saved after all. */
function discardAside(c: Composer) {
  setAside.value = setAside.value.filter((x) => x !== c);
}
/** The set-aside comment last copied, whose button says so. */
const copied = ref<Composer | null>(null);
async function copyAside(c: Composer) {
  try {
    await navigator.clipboard.writeText(c.body);
    copied.value = c;
  } catch (e) {
    error.value = errorMessage(e);
  }
}

/** Opens a composer in place of any other. Asking for the one already open keeps its text. */
function openComposer(next: Omit<Composer, "body" | "error" | "busy">, body = "") {
  submit.value = null;
  const c = composer.value;
  if (
    c &&
    c.reply === next.reply &&
    c.comment?.id === next.comment?.id &&
    c.filePath === next.filePath &&
    c.side === next.side &&
    c.range.startLine === next.range.startLine &&
    c.range.endLine === next.range.endLine
  ) {
    return;
  }
  composer.value = { ...next, body, error: null, busy: false };
}

function startComment(side: CommentSide, range: LineRange) {
  if (!selected.value) return;
  sent.value = null;
  openComposer({ reply: false, comment: null, filePath: selected.value, side, range });
}

function openComment(c: ReviewComment) {
  const range = { startLine: c.startLine, endLine: c.endLine };
  openComposer({ reply: false, comment: c, filePath: c.filePath, side: c.side, range }, c.body);
}

async function composerAction(action: () => Promise<unknown>) {
  const c = composer.value;
  if (!c) return;
  c.busy = true;
  try {
    await action();
    if (composer.value === c) composer.value = null;
    discardAside(c);
    await loadComments();
  } catch (e) {
    c.error = errorMessage(e);
  } finally {
    c.busy = false;
  }
}

function saveComment(body: string) {
  const c = composer.value;
  if (!c) return;
  if (c.reply && c.comment) {
    const id = c.comment.id;
    composerAction(() => api.replyToComment(props.session.id, id, body));
    return;
  }
  composerAction(() =>
    c.comment
      ? api.editComment(c.comment.id, body)
      : api.addComment(props.session.id, { filePath: c.filePath, side: c.side, ...c.range, body }, range.value),
  );
}

function deleteComment() {
  const c = composer.value?.comment;
  if (c) composerAction(() => api.deleteComment(c.id));
}

/** Opens a reply under a sent comment's thread. */
function startReply(c: ReviewComment) {
  const range = { startLine: c.startLine, endLine: c.endLine };
  openComposer({ reply: true, comment: c, filePath: c.filePath, side: c.side, range });
}

async function resolveComment(c: ReviewComment) {
  try {
    await api.resolveComment(c.id);
    await loadComments();
  } catch (e) {
    error.value = errorMessage(e);
  }
}

// The agent's replies show as it makes them, and a turn's end marks the comments it
// answered (both saved before the event).
const stopListening = onSessionEvent((e) => {
  if ((e.name === "review-reply" || e.name === "session-turn") && e.sessionId === props.session.id) loadComments();
});
onBeforeUnmount(stopListening);

/** Deleted from a card's menu. Closes the composer if it was editing that comment. */
async function deleteFromCard(c: ReviewComment) {
  try {
    await api.deleteComment(c.id);
    if (composer.value?.comment?.id === c.id) composer.value = null;
    await loadComments();
  } catch (e) {
    error.value = errorMessage(e);
  }
}

// A composer belongs to one file.
watch(selected, (path) => {
  if (composer.value && composer.value.filePath !== path) composer.value = null;
});

onMounted(reload);
// A save started before the review was closed refreshes only the closed one, so when it
// finishes the comments are loaded here too.
const saving = () => [composer.value, threadComposer.value, submit.value].some((w) => w?.busy);
if (saving()) watch(saving, () => loadComments(), { once: true });
// A load still running must not change the place under a review opened since.
onBeforeUnmount(() => latest++);
// A turn ending (or any status change) may have changed files.
watch(() => props.session.status, reload);

const groups = computed(() => groupByFolder(changes.value?.files ?? []));
const sum = computed(() => totals(changes.value?.files ?? []));
const current = computed(() => changes.value?.files.find((f) => f.path === selected.value) ?? null);

// Opening a file in VS Code: the worktree's copy, in the worktree's window. The open
// file goes to the cursor's line; one opened from the list goes where VS Code left it.
const diffView = ref<InstanceType<typeof DiffView> | null>(null);
function vsCodeTitle(f: ChangedFile, atCursor: boolean): string {
  if (f.status === "deleted") return "Deleted in these changes, so there's nothing to open";
  return (
    `Open the worktree's copy in VS Code${atCursor ? " at the cursor's line" : ""}. ` +
    "Edits made there become uncommitted changes, which the agent can overwrite."
  );
}
async function openInVsCode(f: ChangedFile) {
  if (f.status === "deleted") return;
  const line = f.path === selected.value ? (diffView.value?.cursorLine() ?? null) : null;
  try {
    await api.openInVsCode(props.session.id, f.path, line);
  } catch (e) {
    error.value = errorMessage(e);
  }
}

const STATUS_COLORS: Record<string, string> = {
  A: "text-emerald-600 dark:text-emerald-400",
  U: "text-emerald-600 dark:text-emerald-400",
  M: "text-amber-600 dark:text-amber-400",
  R: "text-sky-600 dark:text-sky-400",
  D: "text-red-600 dark:text-red-400",
  "!": "text-red-600 dark:text-red-400",
};
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col">
    <!-- Above the content below (isolated, for the editor's own z-indexes), so the menu covers it. -->
    <div class="@container/header relative z-1 shrink-0">
    <header
      class="flex items-center gap-3 border-b border-ink-200 px-6 py-3 @max-[830px]/header:gap-2 @max-[830px]/header:px-3 dark:border-ink-800"
    >
      <button
        class="inline-flex min-h-7 shrink-0 items-center gap-1 rounded px-2 py-1 text-sm hover:bg-ink-100 dark:hover:bg-ink-800"
        title="Back to the sessions list"
        @click="emit('back')"
      >
        <ArrowLeft class="size-3.5" /> <span class="@max-[890px]/header:sr-only">Sessions</span>
      </button>
      <SessionTabs current="review" @agent="emit('terminal')" />
      <div class="min-w-0 flex-1">
        <h1 class="truncate text-base font-semibold">
          <span class="@max-[740px]/header:sr-only">Review · </span>{{ session.branchName }}
        </h1>
        <p class="truncate text-xs text-ink-500">
          {{ session.status }} ·
          <template v-if="range.kind === 'uncommitted'">uncommitted, against HEAD</template>
          <template v-else-if="range.kind === 'commit'">one commit, against its parent</template>
          <template v-else>against {{ session.baseBranch }}</template>
          <template v-if="changes">
            <template v-if="range.kind === 'all'">(merge base {{ changes.mergeBase.slice(0, 8) }})</template>
            · {{ changes.files.length }}
            file{{ changes.files.length === 1 ? "" : "s" }}
            <span class="text-emerald-600 dark:text-emerald-400">+{{ sum.additions }}</span>
            <span class="text-red-600 dark:text-red-400">−{{ sum.deletions }}</span>
            <template v-if="draftTotal">
              · {{ draftTotal }} draft comment{{ draftTotal === 1 ? "" : "s" }}
            </template>
            <template v-if="outdated.length"> ({{ outdated.length }} outdated)</template>
          </template>
        </p>
      </div>
      <div
        class="flex shrink-0 overflow-hidden rounded border border-ink-300 text-xs @max-[630px]/header:hidden dark:border-ink-700"
      >
        <button
          v-for="v in VIEWS"
          :key="v.id"
          class="inline-flex min-h-6 items-center gap-1 px-2 py-1"
          :class="view === v.id ? 'bg-ink-200 dark:bg-ink-700' : 'hover:bg-ink-100 dark:hover:bg-ink-800'"
          :title="v.title"
          :aria-pressed="view === v.id"
          @click="showView(v.id)"
        >
          <component :is="v.icon" :class="ICON" /> <span :class="ICON_ONLY">{{ v.label }}</span>
          <span
            v-if="v.id === 'conversation' && missed.length"
            class="rounded bg-amber-100 px-1 text-[10px] leading-4 text-amber-800 dark:bg-amber-900 dark:text-amber-200"
            :title="missedTitle"
          >
            {{ missed.length }}
          </span>
        </button>
      </div>
      <div
        v-if="view === 'files'"
        class="flex shrink-0 overflow-hidden rounded border border-ink-300 text-xs @max-[830px]/header:hidden dark:border-ink-700"
      >
        <button
          v-for="l in LAYOUTS"
          :key="l.id"
          class="inline-flex min-h-6 items-center gap-1 px-2 py-1"
          :class="layout === l.id ? 'bg-ink-200 dark:bg-ink-700' : 'hover:bg-ink-100 dark:hover:bg-ink-800'"
          :title="l.title"
          :aria-pressed="layout === l.id"
          @click="setLayout(l.id)"
        >
          <component :is="l.icon" :class="ICON" /> <span :class="ICON_ONLY">{{ l.label }}</span>
        </button>
      </div>
      <button
        class="inline-flex shrink-0 items-center gap-1 rounded bg-accent font-medium hover:bg-accent-strong px-2 py-1 text-xs text-accent-ink disabled:opacity-40"
        :disabled="!counts.toSend || submit?.busy"
        :title="counts.toSend ? 'Send the draft comments to the agent as one message' : 'No draft comments to send'"
        @click="openSubmit(false)"
      >
        <Send class="size-3.5" /> Submit review<template v-if="counts.toSend"> ({{ counts.toSend }})</template>
      </button>
      <button
        class="inline-flex shrink-0 items-center gap-1 rounded border border-emerald-400 px-2 py-1 text-xs text-emerald-700 hover:bg-emerald-50 disabled:opacity-40 dark:border-emerald-700 dark:text-emerald-400 dark:hover:bg-emerald-950"
        :disabled="submit?.busy"
        title="Tell the agent the changes are approved (any drafts go with it as suggestions)"
        @click="openSubmit(true)"
      >
        <Check class="size-3.5" /> Approve
      </button>
      <button
        class="inline-flex min-h-6.5 shrink-0 items-center gap-1 rounded border border-ink-300 px-2 py-1 text-xs hover:bg-ink-100 disabled:opacity-50 @max-[830px]/header:hidden dark:border-ink-700 dark:hover:bg-ink-800"
        :disabled="loading"
        title="Reload the changes"
        @click="reload"
      >
        <RefreshCw class="size-3.5" /> <span :class="ICON_ONLY">Refresh</span>
      </button>
      <HeaderMenu
        class="@min-[830px]/header:hidden"
        label="More"
        title="More: how the changes are shown, refresh"
        :icon="Ellipsis"
        icon-only
        :choices="moreChoices"
        :items="moreItems"
        :badge="missed.length ? { text: String(missed.length), title: missedTitle, class: ONLY_NARROWEST } : undefined"
      />
    </header>
    </div>

    <p v-if="error" class="px-6 py-3 text-sm text-red-600 dark:text-red-400">{{ error }}</p>
    <p
      v-if="sent !== null"
      class="flex items-center gap-2 border-b border-ink-200 px-6 py-2 text-xs dark:border-ink-800"
    >
      <span class="flex-1">
        Review submitted with {{ sent }} comment{{ sent === 1 ? "" : "s" }}. It goes to the agent
        (see the Agent tab); replies show up on the comments here.
      </span>
      <button class="rounded px-2 py-0.5 hover:bg-ink-100 dark:hover:bg-ink-800" @click="sent = null">
        Dismiss
      </button>
    </p>

    <div
      v-for="(c, i) in setAside"
      :key="i"
      class="flex items-start gap-2 border-b border-ink-200 px-6 py-2 text-xs dark:border-ink-800"
    >
      <div class="min-w-0 flex-1">
        <p class="text-amber-700 dark:text-amber-400">
          Your unsaved {{ c.reply ? "reply" : "comment" }} on {{ c.filePath }}, {{ linesLabel(c.range) }}, has no place
          any more: the file is no longer in the changes it was written on.
        </p>
        <p class="mt-1 max-h-32 overflow-y-auto whitespace-pre-wrap select-text">{{ c.body }}</p>
      </div>
      <button class="rounded px-2 py-0.5 hover:bg-ink-100 dark:hover:bg-ink-800" @click="copyAside(c)">
        {{ copied === c ? "Copied" : "Copy" }}
      </button>
      <button class="rounded px-2 py-0.5 hover:bg-ink-100 dark:hover:bg-ink-800" @click="discardAside(c)">
        Discard
      </button>
    </div>

    <OutboxBanner :session-id="session.id" />

    <div v-if="view === 'conversation'" class="isolate flex min-h-0 flex-1 flex-col">
      <ConversationView
        :session-id="session.id"
        :reviews="reviews"
        :comments="comments"
        @changed="loadComments"
        @show-in-diff="showInDiff"
        @open-terminal="emit('terminal')"
      />
      <SubmitReview
        v-if="submit"
        v-model:summary="submit.body"
        :approve="submit.approve"
        :to-send="counts.toSend"
        :outdated="counts.outdated"
        :error="submit.error"
        :busy="submit.busy"
        @submit="submitReview"
        @cancel="submit = null"
      />
    </div>
    <div v-else class="isolate flex min-h-0 flex-1">
      <div
        class="flex shrink-0 flex-col border-r border-ink-200 dark:border-ink-800"
        :style="{ width: `${filesWidth.width.value}px`, maxWidth: 'calc(100% - 20rem)' }"
      >
      <div class="border-b border-ink-200 px-3 py-2 dark:border-ink-800">
        <select
          class="w-full truncate rounded border border-ink-300 bg-transparent px-1.5 py-1 text-xs dark:border-ink-700"
          :value="rangeKey(range)"
          title="Which changes to show"
          @change="pickRange(($event.target as HTMLSelectElement).value)"
        >
          <option value="all">All changes</option>
          <option value="uncommitted">Uncommitted changes</option>
          <optgroup v-if="commits.length" label="Commits">
            <option v-for="c in commits" :key="c.sha" :value="`commit:${c.sha}`">
              {{ c.shortSha }} {{ c.subject }}
            </option>
          </optgroup>
        </select>
      </div>
      <nav class="min-h-0 flex-1 overflow-y-auto py-2 text-sm">
        <p v-if="changes && changes.files.length === 0" class="px-4 py-6 text-center text-xs text-ink-500">
          <template v-if="range.kind === 'uncommitted'">No uncommitted changes.</template>
          <template v-else-if="range.kind === 'commit'">This commit changes no files.</template>
          <template v-else>No changes against {{ session.baseBranch }} yet.</template>
        </p>
        <div v-for="g in groups" :key="g.folder" class="mb-1">
          <div v-if="g.folder" class="truncate px-4 pt-2 pb-0.5 text-[11px] text-ink-500" :title="g.folder">
            {{ g.folder }}/
          </div>
          <div
            v-for="f in g.files"
            :key="f.path"
            class="group flex items-center pr-1"
            :class="
              f.path === selected
                ? 'bg-ink-200 dark:bg-ink-800'
                : 'hover:bg-ink-100 dark:hover:bg-ink-900'
            "
          >
            <button
              class="flex min-w-0 flex-1 items-center gap-2 py-0.5 pl-4 pr-1 text-left"
              :title="f.oldPath ? `${f.oldPath} → ${f.path}` : f.path"
              @click="selected = f.path"
            >
              <span class="w-3 shrink-0 font-mono text-xs" :class="STATUS_COLORS[statusLetter(f)]">
                {{ statusLetter(f) }}
              </span>
              <span class="min-w-0 flex-1 truncate" :class="f.status === 'deleted' ? 'line-through opacity-70' : ''">
                {{ fileName(f.path) }}
              </span>
              <span
                v-if="drafts.get(f.path)"
                class="shrink-0 rounded bg-amber-100 px-1 text-[10px] text-amber-800 dark:bg-amber-900 dark:text-amber-200"
                :title="`${drafts.get(f.path)} draft comment(s)`"
              >
                {{ drafts.get(f.path) }}
              </span>
              <span v-if="f.binary" class="shrink-0 text-[11px] text-ink-500">binary</span>
              <span v-else class="shrink-0 font-mono text-[11px]">
                <span class="text-emerald-600 dark:text-emerald-400">+{{ f.additions }}</span>
                <span class="ml-1 text-red-600 dark:text-red-400">−{{ f.deletions }}</span>
              </span>
            </button>
            <button
              v-if="f.status !== 'deleted'"
              class="shrink-0 rounded p-0.5 opacity-0 group-hover:opacity-100 focus-visible:opacity-100 hover:bg-ink-300 dark:hover:bg-ink-700"
              :title="vsCodeTitle(f, false)"
              :aria-label="`Open ${f.path} in VS Code`"
              @click="openInVsCode(f)"
            >
              <ExternalLink class="size-3.5" />
            </button>
            <span v-else class="w-[18px] shrink-0" />
          </div>
        </div>
      </nav>
      </div>
      <ResizeHandle
        v-model="filesWidth.width.value"
        :spec="PANEL_WIDTHS.reviewFiles"
        panel="left"
        @commit="filesWidth.save"
      />

      <section class="flex min-w-0 flex-1 flex-col">
        <template v-if="current">
          <div class="flex items-center gap-2 border-b border-ink-200 px-4 py-1 dark:border-ink-800">
            <p class="min-w-0 flex-1 truncate font-mono text-xs">
              <template v-if="current.oldPath">{{ current.oldPath }} → </template>{{ current.path }}
            </p>
            <button
              class="inline-flex shrink-0 items-center gap-1 rounded px-1.5 py-0.5 text-xs hover:bg-ink-100 disabled:opacity-40 dark:hover:bg-ink-800"
              :disabled="current.status === 'deleted'"
              :title="vsCodeTitle(current, true)"
              @click="openInVsCode(current)"
            >
              <ExternalLink class="size-3.5" /> Open in VS Code
            </button>
          </div>
          <DiffView
            ref="diffView"
            :session-id="session.id"
            :file="current"
            :range="range"
            :sides="changes!"
            :layout="layout"
            :version="version"
            :comments="fileComments"
            :reveal="reveal"
            @comment="startComment"
            @open="openComment"
            @delete="deleteFromCard"
            @resolve="resolveComment"
            @reply="startReply"
            @open-terminal="emit('terminal')"
            :composer="inlineComposer"
            @composer-input="(body: string) => composer && (composer.body = body)"
            @composer-save="saveComment"
            @composer-delete="deleteComment"
            @composer-cancel="composer = null"
          />
        </template>
        <p v-else-if="changes && changes.files.length" class="p-6 text-xs text-ink-500">Pick a file.</p>
        <SubmitReview
          v-if="submit"
          class="mt-auto"
          v-model:summary="submit.body"
          :approve="submit.approve"
          :to-send="counts.toSend"
          :outdated="counts.outdated"
          :error="submit.error"
          :busy="submit.busy"
          @submit="submitReview"
          @cancel="submit = null"
        />
      </section>
    </div>
  </div>
</template>
