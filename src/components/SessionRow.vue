<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api } from "../api";
import { progressLine, progressPercent } from "../plan";
import { modeLabel, sessionName, type Session, type SessionStatus, type SliceProgress } from "../types";
import type { AttentionItem, AttentionKind } from "../events";
import { Bot, FolderOpen, GitCompare, SquareTerminal, Trash2 } from "@lucide/vue";

const props = defineProps<{ session: Session; repoName: string | null; items: AttentionItem[] }>();
const emit = defineEmits<{ remove: []; open: []; review: [] }>();

/** Each kind of item: its label and its status colour, which tints the card and the item. */
const KINDS: Record<AttentionKind, { label: string; tone: string }> = {
  PERMISSION: { label: "Permission", tone: "var(--color-warn)" },
  QUESTION: { label: "Question", tone: "var(--color-info)" },
  ERROR: { label: "Error", tone: "var(--color-danger)" },
  FOREIGN_CONVERSATION: { label: "Blocked", tone: "var(--color-danger)" },
  REVIEW_READY: { label: "Ready", tone: "var(--color-ok)" },
};

/** The status pill's colour when nothing is waiting: the agent at work is blue, waiting on
 *  you amber, done green, failed red; idle and the rest stay neutral. */
const STATUS_TONES: Partial<Record<SessionStatus, string>> = {
  PLANNING: "var(--color-run)",
  RUNNING: "var(--color-run)",
  AWAITING_USER: "var(--color-warn)",
  NEEDS_REVIEW: "var(--color-ok)",
  ERROR: "var(--color-danger)",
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

/** Whether the agent is at work, for the pulsing dot by its name. */
const working = computed(() => props.session.status === "RUNNING" || props.session.status === "PLANNING");
/** The pill's colour: the most urgent item waiting, or else the status's own. */
const pillTone = computed(() => urgent.value?.tone ?? STATUS_TONES[props.session.status]);
/** The status as words: "NEEDS_REVIEW" shows as "needs review". */
const statusLabel = computed(() => props.session.status.toLowerCase().replace(/_/g, " "));
</script>

<template>
  <!-- An item waiting tints the card in its status colour (--tone). -->
  <li
    class="card relative px-3.5 py-3"
    :class="
      urgent
        ? '[--card-border:color-mix(in_oklab,var(--tone)_40%,var(--color-line))] [--card-bg:color-mix(in_oklab,var(--tone)_5%,var(--ui-card))] hover:[--card-border:color-mix(in_oklab,var(--tone)_60%,var(--color-line))]'
        : 'hover:[--card-border:var(--color-line-strong)]'
    "
    :style="urgent ? { '--tone': urgent.tone } : undefined"
  >
    <div class="flex items-start gap-3.5">
      <div class="min-w-0 flex-1">
        <div class="flex items-center gap-2">
          <Bot v-if="isPm" class="size-4 shrink-0 text-accent" />
          <span
            v-else-if="working && !urgent"
            class="size-[7px] shrink-0 animate-pulse rounded-full bg-run motion-reduce:animate-none"
            aria-hidden="true"
          />
          <!-- The name's click area covers the whole card: clicking anywhere opens the agent. -->
          <button
            class="truncate text-[13.5px] font-semibold after:absolute after:inset-0 after:rounded-card focus-visible:outline-none focus-visible:after:ring-2 focus-visible:after:ring-accent"
            title="Open the agent"
            @click="emit('open')"
          >
            {{ sessionName(session) }}
          </button>
          <span v-if="session.taskId !== null" class="text-[11.5px] text-fg-3" title="The backlog task it was started from">
            #{{ session.taskId }}
          </span>
          <span class="pill" :style="pillTone ? { '--tone': pillTone } : undefined">{{ statusLabel }}</span>
        </div>
        <div class="mt-0.5 text-[11.5px] text-fg-3">
          <span v-if="repoName">{{ repoName }} · </span>
          <template v-if="isPm">
            Coordinates this repository's work from its main checkout · {{ modeLabel(session.workingMode) }}
          </template>
          <template v-else>
            from {{ session.baseBranch }} · {{ modeLabel(session.workingMode) }} ·
            {{ session.copiedFiles.length }} file{{ session.copiedFiles.length === 1 ? "" : "s" }} copied
          </template>
        </div>
        <div v-if="progress" class="mt-2 flex items-center gap-2.5">
          <div class="min-w-0 flex-1 truncate text-[12.5px] text-fg-2" :title="progressLine(progress)">
            {{ progressLine(progress) }}
          </div>
          <div
            class="h-[5px] w-36 shrink-0 overflow-hidden rounded-full bg-selected"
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
              :class="progress.current ? 'bg-fg-3' : 'bg-ok'"
              :style="{ width: `${progressPercent(progress)}%` }"
            />
          </div>
        </div>
        <div class="mt-1.5 truncate font-mono text-[11px] text-fg-3" :title="session.worktreePath">
          {{ session.worktreePath }}
        </div>
      </div>
      <div class="flex shrink-0 gap-1">
        <button
          v-if="!isPm"
          class="btn btn-sm relative z-10"
          :class="reviewReady && 'btn-primary'"
          @click="emit('review')"
        >
          <GitCompare class="size-3.5" /> Review
        </button>
        <button
          class="btn btn-sm btn-icon relative z-10"
          title="Show folder"
          @click="revealItemInDir(session.worktreePath)"
        >
          <FolderOpen class="size-3.5" /> <span class="sr-only">Show folder</span>
        </button>
        <button
          v-if="!isPm"
          class="btn btn-sm btn-icon btn-danger relative z-10"
          title="Remove"
          @click="emit('remove')"
        >
          <Trash2 class="size-3.5" /> <span class="sr-only">Remove</span>
        </button>
      </div>
    </div>
    <ul v-if="items.length" class="mt-2.5 space-y-1.5">
      <li
        v-for="item in items"
        :key="item.id"
        class="flex items-center gap-2.5 rounded-control bg-[color-mix(in_oklab,var(--tone)_9%,transparent)] px-2.5 py-1.5 text-[12.5px]"
        :style="{ '--tone': KINDS[item.kind].tone }"
      >
        <span class="w-[74px] shrink-0 text-[11.5px] font-semibold text-(color:--tone)">{{ KINDS[item.kind].label }}</span>
        <span class="min-w-0 flex-1 truncate" :title="item.summary">{{ item.summary }}</span>
        <!-- Ready has the card's Review button; the others are answered in the terminal. -->
        <button
          v-if="item.kind !== 'REVIEW_READY'"
          class="btn btn-sm btn-solid relative z-10"
          title="Open the agent's terminal to answer it"
          @click="emit('open')"
        >
          <SquareTerminal class="size-3.5" /> Open terminal
        </button>
      </li>
    </ul>
  </li>
</template>
