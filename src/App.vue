<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { open } from "@tauri-apps/plugin-dialog";
import { api, errorMessage } from "./api";
import type { Repository, Session } from "./types";
import RepoSidebar from "./components/RepoSidebar.vue";
import Dashboard from "./components/Dashboard.vue";
import NewFeatureDialog from "./components/NewFeatureDialog.vue";
import RemoveSessionDialog from "./components/RemoveSessionDialog.vue";
import ChatView from "./components/ChatView.vue";
import ReviewView from "./components/ReviewView.vue";
import TerminalView from "./components/TerminalView.vue";
import { running as inTerminal } from "./terminals";
import { onSessionEvent, startSessionEvents } from "./chat/store";
import { syncSession } from "./chat/sessionSync";
import { attention, dropSession, startAttention } from "./attention";
import { saveSidebarCollapsed, savedSidebarCollapsed } from "./sidebar";

const repos = ref<Repository[]>([]);
const sessions = ref<Session[]>([]);
const selectedRepoId = ref<string | null>(null);
const repoError = ref<string | null>(null);
const loadError = ref<string | null>(null);

const showNewFeature = ref(false);

// Collapsing the sidebar gives the open view (e.g. a diff) the whole window.
const sidebarCollapsed = ref(savedSidebarCollapsed());
function setSidebarCollapsed(collapsed: boolean) {
  sidebarCollapsed.value = collapsed;
  saveSidebarCollapsed(collapsed);
}
const removing = ref<Session | null>(null);

const selectedRepo = computed(() => repos.value.find((r) => r.id === selectedRepoId.value));

const openSessionId = ref<string | null>(null);
const openSession = computed(() => sessions.value.find((s) => s.id === openSessionId.value));
/** The attention item to scroll to when the chat opens. */
const focusItemId = ref<string | null>(null);

/** Which view of the open session is showing. */
const openView = ref<"chat" | "review" | "terminal">("chat");

function openChat(session: Session, itemId?: string) {
  // A session in a terminal is answered there; its items come from its hooks.
  if (inTerminal.has(session.id)) return openTerminal(session);
  focusItemId.value = itemId ?? null;
  openView.value = "chat";
  openSessionId.value = session.id;
}

function openReview(session: Session) {
  focusItemId.value = null;
  openView.value = "review";
  openSessionId.value = session.id;
}

function openTerminal(session: Session) {
  focusItemId.value = null;
  openView.value = "terminal";
  openSessionId.value = session.id;
}

// Live updates from running agents. Listening starts once and lasts as long as the app.
let stopListening: (() => void) | null = null;
let stopAttention: (() => void) | null = null;
const stopSync = onSessionEvent((e) => syncSession(sessions.value, e));
onUnmounted(() => {
  stopSync();
  stopAttention?.();
  stopListening?.();
});

async function loadRepos() {
  repos.value = await api.listRepositories();
}

async function loadSessions() {
  try {
    sessions.value = await api.listSessions(selectedRepoId.value ?? undefined);
    loadError.value = null;
  } catch (e) {
    loadError.value = errorMessage(e);
  }
}

async function addRepository() {
  repoError.value = null;
  const picked = await open({ directory: true, title: "Choose a git repository" });
  if (typeof picked !== "string") return;
  try {
    const repo = await api.addRepository(picked);
    await loadRepos();
    selectedRepoId.value = repo.id;
  } catch (e) {
    repoError.value = errorMessage(e);
  }
}

function onCreated() {
  showNewFeature.value = false;
  loadSessions();
}

function onRemoved() {
  if (removing.value) dropSession(attention.items, removing.value.id);
  removing.value = null;
  loadSessions();
}

watch(selectedRepoId, loadSessions);
onMounted(async () => {
  try {
    stopListening = await startSessionEvents();
    stopAttention = await startAttention();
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
  <div class="flex h-screen bg-white text-zinc-900 dark:bg-zinc-950 dark:text-zinc-100">
    <button
      v-if="sidebarCollapsed"
      class="flex w-6 shrink-0 justify-center border-r border-zinc-200 pt-3 text-sm text-zinc-500 hover:bg-zinc-100 dark:border-zinc-800 dark:hover:bg-zinc-900"
      title="Show the sidebar"
      @click="setSidebarCollapsed(false)"
    >
      »
    </button>
    <RepoSidebar
      v-else
      :repos="repos"
      :selected-id="selectedRepoId"
      :error="repoError"
      @select="selectedRepoId = $event"
      @add="addRepository"
      @collapse="setSidebarCollapsed(true)"
    />

    <main v-if="openSession" class="flex min-w-0 flex-1 flex-col">
      <ReviewView
        v-if="openView === 'review'"
        :key="`review-${openSession.id}`"
        :session="openSession"
        @back="openSessionId = null"
        @chat="openChat(openSession)"
        @terminal="openTerminal(openSession)"
      />
      <TerminalView
        v-else-if="openView === 'terminal'"
        :key="`terminal-${openSession.id}`"
        :session="openSession"
        @back="openSessionId = null"
        @chat="openChat(openSession)"
        @review="openReview(openSession)"
      />
      <ChatView
        v-else
        :key="openSession.id"
        :session="openSession"
        :focus-item-id="focusItemId"
        @back="openSessionId = null"
        @review="openReview(openSession)"
        @terminal="openTerminal(openSession)"
      />
    </main>

    <main v-else class="flex min-w-0 flex-1 flex-col">
      <header
        class="flex items-center justify-between border-b border-zinc-200 px-6 py-3 dark:border-zinc-800"
      >
        <div class="min-w-0">
          <h1 class="truncate text-base font-semibold">
            {{ selectedRepo?.name ?? "All repositories" }}
          </h1>
          <p v-if="selectedRepo" class="truncate text-xs text-zinc-500">{{ selectedRepo.path }}</p>
        </div>
        <span
          v-if="attention.items.length"
          class="mr-auto ml-3 shrink-0 rounded-full bg-amber-100 px-2 py-0.5 text-xs font-medium text-amber-800 dark:bg-amber-900 dark:text-amber-200"
          title="Open items across all sessions"
        >
          {{ attention.items.length }} waiting on you
        </span>
        <button
          :disabled="repos.length === 0"
          class="rounded bg-zinc-900 px-3 py-1.5 text-sm text-white disabled:opacity-40 dark:bg-zinc-100 dark:text-zinc-900"
          @click="showNewFeature = true"
        >
          New feature
        </button>
      </header>

      <section class="flex-1 overflow-y-auto px-6 py-2">
        <p v-if="loadError" class="py-4 text-sm text-red-600 dark:text-red-400">{{ loadError }}</p>
        <p v-else-if="repos.length === 0" class="py-10 text-center text-sm text-zinc-500">
          Add a repository to get started.
        </p>
        <p v-else-if="sessions.length === 0" class="py-10 text-center text-sm text-zinc-500">
          No sessions yet. Start one with “New feature”.
        </p>
        <Dashboard
          v-else
          :sessions="sessions"
          :repos="repos"
          :show-repo="selectedRepoId === null"
          :items="attention.items"
          @remove="removing = $event"
          @open="openChat"
          @review="openReview"
        />
      </section>
    </main>

    <NewFeatureDialog
      v-if="showNewFeature"
      :repos="repos"
      :initial-repo-id="selectedRepoId"
      @close="showNewFeature = false"
      @created="onCreated"
    />
    <RemoveSessionDialog
      v-if="removing"
      :session="removing"
      @close="removing = null"
      @removed="onRemoved"
    />
  </div>
</template>
