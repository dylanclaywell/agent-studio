<script setup lang="ts">
// A repository's backlog, read through drbacklog (design doc §5.8). Read-only for now.
import { computed, onMounted, reactive, ref } from "vue";
import { ChevronDown, ChevronRight, RefreshCw } from "@lucide/vue";
import { api, errorMessage } from "../api";
import type { Backlog, Repository } from "../types";
import { epicTitle, groupByStatus, relativePath, unresolvedReason } from "../backlog";

const props = defineProps<{ repo: Repository }>();

const backlog = ref<Backlog | null>(null);
const error = ref<string | null>(null);
const busy = ref(false);
/** Tasks whose details are open. */
const openTasks = reactive(new Set<number>());
/** Done and Closed start folded: To do is what's worked from. */
const folded = reactive(new Set<string>(["DONE", "CLOSED"]));

async function run(fn: () => Promise<Backlog>) {
  busy.value = true;
  try {
    backlog.value = await fn();
    error.value = null;
  } catch (e) {
    error.value = errorMessage(e);
  } finally {
    busy.value = false;
  }
}

const load = () => run(() => api.loadBacklog(props.repo.id));
const choose = (file: string, create: boolean) =>
  run(() => api.chooseBacklogFile(props.repo.id, file, create));

const data = computed(() => (backlog.value?.kind === "loaded" ? backlog.value.data : null));
const groups = computed(() => (data.value ? groupByStatus(data.value.tasks) : []));
const unresolved = computed(() => (backlog.value?.kind === "unresolved" ? backlog.value : null));
/** A missing file drbacklog resolved to, which can be started as a new backlog. */
const creatable = computed(() => {
  const u = unresolved.value;
  return u?.active && !u.candidates.includes(u.active) ? u.active : null;
});

function toggle<T>(set: Set<T>, v: T) {
  if (set.has(v)) set.delete(v);
  else set.add(v);
}

const rel = (file: string) => relativePath(props.repo.path, file);

const PRIORITY_STYLES: Record<string, string> = {
  HIGH: "border-red-300 text-red-700 dark:border-red-800 dark:text-red-400",
  MEDIUM: "border-amber-300 text-amber-700 dark:border-amber-800 dark:text-amber-400",
  LOW: "border-zinc-300 text-zinc-600 dark:border-zinc-700 dark:text-zinc-400",
};

onMounted(load);
</script>

<template>
  <div class="py-3">
    <div class="mb-3 flex items-center gap-2 text-xs text-zinc-500">
      <span v-if="data" class="truncate" :title="data.file">{{ rel(data.file) }}</span>
      <span v-else-if="busy">Reading the backlog…</span>
      <button
        class="ml-auto flex items-center gap-1 rounded px-1.5 py-0.5 hover:bg-zinc-100 disabled:opacity-40 dark:hover:bg-zinc-800"
        title="Read the backlog file again"
        :disabled="busy"
        @click="load"
      >
        <RefreshCw class="h-3.5 w-3.5" :class="{ 'animate-spin': busy }" /> Refresh
      </button>
    </div>

    <p v-if="error" class="mb-3 text-sm text-red-600 dark:text-red-400">{{ error }}</p>

    <div v-if="unresolved" class="space-y-3 text-sm">
      <p>{{ unresolvedReason(repo.path, unresolved.active) }}</p>
      <ul v-if="unresolved.candidates.length" class="space-y-1">
        <li v-for="c in unresolved.candidates" :key="c" class="flex items-center gap-2">
          <span class="min-w-0 flex-1 truncate" :title="c">{{ rel(c) }}</span>
          <button
            class="shrink-0 rounded border border-zinc-300 px-2 py-0.5 text-xs hover:bg-zinc-100 disabled:opacity-40 dark:border-zinc-700 dark:hover:bg-zinc-800"
            :disabled="busy"
            @click="choose(c, false)"
          >
            Use this
          </button>
        </li>
      </ul>
      <button
        v-if="creatable"
        class="rounded border border-zinc-300 px-2 py-1 text-xs hover:bg-zinc-100 disabled:opacity-40 dark:border-zinc-700 dark:hover:bg-zinc-800"
        :disabled="busy"
        @click="choose(creatable, true)"
      >
        Start a new backlog at {{ rel(creatable) }}
      </button>
      <p class="text-xs text-zinc-500">
        drbacklog saves the choice in .drbacklog.json in the repository, for agents too.
      </p>
      <details class="text-xs text-zinc-500">
        <summary class="cursor-pointer">drbacklog's message</summary>
        <p class="mt-1 whitespace-pre-wrap">{{ unresolved.message }}</p>
      </details>
    </div>

    <template v-if="data">
      <p v-if="data.tasks.length === 0" class="py-6 text-center text-sm text-zinc-500">
        The backlog has no tasks yet.
      </p>
      <template v-else>
        <section v-for="g in groups" :key="g.status" class="mb-4">
          <button
            class="mb-1 flex items-center gap-1 text-xs font-semibold uppercase text-zinc-500"
            @click="toggle(folded, g.status)"
          >
            <ChevronRight v-if="folded.has(g.status)" class="h-3.5 w-3.5" />
            <ChevronDown v-else class="h-3.5 w-3.5" />
            {{ g.label }} ({{ g.tasks.length }})
          </button>
          <ul v-if="!folded.has(g.status)" class="divide-y divide-zinc-200 dark:divide-zinc-800">
            <li v-for="t in g.tasks" :key="t.id">
              <button
                class="flex w-full items-center gap-2 py-1.5 text-left text-sm hover:bg-zinc-50 dark:hover:bg-zinc-900"
                @click="toggle(openTasks, t.id)"
              >
                <span class="w-10 shrink-0 text-xs text-zinc-500">#{{ t.id }}</span>
                <span class="min-w-0 flex-1 truncate">{{ t.title }}</span>
                <span
                  v-if="epicTitle(data.epics, t.epicId)"
                  class="shrink-0 truncate text-xs text-zinc-500"
                >
                  {{ epicTitle(data.epics, t.epicId) }}
                </span>
                <span
                  v-if="t.priority"
                  class="shrink-0 rounded border px-1.5 text-[11px]"
                  :class="PRIORITY_STYLES[t.priority]"
                >
                  {{ t.priority.toLowerCase() }}
                </span>
              </button>
              <div v-if="openTasks.has(t.id)" class="mb-2 ml-12 space-y-2 text-sm">
                <p v-if="t.description" class="whitespace-pre-wrap">{{ t.description }}</p>
                <p v-else class="text-zinc-500">No description.</p>
                <p v-if="t.resolution" class="whitespace-pre-wrap">
                  <span class="text-zinc-500">Resolution:</span> {{ t.resolution }}
                </p>
                <p v-if="t.created" class="text-xs text-zinc-500">Created {{ t.created }}</p>
              </div>
            </li>
          </ul>
        </section>
      </template>
    </template>
  </div>
</template>
