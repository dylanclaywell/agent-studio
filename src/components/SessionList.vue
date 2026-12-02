<script setup lang="ts">
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { modeLabel, type Repository, type Session } from "../types";

const props = defineProps<{ sessions: Session[]; repos: Repository[]; showRepo: boolean }>();
const emit = defineEmits<{ remove: [session: Session]; open: [session: Session] }>();

function repoName(id: string) {
  return props.repos.find((r) => r.id === id)?.name ?? "unknown repository";
}
</script>

<template>
  <ul class="divide-y divide-zinc-200 dark:divide-zinc-800">
    <li v-for="s in sessions" :key="s.id" class="flex items-start gap-4 py-3">
      <div class="min-w-0 flex-1">
        <div class="flex items-center gap-2">
          <button
            class="truncate font-medium hover:underline"
            title="Open chat"
            @click="emit('open', s)"
          >
            {{ s.branchName }}
          </button>
          <span
            class="rounded bg-zinc-100 px-1.5 py-0.5 text-xs text-zinc-600 dark:bg-zinc-800 dark:text-zinc-300"
          >
            {{ s.status }}
          </span>
        </div>
        <div class="mt-0.5 text-xs text-zinc-500">
          <span v-if="showRepo">{{ repoName(s.repoId) }} · </span>
          from {{ s.baseBranch }} · {{ modeLabel(s.workingMode) }} ·
          {{ s.copiedFiles.length }} file{{ s.copiedFiles.length === 1 ? "" : "s" }} copied
        </div>
        <div class="mt-0.5 truncate font-mono text-xs text-zinc-500" :title="s.worktreePath">
          {{ s.worktreePath }}
        </div>
      </div>
      <div class="flex shrink-0 gap-2">
        <button
          class="rounded px-2 py-1 text-xs hover:bg-zinc-100 dark:hover:bg-zinc-800"
          @click="emit('open', s)"
        >
          Chat
        </button>
        <button
          class="rounded px-2 py-1 text-xs hover:bg-zinc-100 dark:hover:bg-zinc-800"
          @click="revealItemInDir(s.worktreePath)"
        >
          Show folder
        </button>
        <button
          class="rounded px-2 py-1 text-xs text-red-600 hover:bg-red-50 dark:text-red-400 dark:hover:bg-red-950"
          @click="emit('remove', s)"
        >
          Remove
        </button>
      </div>
    </li>
  </ul>
</template>
