<script setup lang="ts">
// App-wide settings. For now: the installed version and checking for a newer one.
import { onMounted, ref } from "vue";
import { getVersion } from "@tauri-apps/api/app";
import { updater } from "../updater";
import ModalShell from "./ModalShell.vue";

const emit = defineEmits<{ close: [] }>();

const { state } = updater;
const version = ref<string | null>(null);

onMounted(async () => {
  version.value = await getVersion();
});
</script>

<template>
  <ModalShell title="Settings" @close="emit('close')">
    <section>
      <h3 class="text-sm font-medium">Updates</h3>
      <p class="mt-1 text-sm text-zinc-500">
        Agent Studio <span class="tabular-nums">{{ version ?? "…" }}</span>
      </p>
      <div class="mt-3 flex items-center gap-3">
        <button
          :disabled="state.status.kind === 'checking'"
          class="rounded border border-zinc-300 px-3 py-1.5 text-sm hover:bg-zinc-100 disabled:opacity-40 dark:border-zinc-700 dark:hover:bg-zinc-800"
          @click="updater.run()"
        >
          Check for updates
        </button>
        <p class="text-sm" role="status">
          <span v-if="state.status.kind === 'checking'" class="text-zinc-500">Checking…</span>
          <span v-else-if="state.status.kind === 'current'" class="text-zinc-500">You're up to date.</span>
          <span v-else-if="state.status.kind === 'available'">
            {{ state.status.version }} is available.
          </span>
          <span v-else-if="state.status.kind === 'failed'" class="text-red-600 dark:text-red-400">
            Couldn't check: {{ state.status.message }}
          </span>
        </p>
      </div>
    </section>

    <div class="mt-5 flex justify-end">
      <button
        class="rounded px-3 py-1.5 text-sm hover:bg-zinc-100 dark:hover:bg-zinc-800"
        @click="emit('close')"
      >
        Close
      </button>
    </div>
  </ModalShell>
</template>
