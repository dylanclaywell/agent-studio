<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { api, errorMessage } from "../api";
import { modeLabel, type Session } from "../types";
import { useSpecs } from "../useSpecs";
import PlanPanel from "./PlanPanel.vue";
import InfoPanel from "./InfoPanel.vue";
import { running, sessionTerminal, startTerminal } from "../terminals";
import OutboxBanner from "./OutboxBanner.vue";
import { ArrowLeft, FileText, GitCompare, Info, Play, Square, SquareTerminal } from "@lucide/vue";

const props = defineProps<{ session: Session }>();
const emit = defineEmits<{ back: []; review: [] }>();

const container = ref<HTMLDivElement | null>(null);
const error = ref<string | null>(null);
const starting = ref(false);
const isRunning = computed(() => running.has(props.session.id));

let observer: ResizeObserver | null = null;

const mode = computed(() => props.session.currentMode ?? props.session.workingMode);

// The Plan panel reloads when the status changes (a turn ended, the agent asked
// something). It opens by itself the first time a spec appears, unless the user has
// opened or closed it.
const spec = useSpecs(
  () => props.session.id,
  () => props.session.status,
);
// One side panel at a time, beside the terminal (which re-fits to the space left).
const panel = ref<"plan" | "info" | null>(null);
let planToggled = false;
watch(
  () => spec.specs.value.length > 0,
  (has) => {
    if (has && !planToggled && panel.value === null) panel.value = "plan";
  },
);
function togglePanel(which: "plan" | "info") {
  if (which === "plan") planToggled = true;
  panel.value = panel.value === which ? null : which;
}
function panelButton(which: "plan" | "info") {
  return panel.value === which
    ? "border-zinc-400 bg-zinc-100 dark:border-zinc-600 dark:bg-zinc-800"
    : "border-zinc-300 hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800";
}

/** A Windows Terminal window in the worktree, for the user's own commands. */
async function openShell() {
  error.value = null;
  try {
    await api.openShell(props.session.id);
  } catch (e) {
    error.value = errorMessage(e);
  }
}

async function start() {
  error.value = null;
  starting.value = true;
  try {
    await startTerminal(props.session.id);
  } catch (e) {
    error.value = errorMessage(e);
  } finally {
    starting.value = false;
  }
}

async function stop() {
  try {
    await api.closeTerminal(props.session.id);
  } catch (e) {
    error.value = errorMessage(e);
  }
}

onMounted(() => {
  const t = sessionTerminal(props.session.id);
  container.value!.appendChild(t.element);
  if (!t.opened) {
    t.term.open(t.element);
    t.opened = true;
  }
  t.fit.fit();
  observer = new ResizeObserver(() => t.fit.fit());
  observer.observe(container.value!);
  t.term.focus();
  if (!isRunning.value) start();
});

onUnmounted(() => {
  observer?.disconnect();
  // The terminal lives on (see terminals.ts); only its element leaves this view.
  const t = sessionTerminal(props.session.id);
  t.element.remove();
});
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col">
    <header class="flex items-center gap-3 border-b border-zinc-200 px-6 py-3 dark:border-zinc-800">
      <button
        class="inline-flex items-center gap-1 rounded px-2 py-1 text-sm hover:bg-zinc-100 dark:hover:bg-zinc-800"
        @click="emit('back')"
      >
        <ArrowLeft class="size-3.5" /> Sessions
      </button>
      <div class="min-w-0 flex-1">
        <h1 class="truncate text-base font-semibold">{{ session.branchName }}</h1>
        <p class="truncate text-xs text-zinc-500">
          <template v-if="starting">Starting…</template>
          <template v-else-if="isRunning">
            {{ session.status }} · {{ mode === "plan" ? "Planning" : modeLabel(mode) }}
          </template>
          <template v-else>Agent not running</template>
        </p>
      </div>
      <button
        v-if="isRunning"
        class="inline-flex shrink-0 items-center gap-1 rounded border border-zinc-300 px-2 py-1 text-xs hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
        title="End the agent's process. Its conversation is kept and resumes next time."
        @click="stop"
      >
        <Square class="size-3.5" /> End agent
      </button>
      <button
        v-else
        class="inline-flex shrink-0 items-center gap-1 rounded bg-zinc-900 px-2 py-1 text-xs text-white disabled:opacity-40 dark:bg-zinc-100 dark:text-zinc-900"
        :disabled="starting"
        @click="start"
      >
        <Play class="size-3.5" /> Start agent
      </button>
      <button
        class="inline-flex shrink-0 items-center gap-1 rounded border border-zinc-300 px-2 py-1 text-xs hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
        title="Open Windows Terminal in the worktree, for your own commands"
        @click="openShell"
      >
        <SquareTerminal class="size-3.5" /> Shell
      </button>
      <button
        class="inline-flex shrink-0 items-center gap-1 rounded border px-2 py-1 text-xs"
        :class="panelButton('plan')"
        title="Show the spec the agent is working from (.claude/specs/ in the worktree)"
        @click="togglePanel('plan')"
      >
        <FileText class="size-3.5" /> Plan<template v-if="spec.specs.value.length"> ({{ spec.specs.value.length }})</template>
      </button>
      <button
        class="inline-flex shrink-0 items-center gap-1 rounded border px-2 py-1 text-xs"
        :class="panelButton('info')"
        title="Session details and settings files"
        @click="togglePanel('info')"
      >
        <Info class="size-3.5" /> Info
      </button>
      <button
        class="inline-flex shrink-0 items-center gap-1 rounded border border-zinc-300 px-2 py-1 text-xs hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
        title="Review the session's changes"
        @click="emit('review')"
      >
        <GitCompare class="size-3.5" /> Review
      </button>
    </header>
    <p v-if="error" class="px-6 py-2 text-sm text-red-600 dark:text-red-400">{{ error }}</p>
    <OutboxBanner :session-id="session.id" />
    <div class="flex min-h-0 flex-1">
      <div class="min-h-0 min-w-0 flex-1 bg-[#0c0c0c] p-2">
        <div ref="container" class="h-full w-full" />
      </div>
      <PlanPanel
        v-if="panel === 'plan'"
        class="w-[40%] max-w-2xl shrink-0"
        :specs="spec.specs.value"
        :selected="spec.selected.value"
        :text="spec.text.value"
        :error="spec.error.value"
        @select="spec.select"
        @refresh="spec.reload"
        @close="togglePanel('plan')"
      />
      <InfoPanel
        v-else-if="panel === 'info'"
        class="w-[40%] max-w-md shrink-0"
        :session="session"
        @close="togglePanel('info')"
      />
    </div>
  </div>
</template>
