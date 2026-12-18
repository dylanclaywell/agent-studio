<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { openUrl } from "@tauri-apps/plugin-opener";
import { FileText, Maximize2, Minimize2, RefreshCw, X } from "@lucide/vue";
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
// Full size takes focus, so keys don't reach the terminal underneath; Esc there is handled
// by the pane around this (TerminalView).
watch(
  () => props.full,
  async (full) => {
    if (!full) return;
    await nextTick();
    root.value?.focus();
  },
);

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
    class="flex min-h-0 flex-col outline-none"
  >
    <div class="flex items-center gap-1.5 px-3.5 pt-3 pb-2">
      <FileText class="size-4 shrink-0 text-fg-2" />
      <span class="font-display text-[13px] font-semibold">Plan</span>
      <select
        v-if="specs.length > 1"
        :value="selected ?? undefined"
        class="ml-1 min-w-0 flex-1 truncate rounded-chip border border-line-strong bg-raised px-1.5 py-0.5 text-xs text-fg"
        @change="emit('select', ($event.target as HTMLSelectElement).value)"
      >
        <option v-for="s in specs" :key="s.name" :value="s.name">{{ s.name }}</option>
      </select>
      <span v-else-if="selected" class="ml-1 min-w-0 flex-1 truncate text-xs text-fg-3">{{ selected }}</span>
      <span v-else class="flex-1" />
      <button class="btn btn-sm btn-icon" title="Reload the spec" aria-label="Reload the spec" @click="emit('refresh')">
        <RefreshCw class="size-3.5" />
      </button>
      <button
        class="btn btn-sm btn-icon"
        :title="full ? 'Back beside the terminal (Esc)' : 'Full size, over the terminal'"
        @click="emit('toggleFull')"
      >
        <Minimize2 v-if="full" class="size-3.5" />
        <Maximize2 v-else class="size-3.5" />
      </button>
      <button class="btn btn-sm btn-icon" title="Hide the plan" aria-label="Hide the plan" @click="emit('close')">
        <X class="size-3.5" />
      </button>
    </div>

    <div class="min-h-0 flex-1 overflow-y-auto px-3.5 pt-1 pb-4">
      <p v-if="error" class="text-sm text-danger">{{ error }}</p>
      <p v-else-if="specs.length === 0" class="text-sm text-fg-3">
        No spec yet. A planning skill that writes to <code>.claude/specs/</code> in the worktree shows up
        here.
      </p>
      <template v-else>
        <p v-if="specs.find((s) => s.name === selected)" class="mb-2 text-[11.5px] text-fg-3">
          Updated {{ modified(specs.find((s) => s.name === selected)!.modifiedMs) }}
        </p>
        <!-- eslint-disable-next-line vue/no-v-html -->
        <article class="spec-body text-sm" @click="onClick" v-html="html" />
      </template>
    </div>
  </aside>
</template>
