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
const field = "field mt-1";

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
            class="min-w-0 flex-1 truncate rounded-control border border-line-strong bg-raised px-2.5 py-1.5 font-mono text-xs leading-5"
            :class="{ 'text-fg-3': !parent }"
            :title="parent"
          >
            {{ parent || "None chosen" }}
          </span>
          <button
            type="button"
            class="btn btn-outline"
            @click="browse"
          >
            Browse…
          </button>
        </div>
      </div>
      <p v-if="parent && name.trim()" class="break-all text-xs text-fg-3">
        Creates <span class="font-mono">{{ projectPath(parent, name) }}</span>, runs
        <span class="font-mono">git init</span> (on <span class="font-mono">main</span>) and makes
        an empty first commit with your git identity.
      </p>

      <p v-if="error" class="break-words text-sm text-danger">{{ error }}</p>

      <div class="flex justify-end gap-2 pt-2">
        <button
          type="button"
          class="btn btn-outline"
          @click="emit('close')"
        >
          Cancel
        </button>
        <button
          type="submit"
          :disabled="!ready"
          class="btn btn-primary"
        >
          {{ busy ? "Creating…" : "Create" }}
        </button>
      </div>
    </form>
  </ModalShell>
</template>
