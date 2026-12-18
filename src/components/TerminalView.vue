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
import { ArrowLeft, Ban, Code, Ellipsis, ExternalLink, FileText, FolderOpen, Info, NotebookPen, Play, Rocket, SquareTerminal } from "@lucide/vue";
import SessionTabs from "./SessionTabs.vue";
import HeaderMenu, { type HeaderMenuItem } from "./HeaderMenu.vue";
import { defaultConfiguration, hasRunMenu, nothingToRun, nothingToStart, runButtonTitle, startTitle } from "../runCommands";
import { loadRuns, runStates } from "../runs";
import { attention } from "../attention";
import type { RunConfiguration } from "../types";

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

// The repository's run configurations (backlog #22, #45), edited on the repository's page.
const runConfigurations = ref<RunConfiguration[]>([]);
watch(
  () => props.session.repoId,
  (repoId) => {
    api.listRunConfigurations(repoId).then(
      (list) => (runConfigurations.value = list),
      (e) => (error.value = errorMessage(e)),
    );
  },
  { immediate: true },
);
// Their output is in a panel below the terminal (backlog #27). Run opens it and starts the
// default configuration's commands that aren't running, its chevron any other
// configuration's; the panel stays, collapsible, once any has started.
const runPanelOpen = ref(false);
const runPanel = ref<InstanceType<typeof RunPanel> | null>(null);
async function runDev() {
  const config = defaultConfiguration(runConfigurations.value);
  if (!config) {
    error.value = nothingToRun(runConfigurations.value);
    return;
  }
  await startConfiguration(config);
}
async function startConfiguration(config: RunConfiguration) {
  const nothing = nothingToStart(config);
  if (nothing) {
    error.value = nothing;
    return;
  }
  error.value = null;
  runPanelOpen.value = true;
  await nextTick();
  await runPanel.value?.start(config);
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

// The chevron's menu: every configuration, in order; choosing one starts it and leaves
// the default alone.
const runMenuItems = computed<HeaderMenuItem[]>(() =>
  runConfigurations.value.map((config) => ({
    label: config.name,
    title: startTitle(config, folderName.value),
    icon: Rocket,
    note: config.isDefault ? "default" : undefined,
    run: () => void startConfiguration(config),
  })),
);
const openItems = computed<HeaderMenuItem[]>(() => [
  {
    label: "Shell",
    title: `Open Windows Terminal in the ${folderName.value}, for your own commands`,
    icon: SquareTerminal,
    run: () => report(api.openShell(props.session.id)),
  },
  {
    label: "VS Code",
    title: `Open the ${folderName.value} in VS Code, in its own window`,
    icon: Code,
    run: () => report(api.openFolderInVsCode(props.session.id)),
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

// The header gives way in steps as it narrows (backlog #46): secondary buttons drop to
// their icons, then the least used move into More. CSS picks the step from the header's own
// width, so a button that can move is in both places and one of them is hidden. The widths
// fit the longest labels with room for the title; adding a button means working them out again.
const ICON_ONLY = "@max-[890px]/header:sr-only";
const INFO_TITLE = "Session details and settings files";
const moreItems = computed<HeaderMenuItem[]>(() => [
  ...openItems.value,
  {
    label: "Info",
    title: INFO_TITLE,
    icon: Info,
    checked: panel.value === "info",
    run: () => togglePanel("info"),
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

// `/resume` in the terminal opened another session's conversation (an attention item).
// The backend takes no input for it, so the terminal is covered until the agent
// restarts, which brings back this session's own conversation.
const foreign = computed(() =>
  attention.items.find((i) => i.sessionId === props.session.id && i.kind === "FOREIGN_CONVERSATION"),
);
watch(foreign, (item) => {
  if (item) sessionTerminal(props.session.id).term.blur();
});
/** The session whose conversation it is, as the backend named it. */
const owner = computed(() => (foreign.value?.payload as { owner?: string } | null)?.owner ?? "another session");
const restarting = ref(false);
async function restartOwn() {
  error.value = null;
  restarting.value = true;
  try {
    await api.endTerminal(props.session.id);
    await startTerminal(props.session.id);
  } catch (e) {
    error.value = errorMessage(e);
  } finally {
    restarting.value = false;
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
  // A notification click can open this behind a dialog, whose typing mustn't reach the agent.
  if (!document.querySelector('[aria-modal="true"]')) t.term.focus();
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
    <!-- Above the content below (isolated, for xterm's own z-indexes), so the menus cover it. -->
    <div class="@container/header relative z-1 shrink-0">
    <header
      class="flex items-center gap-3 border-b border-ink-200 px-6 py-3 @max-[830px]/header:gap-2 @max-[830px]/header:px-3 dark:border-ink-800"
    >
      <button
        class="inline-flex min-h-7 shrink-0 items-center gap-1 rounded px-2 py-1 text-sm hover:bg-ink-100 dark:hover:bg-ink-800"
        title="Back to the sessions list"
        @click="emit('back')"
      >
        <ArrowLeft class="size-3.5" /> <span :class="ICON_ONLY">Sessions</span>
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
        class="inline-flex min-h-6.5 shrink-0 items-center gap-1 rounded border border-ink-300 px-2 py-1 text-xs hover:bg-ink-100 dark:border-ink-700 dark:hover:bg-ink-800"
        title="End the agent's process. Its conversation is kept and resumes next time."
        @click="stop"
      >
        <Ban class="size-3.5" /> <span :class="ICON_ONLY">End agent</span>
      </button>
      <button
        v-else
        class="inline-flex shrink-0 items-center gap-1 rounded bg-accent font-medium hover:bg-accent-strong px-2 py-1 text-xs text-accent-ink disabled:opacity-40"
        :disabled="starting"
        @click="start"
      >
        <Play class="size-3.5" /> Start agent
      </button>
      <div class="flex shrink-0">
        <button
          class="inline-flex items-center gap-1 border border-ink-300 px-2 py-1 text-xs hover:bg-ink-100 dark:border-ink-700 dark:hover:bg-ink-800"
          :class="hasRunMenu(runConfigurations) ? 'rounded-l' : 'rounded'"
          :title="runButtonTitle(runConfigurations, folderName)"
          @click="runDev"
        >
          <Rocket class="size-3.5" /> Run
        </button>
        <HeaderMenu
          v-if="hasRunMenu(runConfigurations)"
          split
          label="Run configurations"
          title="Start another run configuration"
          :icon="Rocket"
          :items="runMenuItems"
        />
      </div>
      <HeaderMenu
        class="@max-[660px]/header:hidden"
        label="Open"
        :title="`Open the ${folderName} in a shell, VS Code or File Explorer`"
        :icon="ExternalLink"
        :label-class="ICON_ONLY"
        :items="openItems"
      />
      <button
        class="inline-flex min-h-6.5 shrink-0 items-center gap-1 rounded border px-2 py-1 text-xs"
        :class="panelButton('plan')"
        title="Show the spec the agent is working from (.claude/specs/ in the worktree)"
        @click="togglePanel('plan')"
      >
        <FileText class="size-3.5" /> <span :class="ICON_ONLY">Plan</span><template v-if="spec.specs.value.length"> ({{ spec.specs.value.length }})</template>
      </button>
      <button
        class="inline-flex min-h-6.5 shrink-0 items-center gap-1 rounded border px-2 py-1 text-xs @max-[660px]/header:hidden"
        :class="panelButton('info')"
        :title="INFO_TITLE"
        @click="togglePanel('info')"
      >
        <Info class="size-3.5" /> <span :class="ICON_ONLY">Info</span>
      </button>
      <HeaderMenu
        class="@min-[660px]/header:hidden"
        label="More"
        title="More: open the folder elsewhere, session info"
        :icon="Ellipsis"
        icon-only
        :items="moreItems"
      />
    </header>
    </div>
    <p v-if="error" class="px-6 py-2 text-sm text-red-600 dark:text-red-400">{{ error }}</p>
    <OutboxBanner :session-id="session.id" />
    <div class="relative isolate flex min-h-0 flex-1">
      <div class="relative min-h-0 min-w-0 flex-1 bg-[#15202c] p-2">
        <div ref="container" class="h-full w-full" />
        <div
          v-if="foreign"
          class="absolute inset-0 z-30 flex items-center justify-center bg-ink-950/80 p-6"
          role="alertdialog"
          aria-labelledby="foreign-title"
        >
          <div class="max-w-md rounded border border-red-300 bg-white p-4 text-sm dark:border-red-800 dark:bg-ink-900">
            <h2 id="foreign-title" class="font-semibold text-red-700 dark:text-red-400">
              This terminal is in another session's conversation
            </h2>
            <p class="mt-2">
              /resume here opened the conversation that belongs to {{ owner }}. Two sessions writing to one
              conversation can corrupt it, so this terminal takes no input. Restarting this session brings back its
              own conversation. The other session isn't affected.
            </p>
            <button
              class="mt-3 rounded bg-accent px-3 py-1 text-xs font-medium text-accent-ink hover:bg-accent-strong disabled:opacity-40"
              :disabled="restarting"
              @click="restartOwn"
            >
              {{ restarting ? "Restarting…" : "Restart this session" }}
            </button>
          </div>
        </div>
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
      class="isolate"
      :session-id="session.id"
      :configurations="runConfigurations"
    />
  </div>
</template>
