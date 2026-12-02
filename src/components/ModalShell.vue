<script setup lang="ts">
defineProps<{ title: string }>();
const emit = defineEmits<{ close: [] }>();
</script>

<template>
  <div
    class="fixed inset-0 z-10 flex items-center justify-center bg-black/40 p-4"
    @click.self="emit('close')"
    @keydown.esc="emit('close')"
  >
    <div
      class="w-full max-w-lg rounded-lg border border-zinc-200 bg-white p-5 shadow-xl dark:border-zinc-700 dark:bg-zinc-900"
      role="dialog"
      aria-modal="true"
    >
      <h2 class="mb-4 text-base font-semibold">{{ title }}</h2>
      <slot />
    </div>
  </div>
</template>
