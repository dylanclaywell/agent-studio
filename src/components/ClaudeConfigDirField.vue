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
      class="field min-w-0 flex-1 font-mono"
      aria-label="Claude config folder"
    />
    <button
      class="btn btn-sm btn-outline"
      @click="browse"
    >
      <FolderOpen class="size-3.5" /> Browse
    </button>
  </div>
</template>
