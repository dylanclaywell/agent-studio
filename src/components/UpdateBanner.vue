<script setup lang="ts">
// Offers a newer release from GitHub, found by the check at startup (not in dev builds)
// or one asked for in Settings. It never installs on its own: installing restarts the
// app, which ends its agents.
import { onMounted, ref } from "vue";
import { relaunch } from "@tauri-apps/plugin-process";
import { Download as DownloadIcon } from "@lucide/vue";
import { errorMessage } from "../api";
import { updater } from "../updater";
import { NO_DOWNLOAD, downloadLabel, onDownloadEvent, type Download } from "../updates";

const { state } = updater;
const download = ref<Download | null>(null);
const error = ref<string | null>(null);
// A dev build would install the release over the installed app.
const dev = import.meta.env.DEV;

onMounted(() => {
  if (!dev) updater.run(true);
});

async function install() {
  const u = state.update;
  if (!u || dev) return;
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
    v-if="state.update && !state.dismissed"
    class="fixed right-4 bottom-4 z-50 w-80 rounded-pane border border-line-strong bg-overlay p-4 text-sm shadow-pop"
    role="status"
  >
    <div class="flex items-start gap-2.5">
      <DownloadIcon class="mt-0.5 size-4 shrink-0 text-accent" />
      <div class="min-w-0 flex-1">
        <p class="font-display font-semibold">Agent Studio {{ state.update.version }} is available</p>
        <p class="mt-1 text-xs text-fg-2">
          Installing restarts the app, which ends the agents running in it. Their conversations resume
          when you open them again.
        </p>
        <p v-if="dev" class="mt-1 text-xs text-fg-3">Dev builds don't install updates.</p>
        <p v-if="error" class="mt-2 text-xs text-danger">{{ error }}</p>
        <p v-if="download" class="mt-2 text-xs tabular-nums">{{ downloadLabel(download) }}</p>
        <div v-else class="mt-3 flex gap-1.5">
          <button :disabled="dev" class="btn btn-sm btn-primary" @click="install">
            Install and restart
          </button>
          <button class="btn btn-sm" @click="state.dismissed = true">
            Later
          </button>
        </div>
      </div>
    </div>
  </div>
</template>
