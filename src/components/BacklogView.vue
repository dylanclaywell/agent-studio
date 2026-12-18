<script setup lang="ts">
// A repository's backlog, read through drbacklog (design doc §5.8): a list grouped by
// status or epic, and the selected task in a panel beside it, where a to-do task can be
// started as a feature session.
import { computed, nextTick, onMounted, reactive, ref, watch } from "vue";
import {
  ArrowDownNarrowWide,
  ArrowUpNarrowWide,
  ChevronDown,
  ChevronRight,
  Circle,
  CircleCheck,
  CircleSlash,
  RefreshCw,
  Search,
  X,
} from "@lucide/vue";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, errorMessage } from "../api";
import type { Backlog, BacklogTask, Repository, TaskPriority, TaskStatus } from "../types";
import {
  SORT_KEYS,
  SORT_LABELS,
  STATUS_LABELS,
  type Grouping,
  epicTitle,
  excerpt,
  groupByEpic,
  groupByStatus,
  matchScore,
  relativePath,
  saveGrouping,
  saveSort,
  savedGrouping,
  savedSort,
  sortTasks,
  unresolvedReason,
} from "../backlog";
import { externalLink, renderMarkdown } from "../plan";
import { PANEL_WIDTHS, usePanelWidth } from "../panelWidth";
import ResizeHandle from "./ResizeHandle.vue";

const detailWidth = usePanelWidth(PANEL_WIDTHS.backlogDetail);

const props = defineProps<{ repo: Repository }>();
const emit = defineEmits<{ start: [task: BacklogTask, epic: string | null] }>();

const backlog = ref<Backlog | null>(null);
const error = ref<string | null>(null);
const busy = ref(false);
const grouping = ref<Grouping>(savedGrouping());
watch(grouping, (g) => saveGrouping(g));
/** Group keys folded shut. Done and Closed start folded: To do is what's worked from. */
const folded = reactive(new Set<string>(["status:DONE", "status:CLOSED"]));
const sort = reactive(savedSort());
watch(sort, (s) => saveSort({ ...s }));
const query = ref("");
const searching = computed(() => query.value.trim() !== "");
/** While searching, every group with a match starts open; folds made then are kept
 *  apart and forgotten when the search is cleared. */
const searchFolded = reactive(new Set<string>());
watch(searching, (on) => {
  if (!on) searchFolded.clear();
});
const isFolded = (key: string) => (searching.value ? searchFolded : folded).has(key);
const selectedId = ref<number | null>(null);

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
const unresolved = computed(() => (backlog.value?.kind === "unresolved" ? backlog.value : null));
/** A missing file drbacklog resolved to, which can be started as a new backlog. */
const creatable = computed(() => {
  const u = unresolved.value;
  return u?.active && !u.candidates.includes(u.active) ? u.active : null;
});

/** The tasks the search matches, in the chosen sort; best matches first while searching. */
const shown = computed<BacklogTask[]>(() => {
  const d = data.value;
  if (!d) return [];
  const sorted = sortTasks(d.tasks, sort.key, sort.reversed);
  if (!searching.value) return sorted;
  const scored = sorted
    .map((t) => ({ t, score: matchScore(t, epicTitle(d.epics, t.epicId), query.value) }))
    .filter((x): x is { t: BacklogTask; score: number } => x.score !== null);
  // Stable, so equal matches keep the chosen sort.
  return scored.sort((a, b) => b.score - a.score).map(({ t }) => t);
});

interface Group {
  key: string;
  label: string;
  tasks: BacklogTask[];
  /** Epic progress: finished of counted. */
  progress?: { done: number; total: number };
}

const groups = computed<Group[]>(() => {
  const d = data.value;
  if (!d) return [];
  const tasks = shown.value;
  if (grouping.value === "epic") {
    return groupByEpic(tasks, d.epics).map((g) => ({
      key: `epic:${g.epicId ?? "none"}`,
      label: g.label,
      tasks: g.tasks,
      progress: { done: g.done, total: g.total },
    }));
  }
  return groupByStatus(tasks)
    .filter((g) => !searching.value || g.tasks.length)
    .map((g) => ({ key: `status:${g.status}`, label: g.label, tasks: g.tasks }));
});

const todoCount = computed(() => data.value?.tasks.filter((t) => t.status === "TODO").length ?? 0);
/** The tasks showing, top to bottom, for moving the selection with the arrow keys. */
const visible = computed(() => groups.value.flatMap((g) => (isFolded(g.key) ? [] : g.tasks)));
const selected = computed(() => data.value?.tasks.find((t) => t.id === selectedId.value) ?? null);

// A task that's gone after a refresh closes the panel.
watch(data, () => {
  if (selectedId.value !== null && !selected.value) selectedId.value = null;
});

function toggleFold(key: string) {
  const set = searching.value ? searchFolded : folded;
  if (set.has(key)) set.delete(key);
  else set.add(key);
}

const list = ref<HTMLElement | null>(null);
const searchBox = ref<HTMLInputElement | null>(null);

function clearSearch() {
  query.value = "";
  searchBox.value?.focus();
}

/** Esc clears the search, then returns to the list; Down or Enter moves into the
 *  results, selecting the first. */
function onSearchKey(e: KeyboardEvent) {
  if (e.key === "Escape") {
    e.stopPropagation();
    if (query.value) query.value = "";
    else list.value?.focus();
  } else if (e.key === "ArrowDown" || e.key === "Enter") {
    e.preventDefault();
    list.value?.focus();
    const first = visible.value[0];
    if (first && !visible.value.some((t) => t.id === selectedId.value)) select(first.id);
  }
}

async function select(id: number | null) {
  selectedId.value = id;
  if (id === null) return;
  await nextTick();
  list.value?.querySelector(`[data-task="${id}"]`)?.scrollIntoView({ block: "nearest" });
}

function onKey(e: KeyboardEvent) {
  if (e.key === "/" && !e.ctrlKey && !e.altKey && !e.metaKey) {
    e.preventDefault();
    searchBox.value?.focus();
    return;
  }
  if (e.key === "Escape") {
    select(null);
    return;
  }
  if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
  e.preventDefault();
  const tasks = visible.value;
  if (!tasks.length) return;
  const at = tasks.findIndex((t) => t.id === selectedId.value);
  const next = at < 0 ? 0 : Math.min(tasks.length - 1, Math.max(0, at + (e.key === "ArrowDown" ? 1 : -1)));
  select(tasks[next].id);
}

const rel = (file: string) => relativePath(props.repo.path, file);

const PRIORITY: Record<TaskPriority, { label: string; bar: string }> = {
  HIGH: { label: "High", bar: "bg-danger" },
  MEDIUM: { label: "Medium", bar: "bg-warn" },
  LOW: { label: "Low", bar: "bg-fg-3" },
};

const STATUS_ICON: Record<TaskStatus, typeof Circle> = {
  TODO: Circle,
  DONE: CircleCheck,
  CLOSED: CircleSlash,
};

function onMarkdownClick(e: MouseEvent) {
  const a = (e.target as HTMLElement).closest("a");
  if (!a) return;
  e.preventDefault();
  const href = externalLink(a.getAttribute("href"));
  if (href) openUrl(href);
}

onMounted(load);
</script>

<template>
  <div class="flex min-h-0 min-w-0 flex-1">
    <div class="flex min-w-0 flex-1 flex-col">
      <div class="flex items-center gap-3 border-b border-line px-5 pt-1 pb-2.5 text-xs">
        <span v-if="data" class="min-w-0 truncate text-fg-3" :title="data.file">{{ rel(data.file) }}</span>
        <span v-if="data && searching" class="shrink-0 tabular-nums text-fg-3">
          {{ shown.length }} of {{ data.tasks.length }} match
        </span>
        <span v-else-if="data" class="shrink-0 tabular-nums text-fg-3">{{ todoCount }} to do</span>
        <span v-else-if="busy" class="text-fg-3">Reading the backlog…</span>
        <div class="ml-auto flex shrink-0 items-center gap-2">
          <label
            v-if="data"
            class="flex h-7 w-56 items-center gap-1.5 rounded-control bg-hover px-2.5 text-fg-3 focus-within:bg-panel focus-within:text-fg focus-within:ring-2 focus-within:ring-accent"
          >
            <Search class="h-3.5 w-3.5 shrink-0" />
            <input
              ref="searchBox"
              v-model="query"
              type="text"
              class="min-w-0 flex-1 bg-transparent text-fg outline-none placeholder:text-fg-3"
              placeholder="Search tasks ( / )"
              aria-label="Search tasks"
              spellcheck="false"
              @keydown="onSearchKey"
            />
            <button
              v-if="query"
              class="shrink-0 rounded-chip text-fg-3 hover:text-fg"
              title="Clear the search (Esc)"
              @click="clearSearch"
            >
              <X class="h-3.5 w-3.5" />
            </button>
          </label>
          <div v-if="data" class="flex items-center">
            <select
              v-model="sort.key"
              class="h-7 rounded-l-control border border-line-strong bg-raised px-2 text-fg"
              aria-label="Sort tasks by"
              title="Sort tasks within each group"
            >
              <option v-for="key in SORT_KEYS" :key="key" :value="key">{{ SORT_LABELS[key] }}</option>
            </select>
            <button
              class="h-7 rounded-r-control border border-l-0 border-line-strong bg-raised px-2 text-fg-2 hover:bg-hover hover:text-fg"
              :title="sort.reversed ? 'Reversed; click for the usual order' : 'Reverse the order'"
              :aria-pressed="sort.reversed"
              @click="sort.reversed = !sort.reversed"
            >
              <ArrowUpNarrowWide v-if="sort.reversed" class="h-3.5 w-3.5" />
              <ArrowDownNarrowWide v-else class="h-3.5 w-3.5" />
            </button>
          </div>
          <div
            v-if="data"
            class="seg"
            role="radiogroup"
            aria-label="Group tasks by"
          >
            <button
              v-for="g in (['status', 'epic'] as const)"
              :key="g"
              role="radio"
              :aria-checked="grouping === g"
              class="hover:text-fg focus-visible:outline-2 focus-visible:outline-accent"
              @click="grouping = g"
            >
              {{ g === "status" ? "By status" : "By epic" }}
            </button>
          </div>
          <button
            class="btn btn-sm"
            title="Read the backlog file again"
            :disabled="busy"
            @click="load"
          >
            <RefreshCw class="h-3.5 w-3.5" :class="{ 'animate-spin motion-reduce:animate-none': busy }" />
            Refresh
          </button>
        </div>
      </div>

      <div
        ref="list"
        class="min-h-0 flex-1 overflow-y-auto px-5 py-3 outline-none"
        tabindex="0"
        @keydown="onKey"
      >
        <p v-if="error" class="mb-3 text-sm text-danger">{{ error }}</p>

        <div v-if="unresolved" class="max-w-xl space-y-3 text-sm">
          <p>{{ unresolvedReason(repo.path, unresolved.active) }}</p>
          <ul v-if="unresolved.candidates.length" class="space-y-1">
            <li v-for="c in unresolved.candidates" :key="c" class="flex items-center gap-2">
              <span class="min-w-0 flex-1 truncate" :title="c">{{ rel(c) }}</span>
              <button
                class="btn btn-sm btn-outline"
                :disabled="busy"
                @click="choose(c, false)"
              >
                Use this
              </button>
            </li>
          </ul>
          <button
            v-if="creatable"
            class="btn btn-sm btn-outline"
            :disabled="busy"
            @click="choose(creatable, true)"
          >
            Start a new backlog at {{ rel(creatable) }}
          </button>
          <p class="text-xs text-fg-3">
            drbacklog saves the choice in .drbacklog.json in the repository, for agents too.
          </p>
          <details class="text-xs text-fg-3">
            <summary class="cursor-pointer">drbacklog's message</summary>
            <p class="mt-1 whitespace-pre-wrap">{{ unresolved.message }}</p>
          </details>
        </div>

        <p v-if="data && data.tasks.length === 0" class="py-10 text-center text-sm text-fg-3">
          The backlog has no tasks yet.
        </p>
        <p v-else-if="data && searching && shown.length === 0" class="py-10 text-center text-sm text-fg-3">
          No tasks match “{{ query.trim() }}”.
        </p>

        <section v-for="g in groups" :key="g.key" class="mb-5">
          <button
            class="mb-1 flex w-full items-center gap-2 rounded-control px-1 py-1 text-left text-[12.5px] hover:bg-hover"
            :aria-expanded="!isFolded(g.key)"
            @click="toggleFold(g.key)"
          >
            <ChevronRight v-if="isFolded(g.key)" class="h-3.5 w-3.5 text-fg-3" />
            <ChevronDown v-else class="h-3.5 w-3.5 text-fg-3" />
            <span class="font-semibold">{{ g.label }}</span>
            <span class="tabular-nums text-fg-3">{{ g.tasks.length }}</span>
            <template v-if="g.progress && g.progress.total">
              <span class="ml-auto text-xs tabular-nums text-fg-3">
                {{ g.progress.done }} of {{ g.progress.total }} done
              </span>
              <span class="h-[5px] w-20 overflow-hidden rounded-full bg-selected">
                <span
                  class="block h-full rounded-full bg-ok"
                  :style="{ width: `${(100 * g.progress.done) / g.progress.total}%` }"
                />
              </span>
            </template>
          </button>

          <ul v-if="!isFolded(g.key)">
            <li v-for="t in g.tasks" :key="t.id">
              <button
                class="relative flex w-full items-start gap-3 rounded-control py-2 pr-3 pl-4 text-left focus-visible:outline-2 focus-visible:outline-accent"
                :class="
                  t.id === selectedId
                    ? 'bg-selected'
                    : 'hover:bg-hover'
                "
                :data-task="t.id"
                :aria-current="t.id === selectedId"
                :title="t.priority ? `${PRIORITY[t.priority].label} priority` : 'No priority set'"
                @click="select(t.id === selectedId ? null : t.id)"
              >
                <span
                  v-if="t.priority"
                  class="absolute top-2.5 bottom-2.5 left-1 w-[3px] rounded-full"
                  :class="PRIORITY[t.priority].bar"
                />
                <component
                  :is="STATUS_ICON[t.status]"
                  v-if="grouping === 'epic'"
                  class="mt-0.5 h-4 w-4 shrink-0 text-fg-3"
                  :aria-label="STATUS_LABELS[t.status]"
                />
                <span class="mt-px w-8 shrink-0 text-right text-xs tabular-nums text-fg-3">{{ t.id }}</span>
                <span class="min-w-0 flex-1">
                  <span
                    class="block truncate text-[13px] font-medium"
                    :class="{
                      'text-fg-3': t.status !== 'TODO',
                      'line-through decoration-fg-3': t.status === 'CLOSED',
                    }"
                  >
                    {{ t.title }}
                  </span>
                  <span v-if="excerpt(t.description)" class="mt-0.5 block truncate text-xs text-fg-3">
                    {{ excerpt(t.description) }}
                  </span>
                </span>
                <span
                  v-if="grouping === 'status' && epicTitle(data!.epics, t.epicId)"
                  class="mt-px max-w-[12rem] shrink-0 truncate text-xs text-fg-3"
                >
                  {{ epicTitle(data!.epics, t.epicId) }}
                </span>
              </button>
            </li>
          </ul>
        </section>
      </div>
    </div>

    <ResizeHandle
      v-if="selected && data"
      v-model="detailWidth.width.value"
      :spec="PANEL_WIDTHS.backlogDetail"
      panel="right"
      @commit="detailWidth.save"
    />
    <Transition
      enter-active-class="transition duration-150 ease-out motion-reduce:transition-none"
      enter-from-class="translate-x-2 opacity-0"
      leave-active-class="transition duration-100 ease-in motion-reduce:transition-none"
      leave-to-class="translate-x-2 opacity-0"
    >
      <aside
        v-if="selected && data"
        class="flex shrink-0 flex-col border-l border-line"
        :style="{ width: `${detailWidth.width.value}px`, maxWidth: 'calc(100% - 20rem)' }"
        aria-label="Task details"
      >
        <div class="flex items-center gap-2 px-6 pt-4">
          <span class="pill">
            <component :is="STATUS_ICON[selected.status]" class="h-3.5 w-3.5" />
            {{ STATUS_LABELS[selected.status] }}
          </span>
          <button
            v-if="selected.status === 'TODO'"
            class="btn btn-sm btn-primary ml-auto"
            title="Start a feature session for this task"
            @click="emit('start', selected, epicTitle(data.epics, selected.epicId))"
          >
            Start feature
          </button>
          <button
            class="btn btn-icon"
            :class="{ 'ml-auto': selected.status !== 'TODO' }"
            title="Close (Esc)"
            @click="select(null)"
          >
            <X class="h-4 w-4" />
          </button>
        </div>

        <div class="min-h-0 flex-1 overflow-y-auto px-6 pb-8">
          <header class="ticket mt-2 flex items-baseline gap-3">
            <span class="ticket-number shrink-0 tabular-nums">{{ selected.id }}</span>
            <h2 class="ticket-title min-w-0">{{ selected.title }}</h2>
          </header>

          <dl
            class="mt-5 grid grid-cols-[5.5rem_1fr] gap-x-4 gap-y-2 border-y border-line py-3 text-sm"
          >
            <dt class="text-fg-3">Priority</dt>
            <dd class="flex items-center gap-2">
              <template v-if="selected.priority">
                <span class="h-3 w-[3px] rounded-full" :class="PRIORITY[selected.priority].bar" />
                {{ PRIORITY[selected.priority].label }}
              </template>
              <span v-else class="text-fg-3">Not set</span>
            </dd>
            <dt class="text-fg-3">Epic</dt>
            <dd>
              <span v-if="epicTitle(data.epics, selected.epicId)">{{ epicTitle(data.epics, selected.epicId) }}</span>
              <span v-else class="text-fg-3">None</span>
            </dd>
            <template v-if="selected.created">
              <dt class="text-fg-3">Created</dt>
              <dd class="tabular-nums">{{ selected.created }}</dd>
            </template>
          </dl>

          <!-- eslint-disable-next-line vue/no-v-html -->
          <article
            v-if="selected.description.trim()"
            class="spec-body mt-5 text-sm leading-relaxed"
            @click="onMarkdownClick"
            v-html="renderMarkdown(selected.description)"
          />
          <p v-else class="mt-5 text-sm text-fg-3">No description.</p>

          <section v-if="selected.resolution" class="mt-6 border-t border-line pt-4">
            <h3 class="mb-2 text-sm font-semibold">Resolution</h3>
            <!-- eslint-disable-next-line vue/no-v-html -->
            <article
              class="spec-body text-sm leading-relaxed"
              @click="onMarkdownClick"
              v-html="renderMarkdown(selected.resolution)"
            />
          </section>
        </div>
      </aside>
    </Transition>
  </div>
</template>

<style scoped>
/* The panel's one display moment: the task's number as a large ticket figure beside
   its title, in Segoe's display cut. */
.ticket {
  font-family: var(--font-display);
}
.ticket-number {
  font-size: 2rem;
  line-height: 1;
  font-weight: 300;
  letter-spacing: -0.02em;
  color: var(--color-fg-3);
}
.ticket-number::before {
  content: "#";
  font-size: 0.55em;
  vertical-align: 0.6em;
  margin-right: 0.05em;
}
.ticket-title {
  font-size: 1.375rem;
  line-height: 1.25;
  font-weight: 600;
  letter-spacing: -0.01em;
  text-wrap: balance;
}
</style>
