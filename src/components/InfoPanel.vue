<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { api, errorMessage } from "../api";
import { stop } from "../chat/actions";
import type { ChatState } from "../chat/chat";
import { SETTINGS_LABELS, canRestart, infoSections, mcpProblem, mcpServers } from "../info";
import { modeLabel, type Session, type SettingsFile } from "../types";

const props = defineProps<{ session: Session; chat: ChatState }>();
const emit = defineEmits<{ close: [] }>();

const files = ref<SettingsFile[]>([]);
const error = ref<string | null>(null);
const restarting = ref(false);

async function reload() {
  try {
    files.value = await api.listSettingsFiles(props.session.id);
    error.value = null;
  } catch (e) {
    error.value = errorMessage(e);
  }
}
onMounted(reload);

async function open(file: SettingsFile) {
  try {
    await api.openSettingsFile(props.session.id, file.kind);
    error.value = null;
  } catch (e) {
    error.value = errorMessage(e);
  }
}

async function createLocal() {
  try {
    await api.createLocalSettings(props.session.id);
    await reload();
    const local = files.value.find((f) => f.kind === "local");
    if (local) await open(local);
  } catch (e) {
    error.value = errorMessage(e);
  }
}

async function restart() {
  restarting.value = true;
  try {
    await stop(props.session.id);
  } finally {
    restarting.value = false;
  }
}

const init = computed(() => props.chat.init);
const servers = computed(() => mcpServers(init.value?.mcpServers));
const sections = computed(() => infoSections(init.value));
const mode = computed(() => props.session.currentMode ?? props.session.workingMode);
</script>

<template>
  <aside class="flex min-h-0 flex-col border-l border-zinc-200 dark:border-zinc-800">
    <div class="flex items-center gap-2 border-b border-zinc-200 px-4 py-2 dark:border-zinc-800">
      <span class="flex-1 text-sm font-semibold">Info</span>
      <button
        class="rounded px-1.5 py-0.5 text-xs hover:bg-zinc-100 dark:hover:bg-zinc-800"
        title="Check the settings files again"
        @click="reload"
      >
        ↻
      </button>
      <button
        class="rounded px-1.5 py-0.5 text-xs hover:bg-zinc-100 dark:hover:bg-zinc-800"
        title="Hide info"
        @click="emit('close')"
      >
        ✕
      </button>
    </div>

    <div class="min-h-0 flex-1 space-y-5 overflow-y-auto px-4 py-3 text-sm">
      <section>
        <h2 class="mb-1 text-xs font-semibold uppercase text-zinc-500">Session</h2>
        <dl class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-0.5 text-xs">
          <dt class="text-zinc-500">Branch</dt>
          <dd class="truncate">{{ session.branchName }} (from {{ session.baseBranch }})</dd>
          <dt class="text-zinc-500">Worktree</dt>
          <dd class="break-all">{{ session.worktreePath }}</dd>
          <dt class="text-zinc-500">Mode</dt>
          <dd>{{ modeLabel(mode) }}</dd>
          <template v-if="init">
            <dt class="text-zinc-500">Model</dt>
            <dd>{{ init.model ?? "unknown" }}</dd>
            <dt class="text-zinc-500">CLI</dt>
            <dd>{{ init.claudeCodeVersion ?? "unknown" }}</dd>
          </template>
          <dt class="text-zinc-500">Session id</dt>
          <dd class="break-all">{{ session.claudeSessionId }}</dd>
        </dl>
      </section>

      <section>
        <h2 class="mb-1 text-xs font-semibold uppercase text-zinc-500">Settings</h2>
        <p v-if="error" class="mb-2 text-xs text-red-600 dark:text-red-400">{{ error }}</p>
        <ul class="space-y-1.5">
          <li v-for="f in files" :key="f.kind" class="flex items-center gap-2">
            <div class="min-w-0 flex-1">
              <div class="text-xs">{{ SETTINGS_LABELS[f.kind] }}</div>
              <div class="truncate text-[11px] text-zinc-500" :title="f.path">
                {{ f.exists ? f.path : "not created" }}
              </div>
            </div>
            <button
              v-if="f.exists"
              class="shrink-0 rounded border border-zinc-300 px-2 py-0.5 text-xs hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
              @click="open(f)"
            >
              Open
            </button>
            <button
              v-else-if="f.kind === 'local'"
              class="shrink-0 rounded border border-zinc-300 px-2 py-0.5 text-xs hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
              title="Create .claude/settings.local.json in the worktree (kept out of git) and open it"
              @click="createLocal"
            >
              Create
            </button>
          </li>
        </ul>
        <div class="mt-3 flex items-center gap-2">
          <button
            class="rounded border border-zinc-300 px-2 py-0.5 text-xs hover:bg-zinc-100 disabled:opacity-50 dark:border-zinc-700 dark:hover:bg-zinc-800"
            :disabled="!canRestart(chat) || restarting"
            title="The agent reads settings when it starts. Stops it now; your next message starts it again."
            @click="restart"
          >
            Restart to apply
          </button>
          <span class="text-[11px] text-zinc-500">
            <template v-if="!chat.alive">Not running; the next message uses the current settings.</template>
            <template v-else-if="chat.pendingTurns > 0">Available when the current turn ends.</template>
          </span>
        </div>
      </section>

      <section>
        <h2 class="mb-1 text-xs font-semibold uppercase text-zinc-500">Loaded by the agent</h2>
        <p v-if="!init" class="text-xs text-zinc-500">
          Shown once the agent has started in this window (send a message).
        </p>
        <template v-else>
          <div class="mb-3">
            <h3 class="text-xs font-semibold">MCP servers</h3>
            <p v-if="servers.length === 0" class="text-xs text-zinc-500">None</p>
            <ul v-else class="text-xs">
              <li v-for="s in servers" :key="s.name">
                {{ s.name }}
                <span
                  v-if="s.status"
                  :class="mcpProblem(s) ? 'text-red-600 dark:text-red-400' : 'text-zinc-500'"
                >
                  · {{ s.status }}
                </span>
              </li>
            </ul>
          </div>
          <details v-for="sec in sections" :key="sec.title" class="mb-2">
            <summary class="cursor-pointer text-xs font-semibold">
              {{ sec.title }} <span class="font-normal text-zinc-500">({{ sec.items.length }})</span>
            </summary>
            <p class="mt-1 text-xs break-words text-zinc-600 dark:text-zinc-400">
              {{ sec.items.length ? sec.items.join(", ") : "None" }}
            </p>
          </details>
        </template>
      </section>
    </div>
  </aside>
</template>
