<script setup lang="ts">
// Edits a repository's run configurations (backlog #22, #45): stored in the app's
// database and shared by every session of the repository. Each configuration has its own
// commands, started together; Run starts the default one.
import { computed, onMounted, ref } from "vue";
import { open } from "@tauri-apps/plugin-dialog";
import { ArrowDown, ArrowUp, FolderOpen, Plus, Trash2 } from "@lucide/vue";
import { api, errorMessage } from "../api";
import type { Repository, RunCommand, RunConfiguration } from "../types";
import {
  blankCommand,
  draftConfigurations,
  forSaving,
  moved,
  relativeFolder,
  withConfigurationAdded,
  withDefault,
  withoutConfiguration,
} from "../runCommands";
import ModalShell from "./ModalShell.vue";

const props = defineProps<{ repo: Repository }>();
const emit = defineEmits<{ close: []; saved: [configurations: RunConfiguration[]] }>();

const configurations = ref<RunConfiguration[]>([]);
const loaded = ref(false);
const error = ref<string | null>(null);
const busy = ref(false);

onMounted(async () => {
  try {
    configurations.value = draftConfigurations(await api.listRunConfigurations(props.repo.id));
    loaded.value = true;
  } catch (e) {
    error.value = errorMessage(e);
  }
});

const defaultIndex = computed(() => configurations.value.findIndex((c) => c.isDefault));

function setDefault(event: Event) {
  configurations.value = withDefault(configurations.value, Number((event.target as HTMLSelectElement).value));
}

function moveConfiguration(i: number, by: -1 | 1) {
  configurations.value = moved(configurations.value, i, by);
}

function moveCommand(config: RunConfiguration, i: number, by: -1 | 1) {
  config.commands = moved(config.commands, i, by);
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
    emit("saved", await api.setRunConfigurations(props.repo.id, forSaving(configurations.value)));
  } catch (e) {
    error.value = errorMessage(e);
  } finally {
    busy.value = false;
  }
}

const input =
  "w-full rounded border border-ink-300 bg-transparent px-2 py-1 text-sm dark:border-ink-700";
const icon = "rounded p-1 hover:bg-ink-100 disabled:opacity-30 dark:hover:bg-ink-800";
// The configuration's own buttons, on its tinted header.
const headerIcon = "rounded p-1 hover:bg-ink-200 disabled:opacity-30 dark:hover:bg-ink-700";
const add =
  "inline-flex items-center gap-1 rounded px-2 py-1 text-xs hover:bg-ink-100 dark:hover:bg-ink-800";
</script>

<template>
  <ModalShell title="Run commands" wide @close="emit('close')">
    <p class="text-xs text-ink-500">
      Each configuration's commands start together, each in its own tab in the Run panel
      below the agent, in PowerShell in its folder. Run starts the default configuration.
      Folders are relative to the worktree root (empty for the root). The same
      configurations apply to every session of this repository.
    </p>

    <div v-if="loaded" class="mt-4 space-y-3">
      <label v-if="configurations.length" class="flex items-center gap-2 text-sm">
        Default configuration:
        <select
          :value="defaultIndex"
          class="rounded border border-ink-300 bg-transparent px-2 py-1 text-sm dark:border-ink-700"
          @change="setDefault"
        >
          <option v-for="(c, ci) in configurations" :key="ci" :value="ci" class="dark:bg-ink-900">
            {{ c.name.trim() || "(unnamed)" }}
          </option>
        </select>
      </label>

      <section
        v-for="(config, ci) in configurations"
        :key="ci"
        class="overflow-hidden rounded border border-ink-200 dark:border-ink-700"
      >
        <div class="flex items-center gap-2 border-b border-ink-200 bg-ink-50 px-3 py-2 dark:border-ink-700 dark:bg-ink-800">
          <input
            v-model="config.name"
            :class="input"
            class="max-w-60 font-medium"
            placeholder="Configuration name"
            aria-label="Configuration name"
          />
          <span v-if="config.isDefault" class="text-xs text-ink-500">Default</span>
          <div class="ml-auto flex">
            <button :class="headerIcon" title="Move configuration up" :disabled="ci === 0" @click="moveConfiguration(ci, -1)">
              <ArrowUp class="size-3.5" />
            </button>
            <button
              :class="headerIcon"
              title="Move configuration down"
              :disabled="ci === configurations.length - 1"
              @click="moveConfiguration(ci, 1)"
            >
              <ArrowDown class="size-3.5" />
            </button>
            <button
              :class="headerIcon"
              title="Remove configuration"
              @click="configurations = withoutConfiguration(configurations, ci)"
            >
              <Trash2 class="size-3.5" />
            </button>
          </div>
        </div>

        <div class="space-y-2 p-3">
        <div v-if="config.commands.length" class="grid grid-cols-[7rem_11rem_1fr_auto] gap-2 text-xs text-ink-500">
          <span>Name</span><span>Folder</span><span>Command</span><span />
        </div>
        <div
          v-for="(row, i) in config.commands"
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
            <button :class="icon" title="Move up" :disabled="i === 0" @click="moveCommand(config, i, -1)">
              <ArrowUp class="size-3.5" />
            </button>
            <button
              :class="icon"
              title="Move down"
              :disabled="i === config.commands.length - 1"
              @click="moveCommand(config, i, 1)"
            >
              <ArrowDown class="size-3.5" />
            </button>
            <button :class="icon" title="Remove" @click="config.commands.splice(i, 1)">
              <Trash2 class="size-3.5" />
            </button>
          </div>
        </div>
        <button :class="add" @click="config.commands.push(blankCommand())">
          <Plus class="size-3.5" /> Add command
        </button>
        </div>
      </section>

      <button :class="add" @click="configurations = withConfigurationAdded(configurations)">
        <Plus class="size-3.5" /> Add configuration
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
