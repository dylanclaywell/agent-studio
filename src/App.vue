<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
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
import { PanelLeftOpen, Plus, Rocket, SlidersHorizontal, Trash2 } from "@lucide/vue";
import { isSearchShortcut } from "./sessionSearch";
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

// Ctrl+Shift+K searches the sessions from anywhere, over the terminal too: caught before
// xterm sees it, and showing the sidebar first if it's hidden.
const sidebar = ref<InstanceType<typeof RepoSidebar> | null>(null);
async function onShortcut(e: KeyboardEvent) {
  if (!isSearchShortcut(e)) return;
  e.preventDefault();
  e.stopPropagation();
  if (sidebarCollapsed.value) {
    setSidebarCollapsed(false);
    await nextTick();
  }
  sidebar.value?.focusSearch();
}
window.addEventListener("keydown", onShortcut, true);
onUnmounted(() => window.removeEventListener("keydown", onShortcut, true));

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

/** Opens a session picked in the search. A repository selected stays selected if the session
 *  is in it; otherwise its own is selected. All repositories stays as it is. */
function openFromSearch(session: Session) {
  if (selectedRepoId.value !== null) selectedRepoId.value = session.repoId;
  openTerminal(session);
}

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
  <!-- The sidebar sits on the canvas; the open view is a rounded pane floating beside it. -->
  <div class="flex h-screen bg-canvas p-2 text-fg">
    <div v-if="sidebarCollapsed" class="flex shrink-0 flex-col pt-1.5 pr-2">
      <button
        class="btn btn-icon"
        title="Show the sidebar"
        aria-label="Show the sidebar"
        @click="setSidebarCollapsed(false)"
      >
        <PanelLeftOpen class="size-4" />
      </button>
    </div>
    <RepoSidebar
      v-else
      ref="sidebar"
      :style="{ width: `${sidebarWidth.width.value}px`, maxWidth: '40%' }"
      :repos="repos"
      :sessions="allSessions"
      :selected-id="selectedRepoId"
      :waiting="waitingRepos"
      :error="repoError"
      @select="selectedRepoId = $event"
      @open="openFromSearch"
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
    <!-- The gap between the sidebar and the pane, which the resize handle straddles. -->
    <div v-if="!sidebarCollapsed" class="w-2 shrink-0" />

    <!-- The agent's view draws its own panes, its side panel floating beside it. -->
    <main v-if="openSession" class="flex min-w-0 flex-1 flex-col" :class="screen.show === 'review' && 'pane'">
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

    <main v-else class="pane flex min-w-0 flex-1 flex-col">
      <div class="@container/header shrink-0">
      <header class="flex items-center gap-2.5 px-5 py-3 @max-[660px]/header:px-3">
        <div class="min-w-0 flex-1">
          <h1 class="truncate font-display text-[15px] leading-tight font-semibold">
            {{ selectedRepo?.name ?? "All repositories" }}
          </h1>
          <p v-if="selectedRepo" class="mt-px truncate text-[11.5px] text-fg-3" :title="selectedRepo.path">{{ selectedRepo.path }}</p>
        </div>
        <template v-if="selectedRepo">
          <nav class="seg shrink-0" aria-label="Repository view">
            <button
              v-for="v in (['sessions', 'backlog'] as const)"
              :key="v"
              :aria-pressed="showBacklog === (v === 'backlog')"
              class="hover:text-fg"
              @click="showList(v)"
            >
              {{ v === "sessions" ? "Sessions" : "Backlog" }}
            </button>
          </nav>
          <span class="mx-0.5 h-[18px] w-px shrink-0 bg-line-strong" aria-hidden="true" />
          <button
            class="btn btn-icon"
            title="Run commands: the repository's dev commands, which a session's Run button starts in its worktree"
            @click="editingRunCommands = selectedRepo ?? null"
          >
            <Rocket class="size-4" /> <span class="sr-only">Run commands</span>
          </button>
          <button
            class="btn btn-icon"
            title="Repo settings: this repository's settings, such as the Claude config folder its agents use"
            @click="editingRepoSettings = selectedRepo ?? null"
          >
            <SlidersHorizontal class="size-4" /> <span class="sr-only">Repo settings</span>
          </button>
          <button
            class="btn btn-icon btn-danger"
            title="Remove: stop tracking this repository in Agent Studio; nothing in its folder changes"
            @click="removingRepo = selectedRepo ?? null"
          >
            <Trash2 class="size-4" /> <span class="sr-only">Remove</span>
          </button>
        </template>
        <span
          v-if="waitingCount"
          class="pill shrink-0 [--tone:var(--color-warn)]"
          :title="`${waitingCount} waiting on you: open items and staged sessions, across all repositories`"
        >
          <span class="size-1.5 rounded-full bg-current" aria-hidden="true"></span>{{ waitingCount }}<span class="@max-[660px]/header:sr-only"> waiting on you</span>
        </span>
        <button :disabled="repos.length === 0" class="btn btn-primary" @click="showNewFeature = true">
          <Plus class="size-3.5" /> New feature
        </button>
      </header>
      </div>

      <section v-if="showBacklog && selectedRepo" class="flex min-h-0 min-w-0 flex-1 overflow-hidden">
        <BacklogView :key="selectedRepo.id" :repo="selectedRepo" @start="startTask" />
      </section>
      <section v-else class="flex-1 overflow-y-auto px-5 pt-1 pb-5">
        <RepoRuns v-if="selectedRepo" :key="selectedRepo.id" :sessions="sessions" @open="openTerminal" />
        <p v-if="loadError" class="py-4 text-sm text-danger">{{ loadError }}</p>
        <p v-else-if="repos.length === 0" class="py-10 text-center text-sm text-fg-3">
          Add a repository to get started.
        </p>
        <p v-else-if="sessions.length === 0 && shownStaged.length === 0" class="py-10 text-center text-sm text-fg-3">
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
