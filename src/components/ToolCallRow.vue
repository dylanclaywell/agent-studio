<script setup lang="ts">
import { computed, ref } from "vue";
import { toolSummary } from "../chat/chat";

const props = defineProps<{
  name: string;
  input: unknown;
  partialInput: string;
  state: "running" | "done" | "error";
  result: unknown;
}>();

const open = ref(false);
const summary = computed(() => toolSummary(props.name, props.input));

function pretty(value: unknown): string {
  if (typeof value === "string") return value;
  if (Array.isArray(value)) {
    // Tool results are often a list of content blocks; show their text.
    const texts = value.map((b) =>
      b && typeof b === "object" && "text" in b ? String((b as { text: unknown }).text) : JSON.stringify(b, null, 2),
    );
    return texts.join("\n");
  }
  return JSON.stringify(value, null, 2);
}
</script>

<template>
  <div class="rounded border border-zinc-200 text-sm dark:border-zinc-800">
    <button
      class="flex w-full items-center gap-2 px-3 py-1.5 text-left hover:bg-zinc-50 dark:hover:bg-zinc-900"
      :aria-expanded="open"
      @click="open = !open"
    >
      <span
        class="h-2 w-2 shrink-0 rounded-full"
        :class="{
          'animate-pulse bg-amber-500': state === 'running',
          'bg-emerald-500': state === 'done',
          'bg-red-500': state === 'error',
        }"
        :title="state"
      />
      <span class="shrink-0 font-medium">{{ name }}</span>
      <span class="min-w-0 truncate font-mono text-xs text-zinc-500">{{ summary }}</span>
      <span class="ml-auto shrink-0 text-xs text-zinc-400">{{ open ? "Hide" : "Details" }}</span>
    </button>
    <div v-if="open" class="space-y-2 border-t border-zinc-200 px-3 py-2 dark:border-zinc-800">
      <div>
        <div class="mb-1 text-xs font-medium text-zinc-500">Input</div>
        <pre class="max-h-64 overflow-auto rounded bg-zinc-50 p-2 font-mono text-xs whitespace-pre-wrap dark:bg-zinc-900">{{ input === null ? partialInput : pretty(input) }}</pre>
      </div>
      <div v-if="result !== null">
        <div class="mb-1 text-xs font-medium" :class="state === 'error' ? 'text-red-600 dark:text-red-400' : 'text-zinc-500'">
          {{ state === "error" ? "Error" : "Result" }}
        </div>
        <pre class="max-h-64 overflow-auto rounded bg-zinc-50 p-2 font-mono text-xs whitespace-pre-wrap dark:bg-zinc-900">{{ pretty(result) }}</pre>
      </div>
    </div>
  </div>
</template>
