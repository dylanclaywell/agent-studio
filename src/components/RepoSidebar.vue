<script setup lang="ts">
import { Settings } from "@lucide/vue";
import type { Repository } from "../types";

defineProps<{ repos: Repository[]; selectedId: string | null; error: string | null }>();
const emit = defineEmits<{ select: [id: string | null]; add: []; collapse: []; settings: [] }>();

function itemClass(active: boolean) {
  return [
    "w-full truncate rounded px-2 py-1.5 text-left text-sm",
    active
      ? "bg-zinc-200 font-medium dark:bg-zinc-800"
      : "hover:bg-zinc-100 dark:hover:bg-zinc-900",
  ];
}
</script>

<template>
  <aside class="flex w-64 shrink-0 flex-col border-r border-zinc-200 dark:border-zinc-800">
    <div class="flex items-center pb-2 pl-4 pr-2 pt-3">
      <span class="flex-1 text-sm font-semibold tracking-wide">Agent Studio</span>
      <button
        class="rounded px-1.5 py-0.5 text-sm text-zinc-500 hover:bg-zinc-100 dark:hover:bg-zinc-800"
        title="Hide the sidebar"
        @click="emit('collapse')"
      >
        «
      </button>
    </div>
    <nav class="flex-1 space-y-0.5 overflow-y-auto px-2">
      <button :class="itemClass(selectedId === null)" @click="emit('select', null)">
        All repositories
      </button>
      <div class="px-2 pb-1 pt-3 text-xs uppercase tracking-wide text-zinc-500">Repositories</div>
      <button
        v-for="repo in repos"
        :key="repo.id"
        :class="itemClass(selectedId === repo.id)"
        :title="repo.path"
        @click="emit('select', repo.id)"
      >
        {{ repo.name }}
      </button>
      <p v-if="repos.length === 0" class="px-2 text-xs text-zinc-500">None yet.</p>
    </nav>
    <div class="border-t border-zinc-200 p-3 dark:border-zinc-800">
      <p v-if="error" class="mb-2 text-xs text-red-600 dark:text-red-400">{{ error }}</p>
      <div class="flex gap-2">
        <button
          class="flex-1 rounded border border-zinc-300 px-2 py-1.5 text-sm hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-900"
          @click="emit('add')"
        >
          Add repository…
        </button>
        <button
          class="rounded border border-zinc-300 px-2 text-zinc-500 hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-900"
          title="Settings"
          aria-label="Settings"
          @click="emit('settings')"
        >
          <Settings class="size-4" />
        </button>
      </div>
    </div>
  </aside>
</template>
