<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Maximize2, Minimize2 } from "@lucide/vue";
import { externalLink, renderMarkdown } from "../plan";
import type { SpecFile } from "../types";

const props = defineProps<{
  specs: SpecFile[];
  selected: string | null;
  text: string | null;
  error: string | null;
  /** Shown over the terminal's area instead of beside it. */
  full: boolean;
}>();
const emit = defineEmits<{ select: [name: string]; refresh: []; close: []; toggleFull: [] }>();

const root = ref<HTMLElement | null>(null);
// Full size takes focus, so keys (Esc above all) don't reach the terminal underneath.
watch(
  () => props.full,
  async (full) => {
    if (!full) return;
    await nextTick();
    root.value?.focus();
  },
);
function onKey(e: KeyboardEvent) {
  if (props.full && e.key === "Escape") {
    e.preventDefault();
    emit("toggleFull");
  }
}

// Safe to insert: renderMarkdown shows raw HTML as text (see plan.ts).
const html = computed(() => (props.text === null ? "" : renderMarkdown(props.text)));

/** Links must not navigate the app's own window; web links open in the browser. */
function onClick(e: MouseEvent) {
  const a = (e.target as HTMLElement).closest("a");
  if (!a) return;
  e.preventDefault();
  const href = externalLink(a.getAttribute("href"));
  if (href) openUrl(href);
}

function modified(ms: number) {
  return new Date(ms).toLocaleString();
}
</script>

<template>
  <aside
    ref="root"
    tabindex="-1"
    class="flex min-h-0 flex-col border-ink-200 outline-none dark:border-ink-800"
    :class="full ? 'bg-ink-50 dark:bg-ink-950' : 'border-l'"
    @keydown="onKey"
  >
    <div class="flex items-center gap-2 border-b border-ink-200 px-4 py-2 dark:border-ink-800">
      <span class="text-sm font-semibold">Plan</span>
      <select
        v-if="specs.length > 1"
        :value="selected ?? undefined"
        class="min-w-0 flex-1 truncate rounded border border-ink-300 bg-white px-1.5 py-0.5 text-xs dark:border-ink-700 dark:bg-ink-900"
        @change="emit('select', ($event.target as HTMLSelectElement).value)"
      >
        <option v-for="s in specs" :key="s.name" :value="s.name">{{ s.name }}</option>
      </select>
      <span v-else-if="selected" class="min-w-0 flex-1 truncate text-xs text-ink-500">{{ selected }}</span>
      <span v-else class="flex-1" />
      <button
        class="rounded px-1.5 py-0.5 text-xs hover:bg-ink-100 dark:hover:bg-ink-800"
        title="Reload the spec"
        @click="emit('refresh')"
      >
        ↻
      </button>
      <button
        class="rounded px-1.5 py-0.5 text-xs hover:bg-ink-100 dark:hover:bg-ink-800"
        :title="full ? 'Back beside the terminal (Esc)' : 'Full size, over the terminal'"
        @click="emit('toggleFull')"
      >
        <Minimize2 v-if="full" class="size-3.5" />
        <Maximize2 v-else class="size-3.5" />
      </button>
      <button
        class="rounded px-1.5 py-0.5 text-xs hover:bg-ink-100 dark:hover:bg-ink-800"
        title="Hide the plan"
        @click="emit('close')"
      >
        ✕
      </button>
    </div>

    <div class="min-h-0 flex-1 overflow-y-auto px-4 py-3">
      <p v-if="error" class="text-sm text-red-600 dark:text-red-400">{{ error }}</p>
      <p v-else-if="specs.length === 0" class="text-sm text-ink-500">
        No spec yet. A planning skill that writes to <code>.claude/specs/</code> in the worktree shows up
        here.
      </p>
      <template v-else>
        <p v-if="specs.find((s) => s.name === selected)" class="mb-2 text-xs text-ink-500">
          Updated {{ modified(specs.find((s) => s.name === selected)!.modifiedMs) }}
        </p>
        <!-- eslint-disable-next-line vue/no-v-html -->
        <article class="spec-body text-sm" @click="onClick" v-html="html" />
      </template>
    </div>
  </aside>
</template>
