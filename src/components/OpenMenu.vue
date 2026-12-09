<script setup lang="ts">
// The terminal view's "Open" menu: things outside the app that belong to the session
// (a shell, its folder). Closes on choosing, Esc or a click anywhere else.
import { onUnmounted, ref, watch, type Component } from "vue";
import { ChevronDown, ExternalLink } from "@lucide/vue";

export interface OpenItem {
  label: string;
  title: string;
  icon: Component;
  run: () => void;
}

defineProps<{ items: OpenItem[] }>();

const open = ref(false);
const root = ref<HTMLElement | null>(null);

function onPointerDown(e: PointerEvent) {
  if (!root.value?.contains(e.target as Node)) open.value = false;
}
function onKeyDown(e: KeyboardEvent) {
  if (e.key === "Escape") open.value = false;
}
function listen(on: boolean) {
  if (on) {
    document.addEventListener("pointerdown", onPointerDown, true);
    document.addEventListener("keydown", onKeyDown, true);
  } else {
    document.removeEventListener("pointerdown", onPointerDown, true);
    document.removeEventListener("keydown", onKeyDown, true);
  }
}
watch(open, listen);
// The watcher is already stopped by the time this runs.
onUnmounted(() => listen(false));

function choose(item: OpenItem) {
  open.value = false;
  item.run();
}
</script>

<template>
  <div ref="root" class="relative shrink-0">
    <button
      class="inline-flex items-center gap-1 rounded border px-2 py-1 text-xs"
      :class="
        open
          ? 'border-ink-400 bg-ink-100 dark:border-ink-600 dark:bg-ink-800'
          : 'border-ink-300 hover:bg-ink-100 dark:border-ink-700 dark:hover:bg-ink-800'
      "
      aria-haspopup="menu"
      :aria-expanded="open"
      @click="open = !open"
    >
      <ExternalLink class="size-3.5" /> Open <ChevronDown class="size-3" />
    </button>
    <div
      v-if="open"
      role="menu"
      class="absolute right-0 z-20 mt-1 min-w-44 rounded border border-ink-200 bg-white py-1 shadow-md dark:border-ink-700 dark:bg-ink-900"
    >
      <button
        v-for="item in items"
        :key="item.label"
        role="menuitem"
        class="flex w-full items-center gap-2 px-3 py-1.5 text-left text-xs hover:bg-ink-100 dark:hover:bg-ink-800"
        :title="item.title"
        @click="choose(item)"
      >
        <component :is="item.icon" class="size-3.5" /> {{ item.label }}
      </button>
    </div>
  </div>
</template>
