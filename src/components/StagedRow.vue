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
    class="card relative px-3.5 py-3 [--card-bg:transparent] [--card-border-style:dashed] [--card-border:var(--color-line-strong)] hover:[--card-border:var(--color-fg-3)]"
  >
    <div class="flex items-start gap-3.5">
      <div class="min-w-0 flex-1">
        <div class="flex items-center gap-2">
          <!-- As on a session's card, the name's click area covers the whole card. -->
          <button
            class="truncate text-[13.5px] font-semibold text-fg-2 after:absolute after:inset-0 after:rounded-card focus-visible:outline-none focus-visible:after:ring-2 focus-visible:after:ring-accent"
            title="Review it and create the session"
            @click="emit('open')"
          >
            {{ staged.branchName }}
          </button>
          <span v-if="staged.taskId !== null" class="text-[11.5px] text-fg-3" title="The backlog task it's for">
            #{{ staged.taskId }}
          </span>
          <span class="pill [--tone:var(--color-staged)]">staged</span>
        </div>
        <div class="mt-0.5 text-[11.5px] text-fg-3">
          <span v-if="repoName">{{ repoName }} · </span>Staged by the project manager, not started
        </div>
        <div class="mt-1.5 truncate text-[12.5px] text-fg-2" :title="staged.title">{{ staged.title }}</div>
        <p v-if="error" class="mt-1 text-sm text-danger">{{ error }}</p>
      </div>
      <button
        class="btn btn-sm relative z-10"
        title="Remove this without creating a session"
        @click="dismiss"
      >
        <X class="size-3.5" /> Dismiss
      </button>
    </div>
  </li>
</template>
