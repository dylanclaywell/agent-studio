<script setup lang="ts">
import { computed, ref } from "vue";
import { api, errorMessage } from "../api";
import type { Repository, Session } from "../types";
import { sessionsBlockingRemoval } from "../repositories";
import ModalShell from "./ModalShell.vue";

const props = defineProps<{ repo: Repository; sessions: Session[] }>();
const emit = defineEmits<{ close: []; removed: [] }>();

const blocking = computed(() => sessionsBlockingRemoval(props.sessions, props.repo.id));
const error = ref<string | null>(null);
const busy = ref(false);

async function remove() {
  busy.value = true;
  error.value = null;
  try {
    await api.removeRepository(props.repo.id);
    emit("removed");
  } catch (e) {
    error.value = errorMessage(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <ModalShell title="Remove repository" @close="emit('close')">
    <template v-if="blocking.length">
      <p class="text-sm">
        {{ repo.name }} still has sessions. Remove them first; each has a worktree and a
        branch on disk.
      </p>
      <ul class="mt-2 list-disc pl-5 text-sm">
        <li v-for="s in blocking" :key="s.id">{{ s.title }}</li>
      </ul>
    </template>
    <template v-else>
      <p class="text-sm">Stop tracking {{ repo.name }} in Agent Studio?</p>
      <p class="mt-1 break-all font-mono text-xs text-fg-3">{{ repo.path }}</p>
      <p class="mt-3 text-sm text-fg-3">
        Its project manager agent is ended and forgotten, along with its run commands.
        Nothing in the folder changes, and you can add it again later.
      </p>
    </template>

    <p v-if="error" class="mt-3 text-sm text-danger">{{ error }}</p>

    <div class="mt-5 flex justify-end gap-2">
      <button
        class="btn btn-outline"
        @click="emit('close')"
      >
        {{ blocking.length ? "Close" : "Cancel" }}
      </button>
      <button
        v-if="!blocking.length"
        :disabled="busy"
        class="btn btn-danger-solid"
        @click="remove"
      >
        {{ busy ? "Removing…" : "Remove" }}
      </button>
    </div>
  </ModalShell>
</template>
