<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { api, errorMessage } from "../api";
import { modeLabel, sessionName, statusWords, type Session } from "../types";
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
import HeaderMenu, { type HeaderMenuChoice, type HeaderMenuItem } from "./HeaderMenu.vue";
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
// The plan and info share one side pane and its width; the terminal always keeps at least 20rem.
const sideWidth = usePanelWidth(PANEL_WIDTHS.side);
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

/** Hides the side pane and gives the keyboard back to the agent. */
function closePanel() {
  panel.value = null;
  sessionTerminal(props.session.id).term.focus();
}
// Esc in the side pane steps back: from full size to beside the terminal, then closed. Only
// keys pressed in the pane: Esc in the terminal is the agent's. A field that uses Esc itself
// (a rename box) stops it first.
function onSideKey(e: KeyboardEvent) {
  if (e.key !== "Escape" || e.defaultPrevented) return;
  e.preventDefault();
  if (planFull.value) setPlanFull(false);
  else closePanel();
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
const PLAN_TITLE = "Show the spec the agent is working from (.claude/specs/ in the worktree)";
// A narrow header moves Open and the Plan and Info switch into More, which groups them like
// the review's: the side pane as a choice (choosing the one shown
// hides it), then the places to open the folder.
const moreChoices = computed<HeaderMenuChoice[]>(() => [
  {
    label: "Side panel",
    items: [
      { label: "Plan", title: PLAN_TITLE, icon: FileText, checked: panel.value === "plan", run: () => togglePanel("plan") },
      { label: "Info", title: INFO_TITLE, icon: Info, checked: panel.value === "info", run: () => togglePanel("info") },
    ],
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
  <!-- Two floating panes: the agent (header, terminal, run commands) and, beside it, the
       side panel. The plan at full size covers both, keeping the terminal's size. -->
  <div class="relative flex min-h-0 min-w-0 flex-1">
    <div class="pane flex min-w-0 flex-1 flex-col">
      <!-- Above the content below (isolated, for xterm's own z-indexes), so the menus cover it. -->
      <div class="@container/header relative z-1 shrink-0">
      <header
        class="flex items-center gap-2.5 border-b border-line px-4 py-2.5 @max-[830px]/header:gap-2 @max-[830px]/header:px-3"
      >
        <button class="btn" title="Back to the sessions list" @click="emit('back')">
          <ArrowLeft class="size-3.5" /> <span :class="ICON_ONLY">Sessions</span>
        </button>
        <SessionTabs v-if="session.kind !== 'pm'" current="agent" @review="emit('review')" />
        <div class="min-w-0 flex-1">
          <h1 class="truncate font-display text-[15px] leading-tight font-semibold">{{ sessionName(session) }}</h1>
          <p class="mt-px flex items-center gap-1.5 truncate text-[11.5px] text-fg-3">
            <template v-if="starting">Starting…</template>
            <template v-else-if="isRunning">
              <span
                v-if="session.status === 'RUNNING' || session.status === 'PLANNING'"
                class="size-1.5 shrink-0 animate-pulse rounded-full bg-run motion-reduce:animate-none"
                aria-hidden="true"
              />
              {{ statusWords(session.status) }} · {{ mode === "plan" ? "Planning" : modeLabel(mode) }}
            </template>
            <template v-else>Agent not running</template>
          </p>
        </div>
        <button
          v-if="isRunning"
          class="btn btn-sm btn-outline"
          title="End the agent's process. Its conversation is kept and resumes next time."
          @click="stop"
        >
          <Ban class="size-3.5" /> <span :class="ICON_ONLY">End agent</span>
        </button>
        <button v-else class="btn btn-sm btn-primary" :disabled="starting" @click="start">
          <Play class="size-3.5" /> Start agent
        </button>
        <!-- Run, with a chevron for the other run configurations when there are any. -->
        <div class="flex shrink-0">
          <button
            class="btn btn-outline [--btn-h:24px] [--btn-px:8px] [--btn-text:11.5px]"
            :class="hasRunMenu(runConfigurations) ? '[--btn-radius:var(--radius-chip)_0_0_var(--radius-chip)]' : '[--btn-radius:var(--radius-chip)]'"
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
        <div class="seg shrink-0 @max-[660px]/header:hidden">
          <button
            class="inline-flex items-center gap-1.5 hover:text-fg"
            :aria-pressed="panel === 'plan'"
            :title="PLAN_TITLE"
            @click="togglePanel('plan')"
          >
            <FileText class="size-3.5" /> <span :class="ICON_ONLY">Plan</span><template v-if="spec.specs.value.length"> ({{ spec.specs.value.length }})</template>
          </button>
          <button
            class="inline-flex items-center gap-1.5 hover:text-fg"
            :aria-pressed="panel === 'info'"
            :title="INFO_TITLE"
            @click="togglePanel('info')"
          >
            <Info class="size-3.5" /> <span :class="ICON_ONLY">Info</span>
          </button>
        </div>
        <HeaderMenu
          class="@min-[660px]/header:hidden"
          label="More"
          title="More: the plan or session info, open the folder elsewhere"
          :icon="Ellipsis"
          icon-only
          :choices="moreChoices"
          items-label="Open"
          :items="openItems"
        />
      </header>
      </div>
      <p v-if="error" class="px-4 py-2 text-sm text-danger">{{ error }}</p>
      <OutboxBanner :session-id="session.id" />
      <div class="relative isolate flex min-h-0 flex-1 flex-col">
        <!-- Full-bleed in dark mode; in light mode an inset rounded block, staying dark. -->
        <div
          class="relative m-2.5 min-h-0 flex-1 overflow-hidden rounded-card bg-term p-2 dark:m-0 dark:rounded-none"
        >
          <div ref="container" class="h-full w-full" />
          <div
            v-if="foreign"
            class="absolute inset-0 z-30 flex items-center justify-center bg-black/55 p-6 backdrop-blur-[2px]"
            role="alertdialog"
            aria-labelledby="foreign-title"
          >
            <div class="max-w-md rounded-pane border border-danger/40 bg-overlay p-4 text-sm text-fg shadow-pop">
              <h2 id="foreign-title" class="font-display font-semibold text-danger">
                This terminal is in another session's conversation
              </h2>
              <p class="mt-2 text-fg-2">
                /resume here opened the conversation that belongs to {{ owner }}. Two sessions writing to one
                conversation can corrupt it, so this terminal takes no input. Restarting this session brings back its
                own conversation. The other session isn't affected.
              </p>
              <button class="btn btn-primary mt-3" :disabled="restarting" @click="restartOwn">
                {{ restarting ? "Restarting…" : "Restart this session" }}
              </button>
            </div>
          </div>
        </div>
      </div>
      <RunPanel
        v-if="runPanelOpen"
        ref="runPanel"
        class="isolate"
        :session-id="session.id"
        :configurations="runConfigurations"
      />
    </div>

    <!-- One side pane, showing the plan or info; they share its width. Full size lays the plan
         over both panes, and this spacer keeps the terminal's size, so the agent isn't resized. -->
    <div v-if="panel && planFull" class="ml-2 shrink-0" :style="sidePanelStyle(sideWidth.width.value)" />
    <ResizeHandle
      v-else-if="panel"
      v-model="sideWidth.width.value"
      class="ml-1 -mr-1"
      :spec="PANEL_WIDTHS.side"
      panel="right"
      @commit="sideWidth.save"
    />
    <div
      v-if="panel"
      class="pane flex min-h-0 flex-col"
      :class="planFull ? 'absolute inset-0 z-20' : 'ml-2 shrink-0'"
      :style="planFull ? undefined : sidePanelStyle(sideWidth.width.value)"
      @keydown="onSideKey"
    >
      <PlanPanel
        v-if="panel === 'plan'"
        class="flex-1"
        :full="planFull"
        :specs="spec.specs.value"
        :selected="spec.selected.value"
        :text="spec.text.value"
        :error="spec.error.value"
        @select="spec.select"
        @refresh="spec.reload"
        @close="closePanel"
        @toggle-full="setPlanFull(!planFull)"
      />
      <InfoPanel v-else class="flex-1" :session="session" @close="closePanel" />
    </div>
  </div>
</template>
