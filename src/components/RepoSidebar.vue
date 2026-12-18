<script setup lang="ts">
import { ref } from "vue";
import { FolderPlus, Layers, PanelLeftClose, Plus, Settings, Trash2 } from "@lucide/vue";
import type { Repository, Session } from "../types";
import type { WaitingKind } from "../dashboard";
import ContextMenu, { type MenuItem } from "./ContextMenu.vue";
import SessionSearch from "./SessionSearch.vue";

/** Each kind's dot and tooltip, in the status colours of the session cards. */
const DOTS: Partial<Record<WaitingKind, { color: string; label: string }>> = {
  PERMISSION: { color: "bg-warn", label: "Waiting on a permission" },
  QUESTION: { color: "bg-info", label: "Waiting on an answer" },
  REVIEW_READY: { color: "bg-ok", label: "Changes ready to review" },
  STAGED: { color: "bg-blocked", label: "A staged session to review" },
};

const props = defineProps<{
  repos: Repository[];
  /** Every repository's sessions, for the search. */
  sessions: Session[];
  selectedId: string | null;
  /** Repositories with something waiting on the user, by the most urgent kind waiting. */
  waiting: Map<string, WaitingKind>;
  error: string | null;
}>();
const emit = defineEmits<{
  select: [id: string | null];
  open: [session: Session];
  add: [];
  newProject: [];
  collapse: [];
  settings: [];
  remove: [repo: Repository];
}>();

const search = ref<InstanceType<typeof SessionSearch> | null>(null);
defineExpose({ focusSearch: () => search.value?.focus() });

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

/** Two letters for the repository's tile: the first of its first two words, or its first two. */
function initials(name: string): string {
  const words = name.split(/[-_.\s]+/).filter(Boolean);
  const letters = words.length > 1 ? words[0][0] + words[1][0] : name.slice(0, 2);
  return letters.toUpperCase();
}

function itemClass(active: boolean) {
  return [
    "flex h-[30px] w-full items-center gap-2 rounded-control px-2 text-left text-[12.5px]",
    active
      ? "bg-panel font-medium text-fg shadow-[0_0_0_1px_var(--color-line),0_1px_2px_rgb(0_0_0/0.08)]"
      : "text-fg-2 hover:bg-hover hover:text-fg",
  ];
}
</script>

<template>
  <aside class="flex shrink-0 flex-col pt-0.5">
    <div class="flex items-center gap-2 pt-2 pr-1 pb-3 pl-2">
      <span
        class="grid size-[22px] shrink-0 place-items-center rounded-[7px] bg-linear-135 from-accent to-accent-strong font-display text-xs font-bold text-accent-ink"
        aria-hidden="true"
      >A</span>
      <span class="flex-1 font-display text-[13.5px] font-semibold">Agent Studio</span>
      <button class="btn btn-icon" title="Hide the sidebar" aria-label="Hide the sidebar" @click="emit('collapse')">
        <PanelLeftClose class="size-4" />
      </button>
    </div>
    <SessionSearch ref="search" class="mb-2" :sessions="sessions" :repos="repos" @open="emit('open', $event)" />
    <nav class="flex-1 space-y-0.5 overflow-y-auto">
      <button :class="itemClass(selectedId === null)" @click="emit('select', null)">
        <Layers class="size-4 shrink-0" /> All repositories
      </button>
      <div class="px-2 pt-3.5 pb-1.5 text-[11.5px] font-semibold text-fg-3">Repositories</div>
      <button
        v-for="repo in repos"
        :key="repo.id"
        :class="itemClass(selectedId === repo.id)"
        :title="dot(repo.id) ? `${repo.path}\n${dot(repo.id)!.label}` : repo.path"
        @click="emit('select', repo.id)"
        @contextmenu.prevent="openMenu($event, repo)"
      >
        <!-- The letters come from CSS, so the button's text stays the repository's name. -->
        <span
          class="grid size-[18px] shrink-0 place-items-center rounded-[5px] border border-line bg-raised font-display text-[9.5px] font-semibold text-fg before:content-[attr(data-initials)]"
          :data-initials="initials(repo.name)"
          aria-hidden="true"
        ></span>
        <span class="min-w-0 flex-1 truncate">{{ repo.name }}</span>
        <span
          v-if="dot(repo.id)"
          class="size-[7px] shrink-0 rounded-full"
          :class="dot(repo.id)!.color"
          :aria-label="dot(repo.id)!.label"
        ></span>
      </button>
      <p v-if="repos.length === 0" class="px-2 text-xs text-fg-3">None yet.</p>
    </nav>
    <div class="pt-2.5 pb-1">
      <p v-if="error" class="mb-2 px-1 text-xs text-danger">{{ error }}</p>
      <div class="flex gap-1.5">
        <button class="btn btn-outline flex-1" @click="emit('add')">
          <Plus class="size-3.5" /> Add repository…
        </button>
        <button class="btn btn-outline btn-icon" title="Settings" aria-label="Settings" @click="emit('settings')">
          <Settings class="size-4" />
        </button>
      </div>
      <button class="btn btn-outline mt-1.5 [--btn-w:100%]" @click="emit('newProject')">
        <FolderPlus class="size-3.5" /> New project…
      </button>
    </div>
    <ContextMenu v-if="menu" :key="`${menu.x},${menu.y}`" v-bind="menu" @close="menu = null" />
  </aside>
</template>
