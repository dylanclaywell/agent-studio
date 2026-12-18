<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { Info as InfoIcon, RefreshCw, X } from "@lucide/vue";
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

// Renaming the branch: the worktree folder keeps its name. The new name reaches the
// session list through the session-branch event.
const renaming = ref(false);
const newName = ref("");
const tellAgent = ref(true);
const renameError = ref<string | null>(null);
const renameBusy = ref(false);

function startRename() {
  newName.value = props.session.branchName;
  tellAgent.value = true;
  renameError.value = null;
  renaming.value = true;
}

async function rename() {
  renameBusy.value = true;
  try {
    await api.renameBranch(props.session.id, newName.value, tellAgent.value);
    renaming.value = false;
  } catch (e) {
    renameError.value = errorMessage(e);
  } finally {
    renameBusy.value = false;
  }
}
</script>

<template>
  <aside class="flex min-h-0 flex-col">
    <div class="flex items-center gap-1.5 px-3.5 pt-3 pb-2">
      <InfoIcon class="size-4 shrink-0 text-fg-2" />
      <span class="flex-1 font-display text-[13px] font-semibold">Info</span>
      <button class="btn btn-sm btn-icon" title="Check the settings files again" aria-label="Check the settings files again" @click="reload">
        <RefreshCw class="size-3.5" />
      </button>
      <button class="btn btn-sm btn-icon" title="Hide info" aria-label="Hide info" @click="emit('close')">
        <X class="size-3.5" />
      </button>
    </div>

    <div class="min-h-0 flex-1 space-y-5 overflow-y-auto px-3.5 pt-1 pb-4 text-sm">
      <section>
        <h2 class="mb-1.5 text-[11.5px] font-semibold text-fg-3">Session</h2>
        <dl class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-0.5 text-xs">
          <template v-if="session.kind === 'pm'">
            <dt class="text-fg-3">Runs in</dt>
            <dd>the main checkout, on whatever branch it's on</dd>
          </template>
          <dt v-if="session.kind !== 'pm'" class="text-fg-3">Branch</dt>
          <dd v-if="session.kind !== 'pm'" class="flex min-w-0 items-center gap-2">
            <span class="truncate">{{ session.branchName }} (from {{ session.baseBranch }})</span>
            <button
              v-if="!renaming"
              class="btn btn-sm shrink-0"
              title="Rename the branch (the worktree folder keeps its name)"
              @click="startRename"
            >
              Rename
            </button>
          </dd>
          <dt class="text-fg-3">{{ session.kind === "pm" ? "Folder" : "Worktree" }}</dt>
          <dd class="break-all">{{ session.worktreePath }}</dd>
          <template v-if="session.taskId !== null">
            <dt class="text-fg-3">Task</dt>
            <dd>#{{ session.taskId }} in the backlog</dd>
          </template>
          <dt class="text-fg-3">Mode</dt>
          <dd>{{ modeLabel(mode) }}</dd>
          <dt class="text-fg-3">Session id</dt>
          <dd class="break-all">{{ session.claudeSessionId }}</dd>
        </dl>
        <form v-if="renaming" class="mt-3 space-y-2 rounded-card border border-line bg-raised p-2.5" @submit.prevent="rename">
          <label class="block text-xs text-fg-2">
            New branch name
            <input
              v-model="newName"
              class="field mt-1"
              autofocus
              @keydown.esc.prevent="renaming = false"
            />
          </label>
          <label class="flex items-center gap-2 text-xs">
            <input v-model="tellAgent" type="checkbox" class="accent-accent" />
            Tell the agent (sends it a short note with the new name)
          </label>
          <p class="text-[11px] text-fg-3">The worktree folder keeps its name. Only between turns.</p>
          <p v-if="renameError" class="text-xs text-danger">{{ renameError }}</p>
          <div class="flex gap-2">
            <button
              type="submit"
              class="btn btn-sm btn-primary"
              :disabled="renameBusy || !newName.trim() || newName.trim() === session.branchName"
            >
              Rename branch
            </button>
            <button type="button" class="btn btn-sm" @click="renaming = false">
              Cancel
            </button>
          </div>
        </form>
      </section>

      <section v-if="session.firstMessage">
        <h2 class="mb-1.5 text-[11.5px] font-semibold text-fg-3">First message</h2>
        <details class="text-xs">
          <summary class="cursor-pointer text-fg-3">What the agent was started with</summary>
          <pre class="mt-1.5 rounded-control border border-line bg-raised p-2 whitespace-pre-wrap break-words font-sans">{{ session.firstMessage }}</pre>
        </details>
      </section>

      <section>
        <h2 class="mb-1.5 text-[11.5px] font-semibold text-fg-3">Settings</h2>
        <p v-if="error" class="mb-2 text-xs text-danger">{{ error }}</p>
        <ul class="space-y-1.5">
          <li v-for="f in files" :key="f.kind" class="flex items-center gap-2">
            <div class="min-w-0 flex-1">
              <div class="text-xs">{{ SETTINGS_LABELS[f.kind] }}</div>
              <div class="truncate text-[11px] text-fg-3" :title="f.path">
                {{ f.exists ? f.path : "not created" }}
              </div>
            </div>
            <button
              v-if="f.exists"
              class="btn btn-sm btn-outline"
              @click="open(f)"
            >
              Open
            </button>
            <button
              v-else-if="f.kind === 'local'"
              class="btn btn-sm btn-outline"
              title="Create .claude/settings.local.json in the worktree (kept out of git) and open it"
              @click="createLocal"
            >
              Create
            </button>
          </li>
        </ul>
        <p class="mt-3 text-[11px] text-fg-3">
          The agent reads settings when it starts: End agent and Start agent to apply changes.
        </p>
      </section>
    </div>
  </aside>
</template>
