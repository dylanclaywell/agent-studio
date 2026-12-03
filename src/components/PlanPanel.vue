<script setup lang="ts">
import { computed } from "vue";
import { openUrl } from "@tauri-apps/plugin-opener";
import { externalLink, renderMarkdown } from "../plan";
import type { SpecFile } from "../types";

const props = defineProps<{
  specs: SpecFile[];
  selected: string | null;
  text: string | null;
  error: string | null;
}>();
const emit = defineEmits<{ select: [name: string]; refresh: []; close: [] }>();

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
  <aside class="flex min-h-0 flex-col border-l border-zinc-200 dark:border-zinc-800">
    <div class="flex items-center gap-2 border-b border-zinc-200 px-4 py-2 dark:border-zinc-800">
      <span class="text-sm font-semibold">Plan</span>
      <select
        v-if="specs.length > 1"
        :value="selected ?? undefined"
        class="min-w-0 flex-1 truncate rounded border border-zinc-300 bg-white px-1.5 py-0.5 text-xs dark:border-zinc-700 dark:bg-zinc-900"
        @change="emit('select', ($event.target as HTMLSelectElement).value)"
      >
        <option v-for="s in specs" :key="s.name" :value="s.name">{{ s.name }}</option>
      </select>
      <span v-else-if="selected" class="min-w-0 flex-1 truncate text-xs text-zinc-500">{{ selected }}</span>
      <span v-else class="flex-1" />
      <button
        class="rounded px-1.5 py-0.5 text-xs hover:bg-zinc-100 dark:hover:bg-zinc-800"
        title="Reload the spec"
        @click="emit('refresh')"
      >
        ↻
      </button>
      <button
        class="rounded px-1.5 py-0.5 text-xs hover:bg-zinc-100 dark:hover:bg-zinc-800"
        title="Hide the plan"
        @click="emit('close')"
      >
        ✕
      </button>
    </div>

    <div class="min-h-0 flex-1 overflow-y-auto px-4 py-3">
      <p v-if="error" class="text-sm text-red-600 dark:text-red-400">{{ error }}</p>
      <p v-else-if="specs.length === 0" class="text-sm text-zinc-500">
        No spec yet. A planning skill that writes to <code>.claude/specs/</code> in the worktree shows up
        here.
      </p>
      <template v-else>
        <p v-if="specs.find((s) => s.name === selected)" class="mb-2 text-xs text-zinc-500">
          Updated {{ modified(specs.find((s) => s.name === selected)!.modifiedMs) }}
        </p>
        <!-- eslint-disable-next-line vue/no-v-html -->
        <article class="spec-body text-sm" @click="onClick" v-html="html" />
      </template>
    </div>
  </aside>
</template>

<style>
/* Rendered markdown. Plain styles, colors from the surrounding text. */
.spec-body > * + * {
  margin-top: 0.6em;
}
.spec-body h1 {
  font-size: 1.3em;
  font-weight: 600;
}
.spec-body h2 {
  font-size: 1.15em;
  font-weight: 600;
  margin-top: 1.2em;
}
.spec-body h3,
.spec-body h4 {
  font-weight: 600;
  margin-top: 1em;
}
.spec-body ul {
  list-style: disc;
  padding-left: 1.4em;
}
.spec-body ol {
  list-style: decimal;
  padding-left: 1.4em;
}
.spec-body li + li {
  margin-top: 0.2em;
}
.spec-body code {
  font-family: ui-monospace, monospace;
  font-size: 0.9em;
  background: rgb(127 127 127 / 0.15);
  border-radius: 3px;
  padding: 0 0.25em;
}
.spec-body pre {
  background: rgb(127 127 127 / 0.12);
  border-radius: 4px;
  padding: 0.6em 0.8em;
  overflow-x: auto;
}
.spec-body pre code {
  background: none;
  padding: 0;
}
.spec-body blockquote {
  border-left: 3px solid rgb(127 127 127 / 0.4);
  padding-left: 0.8em;
  opacity: 0.85;
}
.spec-body a {
  text-decoration: underline;
}
.spec-body table {
  border-collapse: collapse;
}
.spec-body th,
.spec-body td {
  border: 1px solid rgb(127 127 127 / 0.3);
  padding: 0.2em 0.5em;
}
.spec-body hr {
  border-color: rgb(127 127 127 / 0.3);
}
</style>
