<script setup lang="ts">
// The sidebar's search: type to list matching sessions from every repository, then pick one
// with the arrow keys and Enter, or a click, to open it. Esc clears it. Ctrl+Shift+K focuses
// it from anywhere (App.vue).
import { computed, ref, watch } from "vue";
import { Search } from "@lucide/vue";
import type { Repository, Session } from "../types";
import { searchSessions, type SessionMatch } from "../sessionSearch";

const props = defineProps<{ sessions: Session[]; repos: Repository[] }>();
const emit = defineEmits<{ open: [session: Session] }>();

const input = ref<HTMLInputElement | null>(null);
const query = ref("");
const focused = ref(false);
const active = ref(0);

const matches = computed(() => searchSessions(query.value, props.sessions, props.repos));
const showList = computed(() => focused.value && query.value.trim() !== "");
watch(query, () => (active.value = 0));

function choose(m: SessionMatch | undefined) {
  if (!m) return;
  query.value = "";
  input.value?.blur();
  emit("open", m.session);
}

function onKey(e: KeyboardEvent) {
  const n = matches.value.length;
  if (e.key === "ArrowDown" && n) {
    e.preventDefault();
    active.value = (active.value + 1) % n;
  } else if (e.key === "ArrowUp" && n) {
    e.preventDefault();
    active.value = (active.value - 1 + n) % n;
  } else if (e.key === "Enter") {
    e.preventDefault();
    choose(matches.value[active.value]);
  } else if (e.key === "Escape") {
    query.value = "";
    input.value?.blur();
  }
}

defineExpose({ focus: () => input.value?.focus() });
</script>

<template>
  <div class="relative">
    <label
      class="flex h-[30px] items-center gap-2 rounded-control bg-hover px-2.5 text-[12.5px] text-fg-3 focus-within:bg-panel focus-within:text-fg focus-within:ring-2 focus-within:ring-accent"
    >
      <Search class="size-3.5 shrink-0" />
      <input
        ref="input"
        v-model="query"
        class="min-w-0 flex-1 bg-transparent text-fg outline-none placeholder:text-fg-3"
        placeholder="Search sessions"
        spellcheck="false"
        role="combobox"
        aria-label="Search sessions"
        aria-controls="session-search-results"
        :aria-expanded="showList"
        :aria-activedescendant="showList && matches.length ? `session-search-${active}` : undefined"
        @focus="focused = true"
        @blur="focused = false"
        @keydown="onKey"
      />
      <kbd
        v-if="!focused && !query"
        class="shrink-0 rounded-chip border border-line bg-raised px-1 font-mono text-[10.5px] text-fg-3"
        title="Ctrl+Shift+K searches from anywhere"
      >Ctrl ⇧ K</kbd>
    </label>
    <div
      v-if="showList"
      id="session-search-results"
      role="listbox"
      aria-label="Matching sessions"
      class="absolute inset-x-0 top-full z-30 mt-1 rounded-card border border-line-strong bg-overlay p-1 shadow-pop"
    >
      <button
        v-for="(m, i) in matches"
        :id="`session-search-${i}`"
        :key="m.session.id"
        role="option"
        :aria-selected="i === active"
        class="flex w-full flex-col items-start rounded-chip px-2.5 py-1.5 text-left"
        :class="i === active ? 'bg-selected' : 'hover:bg-hover'"
        tabindex="-1"
        @mousedown.prevent
        @mouseenter="active = i"
        @click="choose(m)"
      >
        <span class="w-full truncate text-[12.5px] text-fg">{{ m.name }}</span>
        <span class="w-full truncate text-[11px] text-fg-3">
          {{ m.repo ?? "Unknown repository" }}<template v-if="m.session.taskId !== null"> · #{{ m.session.taskId }}</template><template v-if="m.session.title && m.session.title !== m.name"> · {{ m.session.title }}</template>
        </span>
      </button>
      <p v-if="matches.length === 0" class="px-2.5 py-1.5 text-[12.5px] text-fg-3">No sessions match.</p>
    </div>
  </div>
</template>
