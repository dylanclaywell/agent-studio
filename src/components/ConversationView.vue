<script setup lang="ts">
import { computed, onBeforeUnmount, ref, toRefs } from "vue";
import { api, errorMessage } from "../api";
import { conversation, missedReplies, shownThreads, type ThreadFilter } from "../conversation";
import { linesLabel, statusLook, timeAgo } from "../review";
import { reviewPlace } from "../reviewPlace";
import { CommentMenu, type CardOptions } from "../threadCard";
import type { Review, ReviewComment } from "../types";
import InlineComposer from "./InlineComposer.vue";
import ThreadCard from "./ThreadCard.vue";

// The review screen's Conversation view: every review and comment thread of the session,
// oldest first, with the drafts not yet sent last. Threads are answered from here.
const props = defineProps<{ sessionId: string; reviews: Review[]; comments: ReviewComment[] }>();
const emit = defineEmits<{
  /** A comment changed here; the review screen loads them again. */
  changed: [];
  /** Switch to Files at this comment's lines. */
  showInDiff: [comment: ReviewComment];
  openTerminal: [];
}>();

const parts = computed(() => conversation(props.reviews, props.comments));
const filter = ref<ThreadFilter>("open");
/** Threads waiting on an answer that went to the terminal instead. */
const missed = computed(() => missedReplies(props.comments));

/** One heading and its threads: a submitted review or approval, or the drafts. */
interface Section {
  key: string;
  title: string;
  at: string | null;
  summary: string | null;
  threads: ReviewComment[];
  /** Resolved threads the Open filter hides. */
  hidden: number;
}
const sections = computed<Section[]>(() => {
  const section = (key: string, title: string, at: string | null, summary: string | null, all: ReviewComment[]) => {
    const threads = shownThreads(all, filter.value);
    return { key, title, at, summary, threads, hidden: all.length - threads.length };
  };
  const list = parts.value.entries.map((e) =>
    section(e.review.id, e.review.approval ? "Approved" : "Review", e.review.submittedAt, e.review.summary, e.threads),
  );
  const drafts = parts.value.drafts;
  if (drafts.length) list.push(section("drafts", "Drafts not sent yet", null, null, drafts));
  return list;
});

const error = ref<string | null>(null);
async function act(action: () => Promise<unknown>) {
  try {
    await action();
    error.value = null;
    emit("changed");
  } catch (e) {
    error.value = errorMessage(e);
  }
}

/** Replying in a thread, or editing a draft, under its card. Outlives the view. */
const { threadComposer: composer } = toRefs(reviewPlace(props.sessionId));
defineExpose({ composing: computed(() => composer.value !== null) });

function openComposer(c: ReviewComment, mode: "reply" | "edit") {
  composer.value = { id: c.id, mode, body: mode === "edit" ? c.body : "", error: null, busy: false };
}

async function composerAction(action: () => Promise<unknown>) {
  const c = composer.value;
  if (!c) return;
  c.busy = true;
  try {
    await action();
    if (composer.value === c) composer.value = null;
    emit("changed");
  } catch (e) {
    c.error = errorMessage(e);
  } finally {
    c.busy = false;
  }
}

function save(c: ReviewComment, body: string) {
  composerAction(() =>
    composer.value?.mode === "reply" ? api.replyToComment(props.sessionId, c.id, body) : api.editComment(c.id, body),
  );
}

const menu = new CommentMenu();
onBeforeUnmount(menu.close);
/** Resolved threads unfolded here. */
const expanded = ref(new Set<string>());

function options(c: ReviewComment): CardOptions {
  return {
    menu,
    expanded: expanded.value.has(c.id),
    replying: composer.value?.mode === "reply" && composer.value.id === c.id,
    actions: {
      edit: () => openComposer(c, "edit"),
      delete: () => act(() => api.deleteComment(c.id)),
      resolve: () => act(() => api.resolveComment(c.id)),
    },
    toggle: (open) => {
      const next = new Set(expanded.value);
      if (open) next.add(c.id);
      else next.delete(c.id);
      expanded.value = next;
    },
    reply: () => openComposer(c, "reply"),
    openTerminal: () => emit("openTerminal"),
  };
}

const isComposing = (c: ReviewComment, mode: "reply" | "edit") =>
  composer.value?.id === c.id && composer.value.mode === mode;

/** Where a comment is: its lines, and the side when it's the original. */
function where(c: ReviewComment): string {
  const lines = linesLabel({ startLine: c.startLine, endLine: c.endLine });
  return c.side === "original" ? `${lines} (original)` : lines;
}
</script>

<template>
  <div class="conversation min-h-0 flex-1 overflow-y-auto px-6 py-4">
    <div class="mb-4 flex max-w-5xl items-center gap-3">
      <div class="flex shrink-0 overflow-hidden rounded border border-ink-300 text-xs dark:border-ink-700">
        <button
          v-for="f in (['open', 'all'] as const)"
          :key="f"
          class="px-2 py-1"
          :class="filter === f ? 'bg-ink-200 dark:bg-ink-700' : 'hover:bg-ink-100 dark:hover:bg-ink-800'"
          :title="f === 'open' ? 'Hide resolved threads' : 'Show resolved threads too'"
          @click="filter = f"
        >
          {{ f === "open" ? "Open" : "All" }}
        </button>
      </div>
      <p v-if="missed.length" class="text-xs text-amber-700 dark:text-amber-400">
        {{ missed.length }} thread{{ missed.length === 1 ? "" : "s" }} the agent's turn ended without answering.
        <button class="underline" @click="emit('openTerminal')">Look in the Agent tab</button>
      </p>
    </div>
    <p v-if="error" class="mb-3 text-sm text-red-600 dark:text-red-400">{{ error }}</p>
    <p v-if="!sections.length" class="py-6 text-center text-xs text-ink-500">
      No reviews or comments yet. Comment on lines in Files, then submit a review.
    </p>
    <section v-for="s in sections" :key="s.key" class="mb-8 max-w-5xl">
      <header class="flex items-baseline gap-2 border-b border-ink-200 pb-1 dark:border-ink-800">
        <h2 class="text-sm font-semibold">{{ s.title }}</h2>
        <span v-if="s.at" class="text-xs text-ink-500" :title="new Date(s.at).toLocaleString()">{{ timeAgo(s.at) }}</span>
        <span class="text-xs text-ink-500">
          · {{ s.threads.length + s.hidden }} comment{{ s.threads.length + s.hidden === 1 ? "" : "s" }}
          <template v-if="s.hidden">({{ s.hidden }} resolved, hidden)</template>
        </span>
      </header>
      <p v-if="s.summary" class="mt-2 text-sm whitespace-pre-wrap">{{ s.summary }}</p>

      <div v-for="c in s.threads" :key="c.id" class="mt-4">
        <div class="mb-1 flex items-center gap-2 text-xs">
          <span v-if="c.label" class="font-mono text-ink-500">{{ c.label }}</span>
          <span class="min-w-0 truncate font-mono" :title="c.filePath">{{ c.filePath }}</span>
          <span class="shrink-0 text-ink-500">{{ c.outdated ? `was ${where(c)}` : where(c) }}</span>
          <span
            v-if="c.outdated"
            class="shrink-0 rounded bg-ink-100 px-1 text-[10px] text-ink-600 dark:bg-ink-800 dark:text-ink-300"
            title="Its code isn't in the file any more"
          >
            outdated
          </span>
          <span
            v-if="c.status === 'submitted' && c.missedReply"
            class="shrink-0 rounded bg-amber-100 px-1 text-[10px] text-amber-800 dark:bg-amber-900 dark:text-amber-200"
            title="The agent's turn ended without replying here; its answer may be in the terminal"
          >
            no reply
          </span>
          <button
            v-if="c.status === 'resolved'"
            class="ml-auto shrink-0 rounded px-1.5 py-0.5 hover:bg-ink-100 dark:hover:bg-ink-800"
            title="Open this thread again"
            @click="act(() => api.reopenComment(c.id))"
          >
            Reopen
          </button>
          <button
            v-if="!c.outdated"
            :class="c.status === 'resolved' ? '' : 'ml-auto'"
            class="shrink-0 rounded px-1.5 py-0.5 hover:bg-ink-100 disabled:opacity-40 dark:hover:bg-ink-800"
            :disabled="!c.viewLines"
            :title="c.viewLines ? 'Open its file in Files at these lines' : 'Not in the changes shown; pick All changes to see it'"
            @click="emit('showInDiff', c)"
          >
            Show in diff
          </button>
        </div>
        <pre
          class="mb-1 max-h-40 overflow-auto rounded border border-ink-200 bg-ink-50 px-2 py-1 font-mono text-xs dark:border-ink-800 dark:bg-ink-950"
        >{{ c.codeSnippet }}</pre>
        <InlineComposer
          v-if="composer && isComposing(c, 'edit')"
          v-model:body="composer.body"
          mode="edit"
          :where="where(c)"
          :error="composer.error"
          :busy="composer.busy"
          @save="(body: string) => save(c, body)"
          @delete="composerAction(() => api.deleteComment(c.id))"
          @cancel="composer = null"
        />
        <ThreadCard v-else :comment="c" :options="options(c)" />
        <InlineComposer
          v-if="composer && isComposing(c, 'reply')"
          v-model:body="composer.body"
          class="mt-1"
          mode="reply"
          :where="where(c)"
          :tone="statusLook(c.status).tone"
          :error="composer.error"
          :busy="composer.busy"
          @save="(body: string) => save(c, body)"
          @cancel="composer = null"
        />
      </div>
    </section>
  </div>
</template>

<style>
/*
 * The thread cards take their colours from Monaco's theme variables, which are only set
 * inside the editor; out here they'd fall back to light colours. These stand in for them.
 */
.dark .conversation {
  --vscode-editorWidget-background: var(--color-ink-900);
  --vscode-editorWidget-border: var(--color-ink-700);
  --vscode-editor-foreground: var(--color-ink-100);
  --vscode-editor-background: var(--color-ink-950);
  --vscode-descriptionForeground: var(--color-ink-400);
  --vscode-input-background: var(--color-ink-950);
  --vscode-input-border: var(--color-ink-700);
  --vscode-input-foreground: var(--color-ink-100);
  --vscode-input-placeholderForeground: var(--color-ink-500);
  --vscode-focusBorder: rgb(68 147 248);
  --vscode-textLink-foreground: rgb(68 147 248);
  --vscode-editorWarning-foreground: rgb(210 153 34);
  --vscode-errorForeground: rgb(248 113 113);
}
</style>
