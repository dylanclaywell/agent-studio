<script setup lang="ts">
import { ref } from "vue";
import { api, errorMessage } from "../api";
import type { FolderState, Repository } from "../types";
import { listEntries } from "../setUpGit";
import ModalShell from "./ModalShell.vue";

const props = defineProps<{ folder: FolderState }>();
const emit = defineEmits<{ close: []; added: [repo: Repository] }>();

const commitFiles = ref(true);
const error = ref<string | null>(null);
const busy = ref(false);

async function setUp() {
  busy.value = true;
  error.value = null;
  try {
    emit("added", await api.setUpRepository(props.folder.path, commitFiles.value));
  } catch (e) {
    error.value = errorMessage(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <ModalShell title="Set up git" @close="emit('close')">
    <p class="break-all font-mono text-xs text-ink-500">{{ folder.path }}</p>
    <p class="mt-3 text-sm">
      <template v-if="folder.kind === 'notGit'">This folder isn't a git repository.</template>
      <template v-else>This repository has no commits yet.</template>
      Agent Studio runs each session in a git worktree and reviews its changes as a diff, so it
      can't use the folder without git.
    </p>
    <p class="mt-2 text-sm">
      Setting up will
      <template v-if="folder.kind === 'notGit'">run <span class="font-mono">git init</span> (on
        <span class="font-mono">main</span>) and</template>
      make a first commit, "Initial commit", with your git identity.
    </p>

    <label v-if="folder.entries.length > 0" class="mt-4 flex items-start gap-2 text-sm">
      <input v-model="commitFiles" type="checkbox" class="mt-0.5" />
      <span>
        Commit the folder's {{ folder.entries.length }}
        {{ folder.entries.length === 1 ? "item" : "items" }}, less anything
        <span class="font-mono">.gitignore</span> excludes
        <span class="mt-0.5 block break-all text-xs text-ink-500">{{ listEntries(folder.entries) }}</span>
        <span v-if="!commitFiles" class="mt-0.5 block text-xs text-ink-500">
          The first commit will be empty and the files stay untracked, so new sessions'
          worktrees won't have them.
        </span>
      </span>
    </label>

    <p v-if="error" class="mt-3 break-words text-sm text-red-600 dark:text-red-400">{{ error }}</p>

    <div class="mt-5 flex justify-end gap-2">
      <button
        class="rounded px-3 py-1.5 text-sm hover:bg-ink-100 dark:hover:bg-ink-800"
        @click="emit('close')"
      >
        Cancel
      </button>
      <button
        :disabled="busy"
        class="rounded bg-accent px-3 py-1.5 text-sm font-medium text-accent-ink hover:bg-accent-strong disabled:opacity-40"
        @click="setUp"
      >
        {{ busy ? "Setting up…" : "Set up git" }}
      </button>
    </div>
  </ModalShell>
</template>
