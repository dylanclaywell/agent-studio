<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api } from "../api";
import { progressLine, progressPercent } from "../plan";
import { modeLabel, sessionName, type Session, type SliceProgress } from "../types";
import type { AttentionItem, AttentionKind } from "../events";
import { Bot, FolderOpen, GitCompare, Trash2 } from "@lucide/vue";

const props = defineProps<{ session: Session; repoName: string | null; items: AttentionItem[] }>();
const emit = defineEmits<{ remove: []; open: []; review: [] }>();

/** Each kind of item: its label, the card's left edge, and the label's colour. */
const KINDS: Record<AttentionKind, { label: string; edge: string; text: string }> = {
  PERMISSION: {
    label: "Permission",
    edge: "border-l-amber-400 dark:border-l-amber-500",
    text: "text-amber-700 dark:text-amber-400",
  },
  QUESTION: {
    label: "Question",
    edge: "border-l-sky-400 dark:border-l-sky-500",
    text: "text-sky-700 dark:text-sky-400",
  },
  ERROR: {
    label: "Error",
    edge: "border-l-red-500 dark:border-l-red-500",
    text: "text-red-700 dark:text-red-400",
  },
  FOREIGN_CONVERSATION: {
    label: "Blocked",
    edge: "border-l-red-500 dark:border-l-red-500",
    text: "text-red-700 dark:text-red-400",
  },
  REVIEW_READY: {
    label: "Ready",
    edge: "border-l-emerald-500 dark:border-l-emerald-500",
    text: "text-emerald-700 dark:text-emerald-400",
  },
};

const isPm = computed(() => props.session.kind === "pm");

// The slice the agent is on, from its newest spec. Reloaded when the status changes,
// the same trigger as the Plan panel; only the latest load may set it.
const progress = ref<SliceProgress | null>(null);
let latestLoad = 0;
watch(
  () => [props.session.id, props.session.status] as const,
  async ([id]) => {
    if (isPm.value) return;
    const run = ++latestLoad;
    const p = await api.specProgress(id).catch(() => null);
    if (run === latestLoad) progress.value = p;
  },
  { immediate: true },
);
/** Items arrive most urgent first, so the first one colours the card. */
const urgent = computed(() => (props.items.length ? KINDS[props.items[0].kind] : null));
const reviewReady = computed(() => props.items.some((i) => i.kind === "REVIEW_READY"));

const cardClass = computed(() => [
  isPm.value
    ? "border-accent/40 bg-accent/5 hover:border-accent/70 hover:bg-accent/10"
    : "border-ink-200 bg-white hover:border-ink-300 hover:bg-ink-50 dark:border-ink-800 dark:bg-ink-900 dark:hover:border-ink-600 dark:hover:bg-ink-800",
  urgent.value?.edge ?? (isPm.value ? "border-l-accent" : ""),
]);

const action =
  "relative z-10 inline-flex items-center gap-1 rounded px-2 py-1 text-xs hover:bg-ink-200 dark:hover:bg-ink-700";
</script>

<template>
  <li class="relative rounded-lg border border-l-4 px-4 py-3 shadow-sm transition-colors" :class="cardClass">
    <div class="flex items-start gap-4">
      <div class="min-w-0 flex-1">
        <div class="flex items-center gap-2">
          <Bot v-if="isPm" class="size-4 shrink-0 text-accent" />
          <!-- The name's click area covers the whole card: clicking anywhere opens the agent. -->
          <button
            class="truncate font-medium after:absolute after:inset-0 after:rounded-lg focus-visible:outline-none focus-visible:after:ring-2 focus-visible:after:ring-accent"
            title="Open the agent"
            @click="emit('open')"
          >
            {{ sessionName(session) }}
          </button>
          <span v-if="session.taskId !== null" class="text-xs text-ink-500" title="The backlog task it was started from">
            #{{ session.taskId }}
          </span>
          <span
            class="rounded px-1.5 py-0.5 text-xs"
            :class="urgent ? [urgent.text, 'bg-current/10'] : 'bg-ink-100 text-ink-600 dark:bg-ink-800 dark:text-ink-300'"
          >
            {{ session.status }}
          </span>
        </div>
        <div class="mt-0.5 text-xs text-ink-500">
          <span v-if="repoName">{{ repoName }} · </span>
          <template v-if="isPm">
            Coordinates this repository's work from its main checkout · {{ modeLabel(session.workingMode) }}
          </template>
          <template v-else>
            from {{ session.baseBranch }} · {{ modeLabel(session.workingMode) }} ·
            {{ session.copiedFiles.length }} file{{ session.copiedFiles.length === 1 ? "" : "s" }} copied
          </template>
        </div>
        <div v-if="progress" class="mt-1">
          <div class="truncate text-sm" :title="progressLine(progress)">{{ progressLine(progress) }}</div>
          <div
            class="mt-1 h-1.5 w-full max-w-xs overflow-hidden rounded-full bg-ink-200 dark:bg-ink-700"
            role="progressbar"
            :aria-valuenow="progress.done"
            aria-valuemin="0"
            :aria-valuemax="progress.total"
            :aria-label="`${progress.done} of ${progress.total} slices done`"
          >
            <!-- Not the accent: a user's accent (orange, red) can read as a warning. Done is
                 the same green as "Ready". -->
            <div
              class="h-full rounded-full"
              :class="progress.current ? 'bg-ink-500 dark:bg-ink-400' : 'bg-emerald-500'"
              :style="{ width: `${progressPercent(progress)}%` }"
            />
          </div>
        </div>
        <div class="mt-0.5 truncate font-mono text-xs text-ink-500" :title="session.worktreePath">
          {{ session.worktreePath }}
        </div>
      </div>
      <div class="flex shrink-0 gap-1">
        <button
          v-if="!isPm"
          :class="[action, reviewReady && 'bg-accent font-medium text-accent-ink hover:bg-accent-strong dark:hover:bg-accent-strong']"
          @click="emit('review')"
        >
          <GitCompare class="size-3.5" /> Review
        </button>
        <button :class="action" @click="revealItemInDir(session.worktreePath)">
          <FolderOpen class="size-3.5" /> Show folder
        </button>
        <button
          v-if="!isPm"
          class="relative z-10 inline-flex items-center gap-1 rounded px-2 py-1 text-xs text-red-600 hover:bg-red-50 dark:text-red-400 dark:hover:bg-red-950"
          @click="emit('remove')"
        >
          <Trash2 class="size-3.5" /> Remove
        </button>
      </div>
    </div>
    <ul v-if="items.length" class="mt-2 space-y-1">
      <li v-for="item in items" :key="item.id" class="flex items-baseline gap-2 text-sm">
        <span class="w-20 shrink-0 text-xs font-semibold uppercase" :class="KINDS[item.kind].text">
          {{ KINDS[item.kind].label }}
        </span>
        <span class="min-w-0 flex-1 truncate">{{ item.summary }}</span>
      </li>
    </ul>
  </li>
</template>
