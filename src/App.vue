<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { api, errorMessage } from "./api";
import type { BacklogTask, FolderState, Repository, Session, StagedSession } from "./types";
import { viewFor, type NotificationTarget } from "./notificationTarget";
import { needsSetUp } from "./setUpGit";
import SetUpGitDialog from "./components/SetUpGitDialog.vue";
import NewProjectDialog from "./components/NewProjectDialog.vue";
import RepoSidebar from "./components/RepoSidebar.vue";
import Dashboard from "./components/Dashboard.vue";
import NewFeatureDialog from "./components/NewFeatureDialog.vue";
import RemoveSessionDialog from "./components/RemoveSessionDialog.vue";
import RemoveRepositoryDialog from "./components/RemoveRepositoryDialog.vue";
import ReviewView from "./components/ReviewView.vue";
import TerminalView from "./components/TerminalView.vue";
import BacklogView from "./components/BacklogView.vue";
import UpdateBanner from "./components/UpdateBanner.vue";
import SettingsDialog from "./components/SettingsDialog.vue";
import RunCommandsDialog from "./components/RunCommandsDialog.vue";
import RepoSettingsDialog from "./components/RepoSettingsDialog.vue";
import RepoRuns from "./components/RepoRuns.vue";
import { Rocket, SlidersHorizontal, Trash2 } from "@lucide/vue";
import { onSessionEvent, startSessionEvents } from "./sessionEvents";
import { syncSession } from "./sessionSync";
import { attention, dropSession, startAttention } from "./attention";
import { dropReviewPlace } from "./reviewPlace";
import { repoAttention } from "./dashboard";
import { loadStaged, staged, stagedIn, startStaged } from "./staged";
import { saveSidebarCollapsed, savedSidebarCollapsed } from "./sidebar";
import { PANEL_WIDTHS, usePanelWidth } from "./panelWidth";
import ResizeHandle from "./components/ResizeHandle.vue";

const repos = ref<Repository[]>([]);
/** Every repository's sessions: the sidebar marks repositories from all of them. */
const allSessions = ref<Session[]>([]);
const selectedRepoId = ref<string | null>(null);
const sessions = computed(() =>
  selectedRepoId.value === null
    ? allSessions.value
    : allSessions.value.filter((s) => s.repoId === selectedRepoId.value),
);
const shownStaged = computed(() => stagedIn(staged.items, selectedRepoId.value));
const waitingRepos = computed(() => repoAttention(allSessions.value, attention.items, staged.items));
/** As in the window title: open items and staged sessions, in every repository. */
const waitingCount = computed(() => attention.items.length + staged.items.length);
// The repository page's header gives way in steps as it narrows, as the terminal's does
// (TerminalView.vue): these buttons drop to their icons, then the waiting count to its number.
const ICON_ONLY = "@max-[900px]/header:sr-only";
const repoError = ref<string | null>(null);
const loadError = ref<string | null>(null);

const showNewFeature = ref(false);
const showSettings = ref(false);
// Each holds its repository: a notification click may select another one behind it.
const editingRunCommands = ref<Repository | null>(null);
const editingRepoSettings = ref<Repository | null>(null);
function repoSaved(repo: Repository) {
  repos.value = repos.value.map((r) => (r.id === repo.id ? repo : r));
  editingRepoSettings.value = null;
}
/** The backlog task the New feature form starts, when opened from the backlog. */
const intake = ref<{ task: BacklogTask; epic: string | null } | null>(null);
function startTask(task: BacklogTask, epic: string | null) {
  intake.value = { task, epic };
  showNewFeature.value = true;
}
/** The staged session the New feature form creates, when opened from its card. */
const openedStaged = ref<StagedSession | null>(null);
function openStaged(s: StagedSession) {
  openedStaged.value = s;
  showNewFeature.value = true;
}
function closeNewFeature() {
  showNewFeature.value = false;
  intake.value = null;
  openedStaged.value = null;
}

// Collapsing the sidebar gives the open view (e.g. a diff) the whole window.
const sidebarCollapsed = ref(savedSidebarCollapsed());
const sidebarWidth = usePanelWidth(PANEL_WIDTHS.sidebar);
function setSidebarCollapsed(collapsed: boolean) {
  sidebarCollapsed.value = collapsed;
  saveSidebarCollapsed(collapsed);
}
const removing = ref<Session | null>(null);

const selectedRepo = computed(() => repos.value.find((r) => r.id === selectedRepoId.value));
/** The session list, the backlog, or an open session: its agent in a terminal, or its review. */
type Screen = { show: "sessions" | "backlog" } | { show: "terminal" | "review"; sessionId: string };
/**
 * The screen each repository was left on, by its id (null for all of them), so selecting
 * it again returns there. One not listed shows its sessions.
 */
const screens = ref(new Map<string | null, Screen>());
const screen = computed<Screen>(() => screens.value.get(selectedRepoId.value) ?? { show: "sessions" });
/** Switches the selected repository between its sessions and its backlog. */
function showList(show: "sessions" | "backlog") {
  screens.value.set(selectedRepoId.value, { show });
}
const showBacklog = computed(() => selectedRepo.value !== undefined && screen.value.show === "backlog");

// Looked up among the live sessions, so one that was removed falls back to the session list.
const openSession = computed(() => {
  const s = screen.value;
  return "sessionId" in s ? sessions.value.find((x) => x.id === s.sessionId) : undefined;
});

function openIn(show: "terminal" | "review", session: Session) {
  // A new session may belong to a repository other than the selected one.
  const key = selectedRepoId.value === null ? null : session.repoId;
  screens.value.set(key, { show, sessionId: session.id });
}
const openReview = (session: Session) => openIn("review", session);
const openTerminal = (session: Session) => openIn("terminal", session);

/** Shows what a clicked notification is about. The backend has brought the window forward. */
function openNotification(target: NotificationTarget) {
  const view = viewFor(target, allSessions.value, repos.value, selectedRepoId.value);
  selectedRepoId.value = view.repoId;
  if (view.show === "terminal") openTerminal(view.session);
  else if (view.show === "review") openReview(view.session);
  else showList("sessions");
}

// Live updates from running agents. Listening starts once and lasts as long as the app.
let stopListening: (() => void) | null = null;
let stopAttention: (() => void) | null = null;
let stopStaged: (() => void) | null = null;
let stopNotifications: (() => void) | null = null;
const stopSync = onSessionEvent((e) => syncSession(allSessions.value, e));
onUnmounted(() => {
  stopSync();
  stopAttention?.();
  stopStaged?.();
  stopNotifications?.();
  stopListening?.();
});

async function loadRepos() {
  repos.value = await api.listRepositories();
}

async function loadSessions() {
  try {
    allSessions.value = await api.listSessions();
    loadError.value = null;
  } catch (e) {
    loadError.value = errorMessage(e);
  }
}

/** A picked folder that needs git set up before it can be added. */
const settingUp = ref<FolderState | null>(null);

async function addRepository() {
  repoError.value = null;
  const picked = await open({ directory: true, title: "Choose a folder" });
  if (typeof picked !== "string") return;
  try {
    const folder = await api.inspectFolder(picked);
    if (needsSetUp(folder)) {
      settingUp.value = folder;
      return;
    }
    await onAdded(await api.addRepository(picked));
  } catch (e) {
    repoError.value = errorMessage(e);
  }
}

const showNewProject = ref(false);

async function onAdded(repo: Repository) {
  settingUp.value = null;
  showNewProject.value = false;
  await loadRepos();
  selectedRepoId.value = repo.id;
}

// A session with a first message opens on its agent, which starts it with the message.
async function onCreated(session: Session) {
  closeNewFeature();
  await loadSessions();
  if (session.firstMessage) openTerminal(session);
}

/** Forgets what the app holds for a removed session. */
function forgetSession(id: string) {
  dropSession(attention.items, id);
  dropReviewPlace(id);
}

function onRemoved() {
  if (removing.value) forgetSession(removing.value.id);
  removing.value = null;
  loadSessions();
}

/** The repository being removed, from the header or the sidebar's menu. */
const removingRepo = ref<Repository | null>(null);

// The repository's project manager, its attention items and its staged sessions went with it.
async function onRepoRemoved() {
  const repoId = removingRepo.value?.id;
  removingRepo.value = null;
  if (repoId) screens.value.delete(repoId);
  for (const s of allSessions.value) {
    if (s.repoId === repoId) forgetSession(s.id);
  }
  // Removing another repository keeps the current one in view.
  if (selectedRepoId.value === repoId) selectedRepoId.value = null;
  else await loadSessions();
  try {
    await Promise.all([loadRepos(), loadStaged()]);
  } catch (e) {
    loadError.value = errorMessage(e);
  }
}

watch(selectedRepoId, loadSessions);
onMounted(async () => {
  try {
    stopListening = await startSessionEvents();
    stopAttention = await startAttention();
    stopStaged = await startStaged();
    stopNotifications = await listen<NotificationTarget>("notification-opened", (e) =>
      openNotification(e.payload),
    );
  } catch (e) {
    loadError.value = `Could not listen for agent updates: ${errorMessage(e)}`;
  }
  try {
    await loadRepos();
  } catch (e) {
    loadError.value = errorMessage(e);
  }
  await loadSessions();
});
</script>

<template>
  <div class="flex h-screen bg-ink-50 text-ink-900 dark:bg-ink-950 dark:text-ink-100">
    <button
      v-if="sidebarCollapsed"
      class="flex w-6 shrink-0 justify-center border-r border-ink-200 bg-ink-100 pt-3 text-sm text-ink-500 hover:bg-ink-200 dark:border-ink-800 dark:bg-ink-900 dark:hover:bg-ink-800"
      title="Show the sidebar"
      @click="setSidebarCollapsed(false)"
    >
      »
    </button>
    <RepoSidebar
      v-else
      :style="{ width: `${sidebarWidth.width.value}px`, maxWidth: '40%' }"
      :repos="repos"
      :selected-id="selectedRepoId"
      :waiting="waitingRepos"
      :error="repoError"
      @select="selectedRepoId = $event"
      @add="addRepository"
      @new-project="repoError = null; showNewProject = true"
      @collapse="setSidebarCollapsed(true)"
      @settings="showSettings = true"
      @remove="removingRepo = $event"
    />
    <ResizeHandle
      v-if="!sidebarCollapsed"
      v-model="sidebarWidth.width.value"
      :spec="PANEL_WIDTHS.sidebar"
      panel="left"
      @commit="sidebarWidth.save"
    />

    <main v-if="openSession" class="flex min-w-0 flex-1 flex-col">
      <ReviewView
        v-if="screen.show === 'review'"
        :key="`review-${openSession.id}`"
        :session="openSession"
        @back="showList('sessions')"
        @terminal="openTerminal(openSession)"
      />
      <TerminalView
        v-else
        :key="`terminal-${openSession.id}`"
        :session="openSession"
        @back="showList('sessions')"
        @review="openReview(openSession)"
      />
    </main>

    <main v-else class="flex min-w-0 flex-1 flex-col">
      <div class="@container/header shrink-0">
      <header
        class="flex items-center justify-between border-b border-ink-200 px-6 py-3 @max-[660px]/header:px-3 dark:border-ink-800"
      >
        <div class="min-w-0">
          <h1 class="truncate text-base font-semibold">
            {{ selectedRepo?.name ?? "All repositories" }}
          </h1>
          <p v-if="selectedRepo" class="truncate text-xs text-ink-500" :title="selectedRepo.path">{{ selectedRepo.path }}</p>
        </div>
        <nav v-if="selectedRepo" class="ml-4 flex shrink-0 gap-1 text-sm">
          <button
            v-for="v in (['sessions', 'backlog'] as const)"
            :key="v"
            class="rounded px-2 py-1"
            :class="showBacklog === (v === 'backlog') ? 'bg-ink-200 font-medium dark:bg-ink-800' : 'text-ink-500 hover:bg-ink-100 dark:hover:bg-ink-900'"
            @click="showList(v)"
          >
            {{ v === "sessions" ? "Sessions" : "Backlog" }}
          </button>
          <button
            class="inline-flex min-h-7 items-center gap-1 rounded px-2 py-1 text-ink-500 hover:bg-ink-100 dark:hover:bg-ink-900"
            title="The repository's dev commands, which a session's Run button starts in its worktree"
            @click="editingRunCommands = selectedRepo ?? null"
          >
            <Rocket class="size-3.5" /> <span :class="ICON_ONLY">Run commands</span>
          </button>
          <button
            class="inline-flex min-h-7 items-center gap-1 rounded px-2 py-1 text-ink-500 hover:bg-ink-100 dark:hover:bg-ink-900"
            title="This repository's settings, such as the Claude config folder its agents use"
            @click="editingRepoSettings = selectedRepo ?? null"
          >
            <SlidersHorizontal class="size-3.5" /> <span :class="ICON_ONLY">Repo settings</span>
          </button>
          <button
            class="inline-flex min-h-7 items-center gap-1 rounded px-2 py-1 text-ink-500 hover:bg-ink-100 dark:hover:bg-ink-900"
            title="Stop tracking this repository in Agent Studio; nothing in its folder changes"
            @click="removingRepo = selectedRepo ?? null"
          >
            <Trash2 class="size-3.5" /> <span :class="ICON_ONLY">Remove</span>
          </button>
        </nav>
        <span
          v-if="waitingCount"
          class="mr-auto ml-3 shrink-0 rounded-full bg-amber-100 px-2 py-0.5 text-xs font-medium text-amber-800 dark:bg-amber-900 dark:text-amber-200"
          :title="`${waitingCount} waiting on you: open items and staged sessions, across all repositories`"
        >
          {{ waitingCount }}<span class="@max-[660px]/header:sr-only"> waiting on you</span>
        </span>
        <button
          :disabled="repos.length === 0"
          class="ml-3 shrink-0 rounded bg-accent font-medium hover:bg-accent-strong px-3 py-1.5 text-sm text-accent-ink disabled:opacity-40"
          @click="showNewFeature = true"
        >
          New feature
        </button>
      </header>
      </div>

      <section v-if="showBacklog && selectedRepo" class="flex min-h-0 min-w-0 flex-1 overflow-hidden">
        <BacklogView :key="selectedRepo.id" :repo="selectedRepo" @start="startTask" />
      </section>
      <section v-else class="flex-1 overflow-y-auto px-6 py-2">
        <RepoRuns v-if="selectedRepo" :key="selectedRepo.id" :sessions="sessions" @open="openTerminal" />
        <p v-if="loadError" class="py-4 text-sm text-red-600 dark:text-red-400">{{ loadError }}</p>
        <p v-else-if="repos.length === 0" class="py-10 text-center text-sm text-ink-500">
          Add a repository to get started.
        </p>
        <p v-else-if="sessions.length === 0 && shownStaged.length === 0" class="py-10 text-center text-sm text-ink-500">
          No sessions yet. Start one with “New feature”.
        </p>
        <Dashboard
          v-else
          :sessions="sessions"
          :staged="shownStaged"
          :repos="repos"
          :show-repo="selectedRepoId === null"
          :items="attention.items"
          @remove="removing = $event"
          @open="openTerminal"
          @review="openReview"
          @open-staged="openStaged"
        />
      </section>
    </main>

    <UpdateBanner />

    <SettingsDialog v-if="showSettings" @close="showSettings = false" />
    <SetUpGitDialog
      v-if="settingUp"
      :folder="settingUp"
      @close="settingUp = null"
      @added="onAdded"
    />
    <NewProjectDialog
      v-if="showNewProject"
      :repos="repos"
      @close="showNewProject = false"
      @added="onAdded"
    />
    <RunCommandsDialog
      v-if="editingRunCommands"
      :repo="editingRunCommands"
      @close="editingRunCommands = null"
      @saved="editingRunCommands = null"
    />
    <RepoSettingsDialog
      v-if="editingRepoSettings"
      :repo="editingRepoSettings"
      @close="editingRepoSettings = null"
      @saved="repoSaved"
    />

    <NewFeatureDialog
      v-if="showNewFeature"
      :repos="repos"
      :initial-repo-id="selectedRepoId"
      :task="intake?.task"
      :epic="intake?.epic"
      :staged="openedStaged"
      @close="closeNewFeature"
      @created="onCreated"
    />
    <RemoveSessionDialog
      v-if="removing"
      :session="removing"
      @close="removing = null"
      @removed="onRemoved"
    />
    <RemoveRepositoryDialog
      v-if="removingRepo"
      :repo="removingRepo"
      :sessions="allSessions"
      @close="removingRepo = null"
      @removed="onRepoRemoved"
    />
  </div>
</template>
