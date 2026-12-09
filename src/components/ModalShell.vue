<script setup lang="ts">
import { backdropDismiss } from "../backdropDismiss";

// `holdsWork`: the dialog holds something a stray backdrop click would lose, so only Esc
// and the dialog's own Cancel or Close button close it.
const props = defineProps<{ title: string; wide?: boolean; holdsWork?: boolean }>();
const emit = defineEmits<{ close: [] }>();

const backdrop = backdropDismiss(() => {
  if (!props.holdsWork) emit("close");
});
</script>

<template>
  <div
    class="fixed inset-0 z-10 flex items-center justify-center bg-black/40 p-4"
    @mousedown="backdrop.mousedown"
    @click="backdrop.click"
    @keydown.esc="emit('close')"
  >
    <div
      :class="wide ? 'max-w-2xl' : 'max-w-lg'"
      class="max-h-full w-full overflow-y-auto rounded-lg border border-ink-200 bg-white p-5 shadow-xl dark:border-ink-700 dark:bg-ink-900"
      role="dialog"
      aria-modal="true"
    >
      <h2 class="mb-4 text-base font-semibold">{{ title }}</h2>
      <slot />
    </div>
  </div>
</template>
