<script setup lang="ts">
import { ref } from "vue";
import { Settings, Trash2 } from "@lucide/vue";
import type { Repository } from "../types";
import type { WaitingKind } from "../dashboard";
import ContextMenu, { type MenuItem } from "./ContextMenu.vue";

/** Each kind's dot and tooltip, in the colours of the session cards' labels. */
const DOTS: Partial<Record<WaitingKind, { color: string; label: string }>> = {
  PERMISSION: { color: "bg-amber-400 dark:bg-amber-500", label: "Waiting on a permission" },
  QUESTION: { color: "bg-sky-400 dark:bg-sky-500", label: "Waiting on an answer" },
  REVIEW_READY: { color: "bg-emerald-500", label: "Changes ready to review" },
  STAGED: { color: "bg-violet-400 dark:bg-violet-500", label: "A staged session to review" },
};

const props = defineProps<{
  repos: Repository[];
  selectedId: string | null;
  /** Repositories with something waiting on the user, by the most urgent kind waiting. */
  waiting: Map<string, WaitingKind>;
  error: string | null;
}>();
const emit = defineEmits<{
  select: [id: string | null];
  add: [];
  newProject: [];
  collapse: [];
  settings: [];
  remove: [repo: Repository];
}>();

/** The open right-click menu: where, and for which repository. */
const menu = ref<{ x: number; y: number; items: MenuItem[] } | null>(null);

function openMenu(e: MouseEvent, repo: Repository) {
  menu.value = {
    x: e.clientX,
    y: e.clientY,
    items: [{ label: "Remove…", icon: Trash2, danger: true, run: () => emit("remove", repo) }],
  };
}

function dot(repoId: string) {
  const kind = props.waiting.get(repoId);
  return kind ? DOTS[kind] : undefined;
}

function itemClass(active: boolean) {
  return [
    "w-full truncate rounded px-2 py-1.5 text-left text-sm",
    active
      ? "bg-white font-medium shadow-[inset_2px_0_0_var(--color-accent)] dark:bg-ink-800"
      : "hover:bg-ink-200 dark:hover:bg-ink-800",
  ];
}
</script>

<template>
  <aside class="flex shrink-0 flex-col border-r border-ink-200 bg-ink-100 dark:border-ink-800 dark:bg-ink-900">
    <div class="flex items-center pb-2 pl-4 pr-2 pt-3">
      <span class="flex-1 text-sm font-semibold tracking-wide">Agent Studio</span>
      <button
        class="rounded px-1.5 py-0.5 text-sm text-ink-500 hover:bg-ink-200 dark:hover:bg-ink-800"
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
      <div class="px-2 pb-1 pt-3 text-xs uppercase tracking-wide text-ink-500">Repositories</div>
      <button
        v-for="repo in repos"
        :key="repo.id"
        :class="[itemClass(selectedId === repo.id), 'flex items-center gap-2']"
        :title="dot(repo.id) ? `${repo.path}\n${dot(repo.id)!.label}` : repo.path"
        @click="emit('select', repo.id)"
        @contextmenu.prevent="openMenu($event, repo)"
      >
        <span class="min-w-0 flex-1 truncate">{{ repo.name }}</span>
        <span
          v-if="dot(repo.id)"
          class="size-2 shrink-0 rounded-full"
          :class="dot(repo.id)!.color"
          :aria-label="dot(repo.id)!.label"
        ></span>
      </button>
      <p v-if="repos.length === 0" class="px-2 text-xs text-ink-500">None yet.</p>
    </nav>
    <div class="border-t border-ink-200 p-3 dark:border-ink-800">
      <p v-if="error" class="mb-2 text-xs text-red-600 dark:text-red-400">{{ error }}</p>
      <div class="flex gap-2">
        <button
          class="flex-1 rounded border border-ink-300 px-2 py-1.5 text-sm hover:bg-ink-200 dark:border-ink-700 dark:hover:bg-ink-800"
          @click="emit('add')"
        >
          Add repository…
        </button>
        <button
          class="rounded border border-ink-300 px-2 text-ink-500 hover:bg-ink-200 dark:border-ink-700 dark:hover:bg-ink-800"
          title="Settings"
          aria-label="Settings"
          @click="emit('settings')"
        >
          <Settings class="size-4" />
        </button>
      </div>
      <button
        class="mt-2 w-full rounded border border-ink-300 px-2 py-1.5 text-sm hover:bg-ink-200 dark:border-ink-700 dark:hover:bg-ink-800"
        @click="emit('newProject')"
      >
        New project…
      </button>
    </div>
    <ContextMenu v-if="menu" :key="`${menu.x},${menu.y}`" v-bind="menu" @close="menu = null" />
  </aside>
</template>
