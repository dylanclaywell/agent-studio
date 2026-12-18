<script setup lang="ts">
// The repository page's running commands: every run command running in one of the
// repository's sessions, with the session running it, a Stop for each and a Stop all
// across the sessions. Shown only while something runs.
import { computed, ref, watch } from "vue";
import { Square } from "@lucide/vue";
import { errorMessage } from "../api";
import { repoRuns, runKey, runLabel, type RepoRun } from "../runCommands";
import { loadRuns, runStates, stopRun, stopRuns } from "../runs";
import { sessionName, type Session } from "../types";

const props = defineProps<{ sessions: Session[] }>();
const emit = defineEmits<{ open: [session: Session] }>();

const runs = computed(() => repoRuns(props.sessions, runStates));
const error = ref<string | null>(null);
/** Commands being stopped, whose buttons wait. */
const busy = ref(new Set<string>());

function key(r: RepoRun): string {
  return `${r.session.id}\u001f${runKey(r)}`;
}

// Commands may have been started from any session's view; later changes arrive as events.
watch(
  () => props.sessions.map((s) => s.id).join(),
  async () => {
    const loaded = await Promise.allSettled(props.sessions.map((s) => loadRuns(s.id)));
    const failed = loaded.find((r) => r.status === "rejected");
    error.value = failed ? errorMessage(failed.reason) : null;
  },
  { immediate: true },
);

/** Runs `action`, the buttons of `stopping` waiting meanwhile. */
async function report(stopping: RepoRun[], action: () => Promise<unknown>) {
  error.value = null;
  const keys = stopping.map(key);
  busy.value = new Set([...busy.value, ...keys]);
  try {
    await action();
  } catch (e) {
    error.value = errorMessage(e);
  } finally {
    const next = new Set(busy.value);
    for (const k of keys) next.delete(k);
    busy.value = next;
  }
}

function stop(r: RepoRun) {
  report([r], () => stopRun(r.session.id, r));
}

/** Stops every running command of every session listed, the sessions side by side. */
function stopAll() {
  const stopping = runs.value;
  const sessionIds = [...new Set(stopping.map((r) => r.session.id))];
  report(stopping, async () => {
    const stopped = await Promise.allSettled(sessionIds.map((id) => stopRuns(id)));
    const failed = stopped.find((r) => r.status === "rejected");
    if (failed) throw failed.reason;
  });
}

const button =
  "inline-flex items-center gap-1 rounded border border-ink-300 px-2 py-0.5 text-xs hover:bg-ink-100 disabled:opacity-40 dark:border-ink-700 dark:hover:bg-ink-800";
</script>

<template>
  <section
    v-if="runs.length || error"
    class="mt-4 overflow-hidden rounded-lg border border-ink-200 bg-white shadow-sm dark:border-ink-800 dark:bg-ink-900"
  >
    <div class="flex items-center gap-2 border-b border-ink-200 bg-ink-100 px-4 py-2 dark:border-ink-800 dark:bg-ink-800/60">
      <h2 class="text-xs font-semibold uppercase tracking-wide text-ink-600 dark:text-ink-300">
        Running commands
        <span v-if="runs.length" class="ml-1 font-normal text-ink-500">{{ runs.length }}</span>
      </h2>
      <div class="flex-1" />
      <button
        v-if="runs.length"
        :class="button"
        :disabled="runs.every((r) => busy.has(key(r)))"
        title="Stop every running command of every session of this repository: Ctrl+C, then end whatever is still running after a few seconds"
        @click="stopAll"
      >
        <Square class="size-3" /> Stop all
      </button>
    </div>
    <p v-if="error" class="px-4 py-2 text-xs text-red-600 dark:text-red-400">{{ error }}</p>
    <ul v-if="runs.length" class="divide-y divide-ink-200 dark:divide-ink-800">
      <li v-for="r in runs" :key="key(r)" class="flex items-center gap-3 px-4 py-2 text-sm">
        <span class="size-2 shrink-0 rounded-full bg-green-500" />
        <span class="shrink-0 font-medium">{{ runLabel(r) }}</span>
        <button
          class="min-w-0 truncate text-left text-xs text-ink-500 hover:underline"
          title="Open the session running it"
          @click="emit('open', r.session)"
        >
          {{ sessionName(r.session) }}
        </button>
        <div class="flex-1" />
        <button
          :class="button"
          :disabled="busy.has(key(r))"
          title="Ctrl+C, then end whatever is still running after a few seconds"
          @click="stop(r)"
        >
          <Square class="size-3" /> Stop
        </button>
      </li>
    </ul>
  </section>
</template>
