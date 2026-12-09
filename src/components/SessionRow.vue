<script setup lang="ts">
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { modeLabel, sessionName, type Session } from "../types";
import { Bot, FolderOpen, GitCompare, Trash2 } from "@lucide/vue";

defineProps<{ session: Session; repoName: string | null }>();
const emit = defineEmits<{ remove: []; open: []; review: [] }>();
</script>

<template>
  <li class="py-3">
    <div class="flex items-start gap-4">
      <div class="min-w-0 flex-1">
        <div class="flex items-center gap-2">
          <button class="truncate font-medium hover:underline" title="Open the agent" @click="emit('open')">
            {{ sessionName(session) }}
          </button>
          <span v-if="session.taskId !== null" class="text-xs text-zinc-500" title="The backlog task it was started from">
            #{{ session.taskId }}
          </span>
          <span
            class="rounded bg-zinc-100 px-1.5 py-0.5 text-xs text-zinc-600 dark:bg-zinc-800 dark:text-zinc-300"
          >
            {{ session.status }}
          </span>
        </div>
        <div class="mt-0.5 text-xs text-zinc-500">
          <span v-if="repoName">{{ repoName }} · </span>
          <template v-if="session.kind === 'pm'">
            in the main checkout · {{ modeLabel(session.workingMode) }}
          </template>
          <template v-else>
            from {{ session.baseBranch }} · {{ modeLabel(session.workingMode) }} ·
            {{ session.copiedFiles.length }} file{{ session.copiedFiles.length === 1 ? "" : "s" }} copied
          </template>
        </div>
        <div class="mt-0.5 truncate font-mono text-xs text-zinc-500" :title="session.worktreePath">
          {{ session.worktreePath }}
        </div>
      </div>
      <div class="flex shrink-0 gap-2">
        <button
          class="inline-flex items-center gap-1 rounded px-2 py-1 text-xs hover:bg-zinc-100 dark:hover:bg-zinc-800"
          @click="emit('open')"
        >
          <Bot class="size-3.5" /> Agent
        </button>
        <button
          v-if="session.kind !== 'pm'"
          class="inline-flex items-center gap-1 rounded px-2 py-1 text-xs hover:bg-zinc-100 dark:hover:bg-zinc-800"
          @click="emit('review')"
        >
          <GitCompare class="size-3.5" /> Review
        </button>
        <button
          class="inline-flex items-center gap-1 rounded px-2 py-1 text-xs hover:bg-zinc-100 dark:hover:bg-zinc-800"
          @click="revealItemInDir(session.worktreePath)"
        >
          <FolderOpen class="size-3.5" /> Show folder
        </button>
        <button
          v-if="session.kind !== 'pm'"
          class="inline-flex items-center gap-1 rounded px-2 py-1 text-xs text-red-600 hover:bg-red-50 dark:text-red-400 dark:hover:bg-red-950"
          @click="emit('remove')"
        >
          <Trash2 class="size-3.5" /> Remove
        </button>
      </div>
    </div>
    <slot />
  </li>
</template>
