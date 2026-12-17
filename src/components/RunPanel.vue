<script setup lang="ts">
// The Run panel (backlog #27), below the agent's terminal: one tab per run command of
// the repository (`commands`: every configuration's), each with its status, Stop and Restart, and its output in a terminal.
// Collapsing it leaves only the tabs, so the commands' status stays in view; dragging
// its top edge resizes it.
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { ChevronDown, ChevronUp, RotateCw, Square } from "@lucide/vue";
import { errorMessage } from "../api";
import { runFailed, runningNames, runStatusLabel, runTabs } from "../runCommands";
import { loadRuns, restartRun, runPanelExpanded, runStates, runTerminal, startRuns, stopRun, stopRuns } from "../runs";
import { PANEL_WIDTHS, usePanelWidth } from "../panelWidth";
import ResizeHandle from "./ResizeHandle.vue";
import type { RunCommand, RunConfiguration } from "../types";

const props = defineProps<{ sessionId: string; commands: RunCommand[] }>();
const height = usePanelWidth(PANEL_WIDTHS.runPanel);

const tabs = computed(() => runTabs(props.commands, runStates.get(props.sessionId) ?? []));
const selected = ref<string | null>(null);
const tab = computed(() => tabs.value.find((t) => t.name === selected.value) ?? tabs.value[0] ?? null);
const error = ref<string | null>(null);
/** Names being stopped or restarted, whose buttons wait. */
const busy = ref(new Set<string>());

const container = ref<HTMLDivElement | null>(null);
let observer: ResizeObserver | null = null;

/** Shows the selected command's terminal in the panel, sized to it. */
function attach() {
  const el = container.value;
  if (!el) return;
  el.replaceChildren();
  if (!tab.value) return;
  const t = runTerminal(props.sessionId, tab.value.name);
  el.appendChild(t.element);
  if (!t.opened) {
    t.term.open(t.element);
    t.opened = true;
  }
  fitShown();
}

/** Fits the selected terminal to the panel, unless the panel is collapsed: fitting to
 *  nothing would shrink the command's terminal to a column. */
function fitShown() {
  const el = container.value;
  if (!tab.value || !el || !el.clientWidth || !el.clientHeight) return;
  runTerminal(props.sessionId, tab.value.name).fit.fit();
}

function select(name: string) {
  selected.value = name;
  runPanelExpanded.value = true;
}

/** The size the selected terminal shows at, for starting commands at it. */
function size(): { cols: number; rows: number } {
  const t = tab.value ? runTerminal(props.sessionId, tab.value.name) : null;
  return { cols: t?.term.cols ?? 120, rows: t?.term.rows ?? 30 };
}

/** Runs `action`, its commands' buttons waiting meanwhile. */
async function report(names: string[], action: () => Promise<void>) {
  error.value = null;
  busy.value = new Set([...busy.value, ...names]);
  try {
    await action();
  } catch (e) {
    error.value = errorMessage(e);
  } finally {
    const next = new Set(busy.value);
    for (const name of names) next.delete(name);
    busy.value = next;
  }
}

const running = computed(() => runningNames(tabs.value));

/** Starts every command of `configuration` that isn't running (the Run button). */
async function start(configuration: RunConfiguration) {
  runPanelExpanded.value = true;
  await nextTick();
  attach();
  const { cols, rows } = size();
  await report([], () => startRuns(props.sessionId, configuration, cols, rows));
}

function restart(name: string) {
  const { cols, rows } = size();
  report([name], () => restartRun(props.sessionId, name, cols, rows));
}

function stop(name: string) {
  report([name], () => stopRun(props.sessionId, name));
}

/** Stops every running command of this session (Stop all). */
function stopAll() {
  report(running.value, () => stopRuns(props.sessionId));
}

defineExpose({ start });

watch(() => tab.value?.name, () => nextTick(attach));
watch(runPanelExpanded, () => nextTick(fitShown));
watch(
  () => props.sessionId,
  (id) => {
    selected.value = null;
    loadRuns(id).catch((e) => (error.value = errorMessage(e)));
  },
  { immediate: true },
);

onMounted(() => {
  attach();
  observer = new ResizeObserver(fitShown);
  observer.observe(container.value!);
});

onUnmounted(() => {
  observer?.disconnect();
  // The terminals live on (see runs.ts); only their elements leave the panel.
  container.value?.replaceChildren();
});

function dot(name: string): string {
  const state = tabs.value.find((t) => t.name === name)?.state ?? null;
  if (state?.status === "running") return "bg-green-500";
  if (runFailed(state)) return "bg-red-500";
  return "bg-ink-400";
}
</script>

<template>
  <div
    class="flex min-h-0 shrink-0 flex-col border-t border-ink-200 dark:border-ink-800"
    :class="runPanelExpanded ? 'max-h-[75%]' : ''"
    :style="runPanelExpanded ? { height: `${height.width.value}px` } : undefined"
  >
    <ResizeHandle
      v-if="runPanelExpanded"
      v-model="height.width.value"
      :spec="PANEL_WIDTHS.runPanel"
      panel="below"
      @commit="height.save"
    />
    <section class="flex min-h-0 flex-1 flex-col">
      <div class="flex items-center gap-1 px-2 py-1" :class="runPanelExpanded ? 'border-b border-ink-200 dark:border-ink-800' : ''">
        <button
          v-for="t in tabs"
          :key="t.name"
          class="inline-flex items-center gap-1.5 rounded px-2 py-0.5 text-xs"
          :class="runPanelExpanded && t.name === tab?.name ? 'bg-ink-100 dark:bg-ink-800' : 'hover:bg-ink-100 dark:hover:bg-ink-800'"
          :title="t.command ? `${t.command.command}${t.command.folder ? ` (in ${t.command.folder})` : ''}` : 'No longer one of the repository\'s run commands'"
          @click="select(t.name)"
        >
          <span class="size-2 rounded-full" :class="dot(t.name)" />
          {{ t.name }}
        </button>
        <div class="flex-1" />
        <template v-if="tab">
          <span class="text-xs text-ink-500" :class="runFailed(tab.state) ? 'text-red-600 dark:text-red-400' : ''">
            {{ runStatusLabel(tab.state) }}
          </span>
          <button
            v-if="tab.state?.status === 'running'"
            class="inline-flex items-center gap-1 rounded border border-ink-300 px-2 py-0.5 text-xs hover:bg-ink-100 disabled:opacity-40 dark:border-ink-700 dark:hover:bg-ink-800"
            :disabled="busy.has(tab.name)"
            title="Ctrl+C, then end whatever is still running after a few seconds"
            @click="stop(tab.name)"
          >
            <Square class="size-3" /> Stop
          </button>
          <button
            v-if="tab.command"
            class="inline-flex items-center gap-1 rounded border border-ink-300 px-2 py-0.5 text-xs hover:bg-ink-100 disabled:opacity-40 dark:border-ink-700 dark:hover:bg-ink-800"
            :disabled="busy.has(tab.name)"
            :title="tab.state?.status === 'running' ? 'Stop it and start it again' : 'Start it'"
            @click="restart(tab.name)"
          >
            <RotateCw class="size-3" /> {{ tab.state?.status === "running" ? "Restart" : "Start" }}
          </button>
        </template>
        <button
          v-if="running.length"
          class="inline-flex items-center gap-1 rounded border border-ink-300 px-2 py-0.5 text-xs hover:bg-ink-100 disabled:opacity-40 dark:border-ink-700 dark:hover:bg-ink-800"
          :disabled="running.every((n) => busy.has(n))"
          :title="`Stop every running command of this session (${running.join(', ')}): Ctrl+C, then end whatever is still running after a few seconds`"
          @click="stopAll"
        >
          <Square class="size-3" /> Stop all
        </button>
        <button
          class="rounded p-1 hover:bg-ink-100 dark:hover:bg-ink-800"
          :title="runPanelExpanded ? 'Collapse to the tabs; the commands keep running' : 'Show the output'"
          @click="runPanelExpanded = !runPanelExpanded"
        >
          <ChevronDown v-if="runPanelExpanded" class="size-3.5" />
          <ChevronUp v-else class="size-3.5" />
        </button>
      </div>
      <p v-if="error" class="px-3 py-1 text-xs text-red-600 dark:text-red-400">{{ error }}</p>
      <p v-if="runPanelExpanded && !tabs.length" class="px-3 py-2 text-xs text-ink-500">
        No run commands yet: set them up with Run commands on the repository's page.
      </p>
      <!-- Hidden, not removed, when collapsed: the terminal stays attached and keeps its size. -->
      <div v-show="runPanelExpanded" class="min-h-0 flex-1 bg-[#15202c] p-2">
        <div ref="container" class="h-full w-full" />
      </div>
    </section>
  </div>
</template>
