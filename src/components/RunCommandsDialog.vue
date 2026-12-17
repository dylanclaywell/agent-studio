<script setup lang="ts">
// Edits a repository's dev commands (backlog #22): stored in the app's database, shared
// by every session of the repository, started together by the Run button. For now it
// edits only the default run configuration's commands (backlog #45).
import { onMounted, ref } from "vue";
import { open } from "@tauri-apps/plugin-dialog";
import { ArrowDown, ArrowUp, FolderOpen, Plus, Trash2 } from "@lucide/vue";
import { api, errorMessage } from "../api";
import type { Repository, RunCommand, RunConfiguration } from "../types";
import {
  blankCommand,
  defaultConfiguration,
  moved,
  relativeFolder,
  withDefaultCommands,
  withoutBlankRows,
} from "../runCommands";
import ModalShell from "./ModalShell.vue";

const props = defineProps<{ repo: Repository }>();
const emit = defineEmits<{ close: []; saved: [configurations: RunConfiguration[]] }>();

const configurations = ref<RunConfiguration[]>([]);
const rows = ref<RunCommand[]>([]);
const loaded = ref(false);
const error = ref<string | null>(null);
const busy = ref(false);

onMounted(async () => {
  try {
    configurations.value = await api.listRunConfigurations(props.repo.id);
    const list = defaultConfiguration(configurations.value)?.commands ?? [];
    rows.value = list.length ? list.map((c) => ({ ...c })) : [blankCommand()];
    loaded.value = true;
  } catch (e) {
    error.value = errorMessage(e);
  }
});

function move(i: number, by: -1 | 1) {
  rows.value = moved(rows.value, i, by);
}

// Picks the folder in the main checkout; worktrees share its layout, so the relative
// path works in every session.
async function pickFolder(row: RunCommand) {
  const start = row.folder ? `${props.repo.path}/${row.folder}` : props.repo.path;
  const picked = await open({ directory: true, defaultPath: start, title: "Choose the folder to run in" });
  if (typeof picked !== "string") return;
  const folder = relativeFolder(props.repo.path, picked);
  if (folder === null) {
    error.value = `Choose a folder inside ${props.repo.path}`;
    return;
  }
  error.value = null;
  row.folder = folder;
}

async function save() {
  busy.value = true;
  error.value = null;
  try {
    const next = withDefaultCommands(configurations.value, withoutBlankRows(rows.value));
    emit("saved", await api.setRunConfigurations(props.repo.id, next));
  } catch (e) {
    error.value = errorMessage(e);
  } finally {
    busy.value = false;
  }
}

const input =
  "w-full rounded border border-ink-300 bg-transparent px-2 py-1 text-sm dark:border-ink-700";
</script>

<template>
  <ModalShell title="Run commands" wide @close="emit('close')">
    <p class="text-xs text-ink-500">
      Run opens Windows Terminal with one tab per command, each in PowerShell in its folder.
      Folders are relative to the worktree root (empty for the root). The same commands
      apply to every session of this repository.
    </p>

    <div v-if="loaded" class="mt-4 space-y-2">
      <div class="grid grid-cols-[7rem_11rem_1fr_auto] gap-2 text-xs text-ink-500">
        <span>Name</span><span>Folder</span><span>Command</span><span />
      </div>
      <div
        v-for="(row, i) in rows"
        :key="i"
        class="grid grid-cols-[7rem_11rem_1fr_auto] items-center gap-2"
      >
        <input v-model="row.name" :class="input" placeholder="API" aria-label="Name" />
        <div class="flex items-center gap-1">
          <input v-model="row.folder" :class="input" class="min-w-0 font-mono" placeholder="src/Server" aria-label="Folder" />
          <button
            class="shrink-0 rounded p-1 hover:bg-ink-100 dark:hover:bg-ink-800"
            title="Choose the folder in the main checkout"
            @click="pickFolder(row)"
          >
            <FolderOpen class="size-3.5" />
          </button>
        </div>
        <input v-model="row.command" :class="input" class="font-mono" placeholder="dotnet watch run" aria-label="Command" />
        <div class="flex">
          <button
            class="rounded p-1 hover:bg-ink-100 disabled:opacity-30 dark:hover:bg-ink-800"
            title="Move up"
            :disabled="i === 0"
            @click="move(i, -1)"
          >
            <ArrowUp class="size-3.5" />
          </button>
          <button
            class="rounded p-1 hover:bg-ink-100 disabled:opacity-30 dark:hover:bg-ink-800"
            title="Move down"
            :disabled="i === rows.length - 1"
            @click="move(i, 1)"
          >
            <ArrowDown class="size-3.5" />
          </button>
          <button
            class="rounded p-1 hover:bg-ink-100 dark:hover:bg-ink-800"
            title="Remove"
            @click="rows.splice(i, 1)"
          >
            <Trash2 class="size-3.5" />
          </button>
        </div>
      </div>
      <button
        class="inline-flex items-center gap-1 rounded px-2 py-1 text-xs hover:bg-ink-100 dark:hover:bg-ink-800"
        @click="rows.push(blankCommand())"
      >
        <Plus class="size-3.5" /> Add command
      </button>
    </div>

    <p v-if="error" class="mt-3 text-sm text-red-600 dark:text-red-400">{{ error }}</p>

    <div class="mt-5 flex justify-end gap-2">
      <button
        class="rounded px-3 py-1.5 text-sm hover:bg-ink-100 dark:hover:bg-ink-800"
        @click="emit('close')"
      >
        Cancel
      </button>
      <button
        :disabled="busy || !loaded"
        class="rounded bg-accent px-3 py-1.5 text-sm font-medium text-accent-ink hover:bg-accent-strong disabled:opacity-40"
        @click="save"
      >
        {{ busy ? "Saving…" : "Save" }}
      </button>
    </div>
  </ModalShell>
</template>
