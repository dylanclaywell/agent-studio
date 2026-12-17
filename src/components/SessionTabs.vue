<script setup lang="ts">
// Switches between a session's two views, in the same place in both headers. Shows only
// its icons once the header ("header" container) it is in is narrow.
import { Bot, GitCompare } from "@lucide/vue";

defineProps<{ current: "agent" | "review" }>();
const emit = defineEmits<{ agent: []; review: [] }>();

const TABS = [
  { id: "agent", label: "Agent", icon: Bot, title: "The agent, in Claude Code's own interface" },
  { id: "review", label: "Review", icon: GitCompare, title: "Review the session's changes" },
] as const;
</script>

<template>
  <div class="flex shrink-0 overflow-hidden rounded border border-ink-300 text-xs dark:border-ink-700">
    <button
      v-for="t in TABS"
      :key="t.id"
      class="inline-flex min-h-6 items-center gap-1 px-2.5 py-1"
      :class="
        current === t.id
          ? 'bg-ink-200 font-medium dark:bg-ink-700'
          : 'hover:bg-ink-100 dark:hover:bg-ink-800'
      "
      :title="t.title"
      :aria-pressed="current === t.id"
      @click="current === t.id || (t.id === 'agent' ? emit('agent') : emit('review'))"
    >
      <component :is="t.icon" class="size-3.5" />
      <span class="@max-[740px]/header:sr-only">{{ t.label }}</span>
    </button>
  </div>
</template>
