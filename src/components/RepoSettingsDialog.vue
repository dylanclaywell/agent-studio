<script setup lang="ts">
// A repository's own settings: for now, the Claude config folder its agents run with,
// over the app-wide one in Settings.
import { computed, onMounted, ref } from "vue";
import { api, errorMessage } from "../api";
import type { Repository } from "../types";
import { dirChanged, inheritedDir } from "../claudeConfig";
import ModalShell from "./ModalShell.vue";
import ClaudeConfigDirField from "./ClaudeConfigDirField.vue";

const props = defineProps<{ repo: Repository }>();
const emit = defineEmits<{ close: []; saved: [repo: Repository] }>();

const configDir = ref(props.repo.claudeConfigDir ?? "");
const appWide = ref<string | null>(null);
const error = ref<string | null>(null);
const busy = ref(false);
const dirty = computed(() => dirChanged(configDir.value, props.repo.claudeConfigDir));

onMounted(() => {
  api.claudeConfigDir().then(
    (dir) => (appWide.value = dir),
    (e) => (error.value = errorMessage(e)),
  );
});

async function save() {
  busy.value = true;
  error.value = null;
  try {
    emit("saved", await api.setRepositoryClaudeConfigDir(props.repo.id, configDir.value));
  } catch (e) {
    error.value = errorMessage(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <ModalShell :title="`${repo.name} settings`" :holds-work="dirty" @close="emit('close')">
    <section>
      <h3 class="text-sm font-medium">Claude config folder</h3>
      <p class="mt-0.5 text-xs text-ink-500">
        The folder this repository's agents run with (CLAUDE_CONFIG_DIR), for keeping it on
        another Claude account. Blank uses {{ inheritedDir(appWide) }}.
      </p>
      <ClaudeConfigDirField v-model="configDir" :placeholder="appWide ?? `Claude Code's default`" />
      <p class="mt-2 text-xs text-ink-500">
        Agents started after saving use it. A session started under the old folder can't
        resume its conversation from the new one.
      </p>
    </section>
    <p v-if="error" class="mt-3 text-xs text-red-600 dark:text-red-400">{{ error }}</p>
    <div class="mt-5 flex justify-end gap-2">
      <button class="rounded px-3 py-1.5 text-sm hover:bg-ink-100 dark:hover:bg-ink-800" @click="emit('close')">
        Cancel
      </button>
      <button
        :disabled="!dirty || busy"
        class="rounded bg-accent px-3 py-1.5 text-sm font-medium text-accent-ink hover:bg-accent-strong disabled:opacity-40"
        @click="save"
      >
        Save
      </button>
    </div>
  </ModalShell>
</template>
