<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from "vue";
import { api, errorMessage } from "../api";
import {
  WORKING_MODES,
  type BacklogTask,
  type PermissionMode,
  type Repository,
  type Session,
  type StagedSession,
  type WorktreePlan,
} from "../types";
import { BLANK_FIRST_MESSAGE, draftNote, formTitle, holdsWork, startsOnCreate } from "../intake";
import ModalShell from "./ModalShell.vue";

// With a backlog task, the form is the intake (design doc §5.8): Claude drafts the branch
// name and the agent's first message, which are locked until the draft is in, and then
// the user edits both. A staged session fills the form with what the project manager wrote,
// with nothing to draft.
const props = defineProps<{
  repos: Repository[];
  initialRepoId: string | null;
  task?: BacklogTask | null;
  epic?: string | null;
  staged?: StagedSession | null;
}>();
const emit = defineEmits<{ close: []; created: [session: Session] }>();

const repoId = ref(props.staged?.repoId ?? props.initialRepoId ?? props.repos[0]?.id ?? "");
const branchName = ref(props.staged?.branchName ?? "");
const baseBranch = ref("");
const mode = ref<PermissionMode>("default");
// Starts with the planning command; a backlog task's draft replaces it with its own.
const firstMessage = ref(props.staged?.firstMessage ?? (props.task ? "" : BLANK_FIRST_MESSAGE));

const drafting = ref(false);
const note = ref<string | null>(null);

async function draft(task: BacklogTask) {
  drafting.value = true;
  try {
    const d = await api.draftFeature(repoId.value, task, props.epic ?? null);
    branchName.value = d.branchName;
    firstMessage.value = d.firstMessage;
    note.value = draftNote(d);
  } catch (e) {
    note.value = `Claude couldn't draft it: ${errorMessage(e)}`;
  } finally {
    drafting.value = false;
    await nextTick();
    branchInput.value?.focus();
  }
}

const plan = ref<WorktreePlan | null>(null);
const previewError = ref<string | null>(null);
const createError = ref<string | null>(null);
const creating = ref(false);

const repo = computed(() => props.repos.find((r) => r.id === repoId.value));

// Each repository may have its own default base and working mode.
watch(
  repo,
  async (r) => {
    if (!r) return;
    baseBranch.value = r.defaultBase;
    mode.value = await api.defaultWorkingMode(r.id).catch(() => "default" as const);
  },
  { immediate: true },
);

// Re-run the preview shortly after typing stops; ignore results from stale requests.
let timer: ReturnType<typeof setTimeout> | undefined;
let requestId = 0;
const schedulePreview = () => {
  clearTimeout(timer);
  plan.value = null;
  previewError.value = null;
  if (!branchName.value.trim() || !repoId.value) return;
  timer = setTimeout(async () => {
    const id = ++requestId;
    try {
      const result = await api.previewWorktree(repoId.value, branchName.value, baseBranch.value);
      if (id === requestId) plan.value = result;
    } catch (e) {
      if (id === requestId) previewError.value = errorMessage(e);
    }
  }, 250);
};
// Immediate, since a staged session starts with a branch name.
watch([repoId, branchName, baseBranch], schedulePreview, { immediate: true });

async function create() {
  if (!plan.value) return;
  creating.value = true;
  createError.value = null;
  try {
    const session = await api.createSession(
      repoId.value,
      branchName.value,
      baseBranch.value,
      mode.value,
      props.task?.id ?? props.staged?.taskId ?? undefined,
      firstMessage.value.trim() || undefined,
      props.staged?.id,
    );
    emit("created", session);
  } catch (e) {
    createError.value = errorMessage(e);
  } finally {
    creating.value = false;
  }
}

const branchInput = ref<HTMLInputElement>();
onMounted(() => {
  branchInput.value?.focus();
  if (props.task) draft(props.task);
});

const title = computed(() => formTitle(props.task, props.staged));
/** The form is for work already described, in a repository already chosen. */
const described = computed(() => !!props.task || !!props.staged);
const starts = computed(() => startsOnCreate(firstMessage.value));
const hasWork = computed(() =>
  holdsWork({
    drafting: drafting.value,
    branchName: branchName.value,
    firstMessage: firstMessage.value,
    baseBranch: baseBranch.value,
    defaultBase: repo.value?.defaultBase ?? "",
  }),
);

const field = "mt-1 w-full rounded border border-ink-300 bg-transparent px-2 py-1.5 text-sm disabled:opacity-50 dark:border-ink-700";
</script>

<template>
  <ModalShell :title="title" :wide="described" :holds-work="hasWork" @close="emit('close')">
    <form class="space-y-3" @submit.prevent="create">
      <p v-if="drafting" class="text-xs text-ink-500">Claude is drafting the branch name and first message…</p>
      <p v-else-if="note" class="text-xs text-amber-700 dark:text-amber-400">{{ note }}</p>

      <label v-if="repos.length > 1 && !described" class="block text-sm">
        Repository
        <select v-model="repoId" :class="field">
          <option v-for="r in repos" :key="r.id" :value="r.id" class="dark:bg-ink-900">
            {{ r.name }}
          </option>
        </select>
      </label>

      <label class="block text-sm">
        Branch name
        <input
          ref="branchInput"
          v-model="branchName"
          :class="field"
          :placeholder="drafting ? 'Drafting…' : 'feat/user-auth'"
          spellcheck="false"
          :disabled="drafting"
        />
      </label>

      <div class="grid grid-cols-2 gap-3">
        <label class="block text-sm">
          Base branch
          <input v-model="baseBranch" :class="field" spellcheck="false" />
        </label>
        <label class="block text-sm">
          Working mode
          <select v-model="mode" :class="field">
            <option v-for="m in WORKING_MODES" :key="m.value" :value="m.value" class="dark:bg-ink-900">
              {{ m.label }}
            </option>
          </select>
        </label>
      </div>

      <label class="block text-sm">
        First message <span class="text-ink-500">(optional)</span>
        <textarea
          v-model="firstMessage"
          :class="field"
          :rows="described ? 10 : 4"
          :placeholder="drafting ? 'Drafting…' : 'What the agent should do. Sent when it starts.'"
          :disabled="drafting"
        />
        <span class="text-xs text-ink-500">
          The agent starts with this as your first message when you create the session.
        </span>
      </label>

      <div class="rounded border border-ink-200 p-3 text-sm dark:border-ink-800">
        <p v-if="previewError" class="text-red-600 dark:text-red-400">{{ previewError }}</p>
        <template v-else-if="plan">
          <div class="text-xs text-ink-500">Worktree</div>
          <div class="mb-2 break-all font-mono text-xs">{{ plan.worktreePath }}</div>
          <div class="text-xs text-ink-500">
            Files copied from .worktreeinclude ({{ plan.copyFiles.length }})
          </div>
          <ul v-if="plan.copyFiles.length" class="mt-1 max-h-40 overflow-y-auto font-mono text-xs">
            <li v-for="f in plan.copyFiles" :key="f">{{ f }}</li>
          </ul>
          <p v-else class="mt-1 text-xs text-ink-500">
            None. Only files listed in .worktreeinclude that are also gitignored are copied.
          </p>
        </template>
        <p v-else class="text-xs text-ink-500">Enter a branch name to preview the worktree.</p>
      </div>

      <p v-if="createError" class="text-sm text-red-600 dark:text-red-400">{{ createError }}</p>

      <div class="flex justify-end gap-2 pt-1">
        <button
          type="button"
          class="rounded px-3 py-1.5 text-sm hover:bg-ink-100 dark:hover:bg-ink-800"
          @click="emit('close')"
        >
          Cancel
        </button>
        <button
          type="submit"
          :disabled="!plan || creating"
          class="rounded bg-accent font-medium hover:bg-accent-strong px-3 py-1.5 text-sm text-accent-ink disabled:opacity-40"
        >
          {{ creating ? "Creating…" : starts ? "Create and start" : "Create" }}
        </button>
      </div>
    </form>
  </ModalShell>
</template>
