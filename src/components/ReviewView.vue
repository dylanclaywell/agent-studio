<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { api, errorMessage } from "../api";
import type { ChangeSet, Session } from "../types";
import { fileName, groupByFolder, keepSelection, statusLetter, totals } from "../review";

const props = defineProps<{ session: Session }>();
const emit = defineEmits<{ back: []; chat: [] }>();

const changes = ref<ChangeSet | null>(null);
const error = ref<string | null>(null);
const loading = ref(false);
const selected = ref<string | null>(null);
// Only the latest load may update the view; a slower earlier one is dropped.
let latest = 0;

async function reload() {
  const run = ++latest;
  loading.value = true;
  try {
    const set = await api.listChanges(props.session.id);
    if (run !== latest) return;
    changes.value = set;
    selected.value = keepSelection(set.files, selected.value);
    error.value = null;
  } catch (e) {
    if (run === latest) error.value = errorMessage(e);
  } finally {
    if (run === latest) loading.value = false;
  }
}

onMounted(reload);
// A turn ending (or any status change) may have changed files.
watch(() => props.session.status, reload);

const groups = computed(() => groupByFolder(changes.value?.files ?? []));
const sum = computed(() => totals(changes.value?.files ?? []));
const current = computed(() => changes.value?.files.find((f) => f.path === selected.value) ?? null);

const STATUS_COLORS: Record<string, string> = {
  A: "text-emerald-600 dark:text-emerald-400",
  U: "text-emerald-600 dark:text-emerald-400",
  M: "text-amber-600 dark:text-amber-400",
  R: "text-sky-600 dark:text-sky-400",
  D: "text-red-600 dark:text-red-400",
  "!": "text-red-600 dark:text-red-400",
};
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
        <h1 class="truncate text-base font-semibold">Review · {{ session.branchName }}</h1>
        <p class="truncate text-xs text-zinc-500">
          {{ session.status }} · against {{ session.baseBranch }}
          <template v-if="changes">
            (merge base {{ changes.mergeBase.slice(0, 8) }}) · {{ changes.files.length }}
            file{{ changes.files.length === 1 ? "" : "s" }}
            <span class="text-emerald-600 dark:text-emerald-400">+{{ sum.additions }}</span>
            <span class="text-red-600 dark:text-red-400">−{{ sum.deletions }}</span>
          </template>
        </p>
      </div>
      <button
        class="shrink-0 rounded border border-zinc-300 px-2 py-1 text-xs hover:bg-zinc-100 disabled:opacity-50 dark:border-zinc-700 dark:hover:bg-zinc-800"
        :disabled="loading"
        title="Reload the changes"
        @click="reload"
      >
        ↻ Refresh
      </button>
      <button
        class="shrink-0 rounded border border-zinc-300 px-2 py-1 text-xs hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
        @click="emit('chat')"
      >
        Chat
      </button>
    </header>

    <p v-if="error" class="px-6 py-3 text-sm text-red-600 dark:text-red-400">{{ error }}</p>

    <div class="flex min-h-0 flex-1">
      <nav class="w-72 shrink-0 overflow-y-auto border-r border-zinc-200 py-2 text-sm dark:border-zinc-800">
        <p v-if="changes && changes.files.length === 0" class="px-4 py-6 text-center text-xs text-zinc-500">
          No changes against {{ session.baseBranch }} yet.
        </p>
        <div v-for="g in groups" :key="g.folder" class="mb-1">
          <div v-if="g.folder" class="truncate px-4 pt-2 pb-0.5 text-[11px] text-zinc-500" :title="g.folder">
            {{ g.folder }}/
          </div>
          <button
            v-for="f in g.files"
            :key="f.path"
            class="flex w-full items-center gap-2 px-4 py-0.5 text-left"
            :class="
              f.path === selected
                ? 'bg-zinc-200 dark:bg-zinc-800'
                : 'hover:bg-zinc-100 dark:hover:bg-zinc-900'
            "
            :title="f.oldPath ? `${f.oldPath} → ${f.path}` : f.path"
            @click="selected = f.path"
          >
            <span class="w-3 shrink-0 font-mono text-xs" :class="STATUS_COLORS[statusLetter(f)]">
              {{ statusLetter(f) }}
            </span>
            <span class="min-w-0 flex-1 truncate" :class="f.status === 'deleted' ? 'line-through opacity-70' : ''">
              {{ fileName(f.path) }}
            </span>
            <span v-if="f.binary" class="shrink-0 text-[11px] text-zinc-500">binary</span>
            <span v-else class="shrink-0 font-mono text-[11px]">
              <span class="text-emerald-600 dark:text-emerald-400">+{{ f.additions }}</span>
              <span class="ml-1 text-red-600 dark:text-red-400">−{{ f.deletions }}</span>
            </span>
          </button>
        </div>
      </nav>

      <section class="min-w-0 flex-1 overflow-auto p-6 text-sm">
        <template v-if="current">
          <p class="font-mono text-xs">
            <template v-if="current.oldPath">{{ current.oldPath }} → </template>{{ current.path }}
          </p>
          <p class="mt-4 text-xs text-zinc-500">The diff view comes in the next step.</p>
        </template>
        <p v-else-if="changes && changes.files.length" class="text-xs text-zinc-500">Pick a file.</p>
      </section>
    </div>
  </div>
</template>
