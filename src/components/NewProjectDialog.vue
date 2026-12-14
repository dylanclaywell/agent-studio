<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { open } from "@tauri-apps/plugin-dialog";
import { api, errorMessage } from "../api";
import type { Repository } from "../types";
import { defaultParent, projectPath } from "../newProject";
import ModalShell from "./ModalShell.vue";

const props = defineProps<{ repos: Repository[] }>();
const emit = defineEmits<{ close: []; added: [repo: Repository] }>();

const name = ref("");
const parent = ref(defaultParent(props.repos));
const error = ref<string | null>(null);
const busy = ref(false);
const nameInput = ref<HTMLInputElement | null>(null);
onMounted(() => nameInput.value?.focus());

const ready = computed(() => name.value.trim() !== "" && parent.value !== "" && !busy.value);
const field = "mt-1 w-full rounded border border-ink-300 bg-transparent px-2 py-1.5 text-sm dark:border-ink-700";

async function browse() {
  const picked = await open({
    directory: true,
    title: "Choose where the project goes",
    defaultPath: parent.value || undefined,
  });
  if (typeof picked === "string") parent.value = picked;
}

async function create() {
  if (!ready.value) return;
  busy.value = true;
  error.value = null;
  try {
    emit("added", await api.createProject(parent.value, name.value));
  } catch (e) {
    error.value = errorMessage(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <ModalShell title="New project" :holds-work="name !== ''" @close="emit('close')">
    <form class="space-y-3" @submit.prevent="create">
      <label class="block text-sm">
        Name
        <input ref="nameInput" v-model="name" :class="field" spellcheck="false" />
      </label>
      <div class="text-sm">
        Location
        <div class="mt-1 flex gap-2">
          <span
            class="min-w-0 flex-1 truncate rounded border border-ink-300 px-2 py-1.5 font-mono text-xs leading-5 dark:border-ink-700"
            :class="{ 'text-ink-500': !parent }"
            :title="parent"
          >
            {{ parent || "None chosen" }}
          </span>
          <button
            type="button"
            class="rounded border border-ink-300 px-3 py-1.5 text-sm hover:bg-ink-100 dark:border-ink-700 dark:hover:bg-ink-800"
            @click="browse"
          >
            Browse…
          </button>
        </div>
      </div>
      <p v-if="parent && name.trim()" class="break-all text-xs text-ink-500">
        Creates <span class="font-mono">{{ projectPath(parent, name) }}</span>, runs
        <span class="font-mono">git init</span> (on <span class="font-mono">main</span>) and makes
        an empty first commit with your git identity.
      </p>

      <p v-if="error" class="break-words text-sm text-red-600 dark:text-red-400">{{ error }}</p>

      <div class="flex justify-end gap-2 pt-2">
        <button
          type="button"
          class="rounded px-3 py-1.5 text-sm hover:bg-ink-100 dark:hover:bg-ink-800"
          @click="emit('close')"
        >
          Cancel
        </button>
        <button
          type="submit"
          :disabled="!ready"
          class="rounded bg-accent px-3 py-1.5 text-sm font-medium text-accent-ink hover:bg-accent-strong disabled:opacity-40"
        >
          {{ busy ? "Creating…" : "Create" }}
        </button>
      </div>
    </form>
  </ModalShell>
</template>
