<script setup lang="ts">
import { computed, onBeforeUnmount, ref, toRefs } from "vue";
import { api, errorMessage } from "../api";
import { conversation, missedReplies, shownThreads, type ThreadFilter } from "../conversation";
import { commentLook, linesLabel, timeAgo } from "../review";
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
  <div class="conversation min-h-0 flex-1 overflow-y-auto px-5 py-4">
    <div class="mb-4 flex max-w-5xl items-center gap-3">
      <div class="seg shrink-0">
        <button
          v-for="f in (['open', 'all'] as const)"
          :key="f"
          class="hover:text-fg"
          :aria-pressed="filter === f"
          :title="f === 'open' ? 'Hide resolved threads' : 'Show resolved threads too'"
          @click="filter = f"
        >
          {{ f === "open" ? "Open" : "All" }}
        </button>
      </div>
      <p v-if="missed.length" class="text-xs text-warn">
        {{ missed.length }} thread{{ missed.length === 1 ? "" : "s" }} the agent's turn ended without answering.
        <button class="underline" @click="emit('openTerminal')">Look in the Agent tab</button>
      </p>
    </div>
    <p v-if="error" class="mb-3 text-sm text-danger">{{ error }}</p>
    <p v-if="!sections.length" class="py-6 text-center text-xs text-fg-3">
      No reviews or comments yet. Comment on lines in Files, then submit a review.
    </p>
    <section v-for="s in sections" :key="s.key" class="mb-8 max-w-5xl">
      <header class="flex items-baseline gap-2 border-b border-line pb-1.5">
        <h2 class="font-display text-sm font-semibold">{{ s.title }}</h2>
        <span v-if="s.at" class="text-xs text-fg-3" :title="new Date(s.at).toLocaleString()">{{ timeAgo(s.at) }}</span>
        <span class="text-xs text-fg-3">
          · {{ s.threads.length + s.hidden }} comment{{ s.threads.length + s.hidden === 1 ? "" : "s" }}
          <template v-if="s.hidden">({{ s.hidden }} resolved, hidden)</template>
        </span>
      </header>
      <p v-if="s.summary" class="mt-2 text-sm whitespace-pre-wrap">{{ s.summary }}</p>

      <div v-for="c in s.threads" :key="c.id" class="mt-4">
        <div class="mb-1 flex items-center gap-2 text-xs">
          <span v-if="c.label" class="font-mono text-fg-3">{{ c.label }}</span>
          <span class="min-w-0 truncate font-mono" :title="c.filePath">{{ c.filePath }}</span>
          <span class="shrink-0 text-fg-3">{{ c.outdated ? `was ${where(c)}` : where(c) }}</span>
          <span
            v-if="c.outdated"
            class="pill shrink-0"
            title="Its code isn't in the file any more"
          >
            outdated
          </span>
          <span
            v-if="c.status === 'submitted' && c.missedReply"
            class="pill shrink-0 [--tone:var(--color-warn)]"
            title="The agent's turn ended without replying here; its answer may be in the terminal"
          >
            no reply
          </span>
          <button
            v-if="c.status === 'resolved'"
            class="btn btn-sm ml-auto"
            title="Open this thread again"
            @click="act(() => api.reopenComment(c.id))"
          >
            Reopen
          </button>
          <button
            v-if="!c.outdated"
            :class="c.status === 'resolved' ? '' : 'ml-auto'"
            class="btn btn-sm"
            :disabled="!c.viewLines"
            :title="c.viewLines ? 'Open its file in Files at these lines' : 'Not in the changes shown; pick All changes to see it'"
            @click="emit('showInDiff', c)"
          >
            Show in diff
          </button>
        </div>
        <pre
          class="mb-1.5 max-h-40 overflow-auto rounded-control border border-line bg-raised px-2.5 py-1.5 font-mono text-xs"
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
          :tone="commentLook(c).tone"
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
 * The thread cards and the composer take their colours from Monaco's theme variables, which
 * are only set inside the editor. These stand in for them out here, with the same theme roles
 * the editor's theme uses (palette.ts), in both modes.
 */
.conversation {
  --vscode-editorWidget-background: var(--color-overlay);
  --vscode-editorWidget-border: var(--color-line-strong);
  --vscode-editor-foreground: var(--color-fg);
  --vscode-editor-background: var(--color-panel);
  --vscode-descriptionForeground: var(--color-fg-2);
  --vscode-input-background: var(--color-raised);
  --vscode-input-border: var(--color-line-strong);
  --vscode-input-foreground: var(--color-fg);
  --vscode-input-placeholderForeground: var(--color-fg-3);
  --vscode-focusBorder: var(--color-accent);
  --vscode-textLink-foreground: var(--color-run);
  --vscode-editorWarning-foreground: var(--color-warn);
  --vscode-errorForeground: var(--color-danger);
}
</style>
