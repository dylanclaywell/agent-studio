<script setup lang="ts">
import { ref } from "vue";
import { api, errorMessage } from "../api";
import type { Session } from "../types";
import ModalShell from "./ModalShell.vue";

const props = defineProps<{ session: Session }>();
const emit = defineEmits<{ close: []; removed: [] }>();

const force = ref(false);
const deleteBranch = ref(false);
const error = ref<string | null>(null);
const busy = ref(false);

async function remove() {
  busy.value = true;
  error.value = null;
  try {
    await api.removeSession(props.session.id, force.value, deleteBranch.value);
    emit("removed");
  } catch (e) {
    error.value = errorMessage(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <ModalShell title="Remove session" @close="emit('close')">
    <p class="text-sm">
      Remove the worktree for <span class="font-mono">{{ session.branchName }}</span>?
    </p>
    <p class="mt-1 break-all font-mono text-xs text-zinc-500">{{ session.worktreePath }}</p>

    <div class="mt-4 space-y-2 text-sm">
      <label class="flex items-start gap-2">
        <input v-model="deleteBranch" type="checkbox" class="mt-0.5" />
        <span>Also delete the branch <span class="font-mono">{{ session.branchName }}</span></span>
      </label>
      <label class="flex items-start gap-2">
        <input v-model="force" type="checkbox" class="mt-0.5" />
        <span>Force: discard uncommitted changes in the worktree</span>
      </label>
    </div>

    <p v-if="error" class="mt-3 text-sm text-red-600 dark:text-red-400">{{ error }}</p>

    <div class="mt-5 flex justify-end gap-2">
      <button
        class="rounded px-3 py-1.5 text-sm hover:bg-zinc-100 dark:hover:bg-zinc-800"
        @click="emit('close')"
      >
        Cancel
      </button>
      <button
        :disabled="busy"
        class="rounded bg-red-600 px-3 py-1.5 text-sm text-white disabled:opacity-40"
        @click="remove"
      >
        {{ busy ? "Removing…" : "Remove" }}
      </button>
    </div>
  </ModalShell>
</template>
