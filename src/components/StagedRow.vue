<script setup lang="ts">
import { ref } from "vue";
import { X } from "@lucide/vue";
import { api, errorMessage } from "../api";
import type { StagedSession } from "../types";

// A session the project manager staged. It looks like a session's card, dashed because
// nothing exists behind it yet; clicking it opens the New feature form filled in.
const props = defineProps<{ staged: StagedSession; repoName: string | null }>();
const emit = defineEmits<{ open: [] }>();

const error = ref<string | null>(null);

// The card goes when the backend reports the change.
async function dismiss() {
  error.value = null;
  try {
    await api.dismissStaged(props.staged.id);
  } catch (e) {
    error.value = errorMessage(e);
  }
}
</script>

<template>
  <li
    class="relative rounded-lg border border-l-4 border-dashed border-ink-300 bg-white px-4 py-3 shadow-sm transition-colors hover:border-ink-400 hover:bg-ink-50 dark:border-ink-700 dark:bg-ink-900 dark:hover:border-ink-500 dark:hover:bg-ink-800"
  >
    <div class="flex items-start gap-4">
      <div class="min-w-0 flex-1">
        <div class="flex items-center gap-2">
          <!-- As on a session's card, the name's click area covers the whole card. -->
          <button
            class="truncate font-medium after:absolute after:inset-0 after:rounded-lg focus-visible:outline-none focus-visible:after:ring-2 focus-visible:after:ring-accent"
            title="Review it and create the session"
            @click="emit('open')"
          >
            {{ staged.branchName }}
          </button>
          <span v-if="staged.taskId !== null" class="text-xs text-ink-500" title="The backlog task it's for">
            #{{ staged.taskId }}
          </span>
          <span class="rounded bg-current/10 px-1.5 py-0.5 text-xs text-violet-700 dark:text-violet-400">STAGED</span>
        </div>
        <div class="mt-0.5 text-xs text-ink-500">
          <span v-if="repoName">{{ repoName }} · </span>Staged by the project manager, not started
        </div>
        <div class="mt-1 truncate text-sm" :title="staged.title">{{ staged.title }}</div>
        <p v-if="error" class="mt-1 text-sm text-red-600 dark:text-red-400">{{ error }}</p>
      </div>
      <button
        class="relative z-10 inline-flex shrink-0 items-center gap-1 rounded px-2 py-1 text-xs hover:bg-ink-200 dark:hover:bg-ink-700"
        title="Remove this without creating a session"
        @click="dismiss"
      >
        <X class="size-3.5" /> Dismiss
      </button>
    </div>
  </li>
</template>
