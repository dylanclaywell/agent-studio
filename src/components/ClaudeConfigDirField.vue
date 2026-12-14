<script setup lang="ts">
// A Claude config folder: typed, or picked with Browse.
import { open } from "@tauri-apps/plugin-dialog";
import { FolderOpen } from "@lucide/vue";

const model = defineModel<string>({ required: true });
defineProps<{ placeholder: string }>();

async function browse() {
  const picked = await open({
    directory: true,
    defaultPath: model.value.trim() || undefined,
    title: "Choose the Claude config folder",
  });
  if (typeof picked === "string") model.value = picked;
}
</script>

<template>
  <div class="mt-2 flex gap-2">
    <input
      v-model="model"
      :placeholder="placeholder"
      spellcheck="false"
      class="min-w-0 flex-1 rounded border border-ink-300 bg-white px-2 py-1 font-mono text-sm text-ink-900 dark:border-ink-700 dark:bg-ink-950 dark:text-ink-100"
      aria-label="Claude config folder"
    />
    <button
      class="inline-flex items-center gap-1 rounded border border-ink-300 px-2 py-1 text-xs hover:bg-ink-100 dark:border-ink-700 dark:hover:bg-ink-800"
      @click="browse"
    >
      <FolderOpen class="size-3.5" /> Browse
    </button>
  </div>
</template>
