<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { api, errorMessage } from "../api";
import type { Session } from "../types";
import { running, sessionTerminal, startTerminal } from "../terminals";
import OutboxBanner from "./OutboxBanner.vue";

const props = defineProps<{ session: Session }>();
const emit = defineEmits<{ back: []; chat: []; review: [] }>();

const container = ref<HTMLDivElement | null>(null);
const error = ref<string | null>(null);
const starting = ref(false);
const isRunning = computed(() => running.has(props.session.id));

let observer: ResizeObserver | null = null;

async function start() {
  error.value = null;
  starting.value = true;
  try {
    await startTerminal(props.session.id);
  } catch (e) {
    error.value = errorMessage(e);
  } finally {
    starting.value = false;
  }
}

async function stop() {
  try {
    await api.closeTerminal(props.session.id);
  } catch (e) {
    error.value = errorMessage(e);
  }
}

onMounted(() => {
  const t = sessionTerminal(props.session.id);
  container.value!.appendChild(t.element);
  if (!t.opened) {
    t.term.open(t.element);
    t.opened = true;
  }
  t.fit.fit();
  observer = new ResizeObserver(() => t.fit.fit());
  observer.observe(container.value!);
  t.term.focus();
  if (!isRunning.value) start();
});

onUnmounted(() => {
  observer?.disconnect();
  // The terminal lives on (see terminals.ts); only its element leaves this view.
  const t = sessionTerminal(props.session.id);
  t.element.remove();
});
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col">
    <header class="flex items-center gap-3 border-b border-zinc-200 px-6 py-3 dark:border-zinc-800">
      <button
        class="rounded px-2 py-1 text-sm hover:bg-zinc-100 dark:hover:bg-zinc-800"
        @click="emit('back')"
      >
        ← Sessions
      </button>
      <div class="min-w-0 flex-1">
        <h1 class="truncate text-base font-semibold">Terminal · {{ session.branchName }}</h1>
        <p class="truncate text-xs text-zinc-500">
          {{ starting ? "Starting…" : isRunning ? "Agent running" : "Agent not running" }}
        </p>
      </div>
      <button
        v-if="isRunning"
        class="shrink-0 rounded border border-zinc-300 px-2 py-1 text-xs hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
        title="End the agent's process. Its conversation is kept and resumes next time."
        @click="stop"
      >
        End agent
      </button>
      <button
        v-else
        class="shrink-0 rounded bg-zinc-900 px-2 py-1 text-xs text-white disabled:opacity-40 dark:bg-zinc-100 dark:text-zinc-900"
        :disabled="starting"
        @click="start"
      >
        Start agent
      </button>
      <button
        class="shrink-0 rounded border border-zinc-300 px-2 py-1 text-xs hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
        @click="emit('review')"
      >
        Review
      </button>
      <button
        class="shrink-0 rounded border border-zinc-300 px-2 py-1 text-xs hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
        @click="emit('chat')"
      >
        Chat
      </button>
    </header>
    <p v-if="error" class="px-6 py-2 text-sm text-red-600 dark:text-red-400">{{ error }}</p>
    <OutboxBanner :session-id="session.id" />
    <div class="min-h-0 flex-1 bg-[#0c0c0c] p-2">
      <div ref="container" class="h-full w-full" />
    </div>
  </div>
</template>
