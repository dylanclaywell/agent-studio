<script setup lang="ts">
// Edits one planning skill in place of the Settings list. Esc goes back to the list only
// when there's nothing unsaved, so a stray key doesn't lose an edit.
import { computed, defineAsyncComponent, onMounted, ref } from "vue";
import { api, errorMessage } from "../api";
import { comparison, isDirty, openDraft, RELOAD_NOTE, type Draft } from "../planningSkills";
import type { PlanningSkill } from "../types";

// Monaco loads only when a comparison is first shown.
const TextDiff = defineAsyncComponent(() => import("./TextDiff.vue"));

const props = defineProps<{ skill: PlanningSkill }>();
const emit = defineEmits<{ done: [saved: boolean]; dirty: [dirty: boolean] }>();

const draft = ref<Draft | null>(null);
const error = ref<string | null>(null);
const saving = ref(false);
const comparing = ref(false);
const escHint = ref(false);

const dirty = computed(() => (draft.value ? isDirty(draft.value) : false));

onMounted(async () => {
  try {
    draft.value = openDraft(await api.readPlanningSkill(props.skill.path));
  } catch (e) {
    error.value = errorMessage(e);
  }
});

function changed() {
  escHint.value = false;
  emit("dirty", dirty.value);
}

function useDefault() {
  if (!draft.value) return;
  draft.value.draft = draft.value.defaultText;
  changed();
}

async function save() {
  if (!draft.value) return;
  saving.value = true;
  error.value = null;
  try {
    await api.savePlanningSkill(props.skill.path, draft.value.draft);
    emit("dirty", false);
    emit("done", true);
  } catch (e) {
    error.value = errorMessage(e);
  } finally {
    saving.value = false;
  }
}

function cancel() {
  emit("dirty", false);
  emit("done", false);
}

function onEsc() {
  if (dirty.value) escHint.value = true;
  else cancel();
}
</script>

<template>
  <div @keydown.esc.stop="onEsc">
    <p class="text-sm">
      <span class="font-mono">agent-studio:{{ skill.name }}</span>
      <span v-if="draft && draft.saved === null" class="ml-2 text-xs text-ink-500">
        (deleted; saving brings it back)
      </span>
    </p>
    <p class="mt-1 text-xs text-ink-500">{{ RELOAD_NOTE }}</p>

    <p v-if="error" class="mt-2 text-sm text-red-600 dark:text-red-400">{{ error }}</p>

    <template v-if="draft">
      <textarea
        v-show="!comparing"
        v-model="draft.draft"
        spellcheck="false"
        aria-label="Skill text"
        class="mt-3 block h-[55vh] w-full resize-y rounded border border-ink-300 bg-white p-2 font-mono text-xs leading-relaxed text-ink-900 dark:border-ink-700 dark:bg-ink-950 dark:text-ink-100"
        @input="changed"
      />
      <div v-if="comparing" class="mt-3 h-[55vh] overflow-hidden rounded border border-ink-300 dark:border-ink-700">
        <TextDiff v-bind="comparison(draft)" />
      </div>
      <p v-if="comparing" class="mt-1 text-xs text-ink-500">
        Removed lines are the app's default; added lines are your text.
      </p>

      <div class="mt-3 flex flex-wrap items-center gap-2">
        <button
          class="rounded border border-ink-300 px-3 py-1.5 text-sm hover:bg-ink-100 dark:border-ink-700 dark:hover:bg-ink-800"
          :aria-pressed="comparing"
          @click="comparing = !comparing"
        >
          {{ comparing ? "Back to editing" : "Compare with default" }}
        </button>
        <button
          :disabled="draft.draft === draft.defaultText"
          class="rounded border border-ink-300 px-3 py-1.5 text-sm hover:bg-ink-100 disabled:opacity-40 dark:border-ink-700 dark:hover:bg-ink-800"
          title="Replaces the text with the app's default. Nothing changes on disk until you save."
          @click="useDefault"
        >
          Use the default text
        </button>
        <span class="flex-1" />
        <span v-if="escHint" class="text-xs text-ink-500">Save or cancel first.</span>
        <button class="rounded px-3 py-1.5 text-sm hover:bg-ink-100 dark:hover:bg-ink-800" @click="cancel">
          Cancel
        </button>
        <button
          :disabled="!dirty || saving"
          class="rounded bg-accent px-3 py-1.5 text-sm font-medium text-accent-ink hover:bg-accent-strong disabled:opacity-40"
          @click="save"
        >
          Save
        </button>
      </div>
    </template>
  </div>
</template>
