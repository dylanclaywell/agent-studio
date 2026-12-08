<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { api, errorMessage } from "../api";
import { SETTINGS_LABELS } from "../info";
import { modeLabel, type Session, type SettingsFile } from "../types";

const props = defineProps<{ session: Session }>();
const emit = defineEmits<{ close: [] }>();

const files = ref<SettingsFile[]>([]);
const error = ref<string | null>(null);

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
        <p class="mt-3 text-[11px] text-zinc-500">
          The agent reads settings when it starts: End agent and Start agent to apply changes.
        </p>
      </section>
    </div>
  </aside>
</template>
