<script setup lang="ts">
// Offers a newer release from GitHub, checked once at startup (not in dev builds). It
// never installs on its own: installing restarts the app, which ends its agents.
import { onMounted, ref } from "vue";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { Download as DownloadIcon } from "@lucide/vue";
import { errorMessage } from "../api";
import { NO_DOWNLOAD, downloadLabel, onDownloadEvent, type Download } from "../updates";

const update = ref<Update | null>(null);
const download = ref<Download | null>(null);
const error = ref<string | null>(null);

onMounted(async () => {
  if (import.meta.env.DEV) return;
  try {
    update.value = await check();
  } catch (e) {
    // Offline, or no release yet: nothing to offer.
    console.warn("update check failed", e);
  }
});

async function install() {
  const u = update.value;
  if (!u) return;
  error.value = null;
  download.value = NO_DOWNLOAD;
  try {
    await u.downloadAndInstall((e) => {
      download.value = onDownloadEvent(download.value ?? NO_DOWNLOAD, e);
    });
    await relaunch();
  } catch (e) {
    download.value = null;
    error.value = errorMessage(e);
  }
}
</script>

<template>
  <div
    v-if="update"
    class="fixed right-4 bottom-4 z-50 w-80 rounded-lg border border-zinc-200 bg-white p-4 text-sm shadow-lg dark:border-zinc-800 dark:bg-zinc-900"
    role="status"
  >
    <div class="flex items-start gap-2">
      <DownloadIcon class="mt-0.5 size-4 shrink-0 text-zinc-500" />
      <div class="min-w-0 flex-1">
        <p class="font-medium">Agent Studio {{ update.version }} is available</p>
        <p class="mt-1 text-xs text-zinc-500">
          Installing restarts the app, which ends the agents running in it. Their conversations resume
          when you open them again.
        </p>
        <p v-if="error" class="mt-2 text-xs text-red-600 dark:text-red-400">{{ error }}</p>
        <p v-if="download" class="mt-2 text-xs tabular-nums">{{ downloadLabel(download) }}</p>
        <div v-else class="mt-3 flex gap-2">
          <button
            class="rounded bg-zinc-900 px-2.5 py-1 text-xs text-white dark:bg-zinc-100 dark:text-zinc-900"
            @click="install"
          >
            Install and restart
          </button>
          <button
            class="rounded px-2.5 py-1 text-xs text-zinc-500 hover:bg-zinc-100 dark:hover:bg-zinc-800"
            @click="update = null"
          >
            Later
          </button>
        </div>
      </div>
    </div>
  </div>
</template>
