<script setup lang="ts">
// App-wide settings: appearance, the installed version and checking for a newer one.
import { onMounted, ref } from "vue";
import { getVersion } from "@tauri-apps/api/app";
import { Monitor, Moon, Sun } from "@lucide/vue";
import { ACCENTS, settings, type Accent, type ThemeMode } from "../settings";
import { updater } from "../updater";
import ModalShell from "./ModalShell.vue";

const emit = defineEmits<{ close: [] }>();

const modes: { value: ThemeMode; label: string; icon: typeof Sun }[] = [
  { value: "system", label: "System", icon: Monitor },
  { value: "light", label: "Light", icon: Sun },
  { value: "dark", label: "Dark", icon: Moon },
];
const accents = Object.entries(ACCENTS) as [Accent, (typeof ACCENTS)[Accent]][];

const { state } = updater;
const version = ref<string | null>(null);

onMounted(async () => {
  version.value = await getVersion();
});
</script>

<template>
  <ModalShell title="Settings" @close="emit('close')">
    <section>
      <h3 class="text-sm font-medium">Appearance</h3>
      <p class="mt-0.5 text-xs text-ink-500">System follows Windows' light or dark setting.</p>
      <div class="mt-2 inline-flex rounded-md border border-ink-200 p-0.5 text-sm dark:border-ink-700">
        <button
          v-for="m in modes"
          :key="m.value"
          class="inline-flex items-center gap-1.5 rounded px-3 py-1"
          :class="
            settings.theme === m.value
              ? 'bg-accent font-medium text-accent-ink'
              : 'text-ink-500 hover:bg-ink-100 dark:hover:bg-ink-800'
          "
          :aria-pressed="settings.theme === m.value"
          @click="settings.theme = m.value"
        >
          <component :is="m.icon" class="size-3.5" /> {{ m.label }}
        </button>
      </div>
      <p class="mt-4 text-xs text-ink-500">Accent, for buttons and the selected item.</p>
      <div class="mt-2 flex gap-2">
        <button
          v-for="[key, a] in accents"
          :key="key"
          class="size-7 rounded-full ring-offset-2 ring-offset-white dark:ring-offset-ink-900"
          :class="settings.accent === key ? 'ring-2 ring-ink-500' : 'hover:ring-2 hover:ring-ink-300 dark:hover:ring-ink-600'"
          :style="{ background: a.base }"
          :title="a.label"
          :aria-label="a.label"
          :aria-pressed="settings.accent === key"
          @click="settings.accent = key"
        />
      </div>
    </section>

    <section class="mt-6">
      <h3 class="text-sm font-medium">Updates</h3>
      <p class="mt-1 text-sm text-ink-500">
        Agent Studio <span class="tabular-nums">{{ version ?? "…" }}</span>
      </p>
      <div class="mt-3 flex items-center gap-3">
        <button
          :disabled="state.status.kind === 'checking'"
          class="rounded border border-ink-300 px-3 py-1.5 text-sm hover:bg-ink-100 disabled:opacity-40 dark:border-ink-700 dark:hover:bg-ink-800"
          @click="updater.run()"
        >
          Check for updates
        </button>
        <p class="text-sm" role="status">
          <span v-if="state.status.kind === 'checking'" class="text-ink-500">Checking…</span>
          <span v-else-if="state.status.kind === 'current'" class="text-ink-500">You're up to date.</span>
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
        class="rounded px-3 py-1.5 text-sm hover:bg-ink-100 dark:hover:bg-ink-800"
        @click="emit('close')"
      >
        Close
      </button>
    </div>
  </ModalShell>
</template>
