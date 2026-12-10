<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { api, errorMessage } from "../api";
import { modeLabel, sessionName, type Session } from "../types";
import { useSpecs } from "../useSpecs";
import PlanPanel from "./PlanPanel.vue";
import InfoPanel from "./InfoPanel.vue";
import RunPanel from "./RunPanel.vue";
import ResizeHandle from "./ResizeHandle.vue";
import { PANEL_WIDTHS, usePanelWidth } from "../panelWidth";
import { running, sessionTerminal, startTerminal } from "../terminals";
import OutboxBanner from "./OutboxBanner.vue";
import { ArrowLeft, FileText, FolderOpen, Info, NotebookPen, Play, Rocket, Square, SquareTerminal } from "@lucide/vue";
import SessionTabs from "./SessionTabs.vue";
import OpenMenu, { type OpenItem } from "./OpenMenu.vue";
import { runButtonTitle } from "../runCommands";
import { loadRuns, runStates } from "../runs";
import type { RunCommand } from "../types";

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
// Each side panel keeps its own width; the terminal always keeps at least 20rem.
const planWidth = usePanelWidth(PANEL_WIDTHS.plan);
const infoWidth = usePanelWidth(PANEL_WIDTHS.info);
function sidePanelStyle(width: number) {
  return { width: `${width}px`, maxWidth: "calc(100% - 20rem)" };
}

// Full size shows the plan over the terminal's area, for reading long plans. Leaving it
// gives the keyboard back to the terminal; closing or switching panels leaves it too.
const planFull = ref(false);
function setPlanFull(full: boolean) {
  planFull.value = full;
  if (!full) sessionTerminal(props.session.id).term.focus();
}
watch(panel, (p) => {
  if (p !== "plan" && planFull.value) setPlanFull(false);
});

function panelButton(which: "plan" | "info") {
  return panel.value === which
    ? "border-ink-400 bg-ink-100 dark:border-ink-600 dark:bg-ink-800"
    : "border-ink-300 hover:bg-ink-100 dark:border-ink-700 dark:hover:bg-ink-800";
}

async function report(action: Promise<void>) {
  error.value = null;
  try {
    await action;
  } catch (e) {
    error.value = errorMessage(e);
  }
}

// The repository's dev commands (backlog #22), edited on the repository's page.
const runCommands = ref<RunCommand[]>([]);
watch(
  () => props.session.repoId,
  (repoId) => {
    api.listRunCommands(repoId).then(
      (list) => (runCommands.value = list),
      (e) => (error.value = errorMessage(e)),
    );
  },
  { immediate: true },
);
// Their output is in a panel below the terminal (backlog #27). Run opens it and starts
// every command that isn't running; it stays, collapsible, once any has started.
const runPanelOpen = ref(false);
const runPanel = ref<InstanceType<typeof RunPanel> | null>(null);
async function runDev() {
  if (!runCommands.value.length) {
    error.value = runButtonTitle([], folderName.value);
    return;
  }
  error.value = null;
  runPanelOpen.value = true;
  await nextTick();
  await runPanel.value?.startAll();
}
// Coming back to a session whose commands have started shows them again.
watch(
  () => props.session.id,
  (id) => {
    runPanelOpen.value = false;
    loadRuns(id).then(
      () => {
        if (runStates.get(id)?.length) runPanelOpen.value = true;
      },
      (e) => (error.value = errorMessage(e)),
    );
  },
  { immediate: true },
);

const folderName = computed(() => (props.session.kind === "pm" ? "checkout" : "worktree"));
const openItems = computed<OpenItem[]>(() => [
  {
    label: "Shell",
    title: `Open Windows Terminal in the ${folderName.value}, for your own commands`,
    icon: SquareTerminal,
    run: () => report(api.openShell(props.session.id)),
  },
  {
    label: props.session.kind === "pm" ? "Checkout folder" : "Worktree folder",
    title: `Open the ${folderName.value} in File Explorer`,
    icon: FolderOpen,
    run: () => report(api.openSessionFolder(props.session.id)),
  },
  {
    label: "Scratchpad",
    title: `Open the agent's scratchpad (.claude/scratchpad/ in the ${folderName.value}, kept out of git)`,
    icon: NotebookPen,
    run: () => report(api.openScratchpad(props.session.id)),
  },
]);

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

// Ending the agent is usually the last thing done with a session, so it goes back to
// the list. On failure it stays here to show the error.
async function stop() {
  try {
    await api.closeTerminal(props.session.id);
    emit("back");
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
    <header class="flex items-center gap-3 border-b border-ink-200 px-6 py-3 dark:border-ink-800">
      <button
        class="inline-flex items-center gap-1 rounded px-2 py-1 text-sm hover:bg-ink-100 dark:hover:bg-ink-800"
        @click="emit('back')"
      >
        <ArrowLeft class="size-3.5" /> Sessions
      </button>
      <SessionTabs v-if="session.kind !== 'pm'" current="agent" @review="emit('review')" />
      <div class="min-w-0 flex-1">
        <h1 class="truncate text-base font-semibold">{{ sessionName(session) }}</h1>
        <p class="truncate text-xs text-ink-500">
          <template v-if="starting">Starting…</template>
          <template v-else-if="isRunning">
            {{ session.status }} · {{ mode === "plan" ? "Planning" : modeLabel(mode) }}
          </template>
          <template v-else>Agent not running</template>
        </p>
      </div>
      <button
        v-if="isRunning"
        class="inline-flex shrink-0 items-center gap-1 rounded border border-ink-300 px-2 py-1 text-xs hover:bg-ink-100 dark:border-ink-700 dark:hover:bg-ink-800"
        title="End the agent's process. Its conversation is kept and resumes next time."
        @click="stop"
      >
        <Square class="size-3.5" /> End agent
      </button>
      <button
        v-else
        class="inline-flex shrink-0 items-center gap-1 rounded bg-accent font-medium hover:bg-accent-strong px-2 py-1 text-xs text-accent-ink disabled:opacity-40"
        :disabled="starting"
        @click="start"
      >
        <Play class="size-3.5" /> Start agent
      </button>
      <button
        class="inline-flex shrink-0 items-center gap-1 rounded border border-ink-300 px-2 py-1 text-xs hover:bg-ink-100 dark:border-ink-700 dark:hover:bg-ink-800"
        :title="runButtonTitle(runCommands, folderName)"
        @click="runDev"
      >
        <Rocket class="size-3.5" /> Run
      </button>
      <OpenMenu :items="openItems" />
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
    </header>
    <p v-if="error" class="px-6 py-2 text-sm text-red-600 dark:text-red-400">{{ error }}</p>
    <OutboxBanner :session-id="session.id" />
    <div class="relative flex min-h-0 flex-1">
      <div class="min-h-0 min-w-0 flex-1 bg-[#15202c] p-2">
        <div ref="container" class="h-full w-full" />
      </div>
      <!-- Full size lays the plan over the terminal; this keeps the terminal's size, so the agent isn't resized. -->
      <div v-if="panel === 'plan' && planFull" class="shrink-0" :style="sidePanelStyle(planWidth.width.value)" />
      <ResizeHandle
        v-else-if="panel === 'plan'"
        v-model="planWidth.width.value"
        :spec="PANEL_WIDTHS.plan"
        panel="right"
        @commit="planWidth.save"
      />
      <ResizeHandle
        v-else-if="panel === 'info'"
        v-model="infoWidth.width.value"
        :spec="PANEL_WIDTHS.info"
        panel="right"
        @commit="infoWidth.save"
      />
      <PlanPanel
        v-if="panel === 'plan'"
        :class="planFull ? 'absolute inset-0 z-20' : 'shrink-0'"
        :style="planFull ? undefined : sidePanelStyle(planWidth.width.value)"
        :full="planFull"
        :specs="spec.specs.value"
        :selected="spec.selected.value"
        :text="spec.text.value"
        :error="spec.error.value"
        @select="spec.select"
        @refresh="spec.reload"
        @close="togglePanel('plan')"
        @toggle-full="setPlanFull(!planFull)"
      />
      <InfoPanel
        v-else-if="panel === 'info'"
        class="shrink-0"
        :style="sidePanelStyle(infoWidth.width.value)"
        :session="session"
        @close="togglePanel('info')"
      />
    </div>
    <RunPanel
      v-if="runPanelOpen"
      ref="runPanel"
      :session-id="session.id"
      :commands="runCommands"
    />
  </div>
</template>
