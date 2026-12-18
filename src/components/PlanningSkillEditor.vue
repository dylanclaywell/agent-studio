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
      <span v-if="draft && draft.saved === null" class="ml-2 text-xs text-fg-3">
        (deleted; saving brings it back)
      </span>
    </p>
    <p class="mt-1 text-xs text-fg-3">{{ RELOAD_NOTE }}</p>

    <p v-if="error" class="mt-2 text-sm text-danger">{{ error }}</p>

    <template v-if="draft">
      <textarea
        v-show="!comparing"
        v-model="draft.draft"
        spellcheck="false"
        aria-label="Skill text"
        class="mt-3 block h-[55vh] w-full resize-y rounded-control border border-line-strong bg-raised p-2.5 font-mono text-xs leading-relaxed text-fg focus:outline-2 focus:outline-offset-1 focus:outline-accent"
        @input="changed"
      />
      <div v-if="comparing" class="mt-3 h-[55vh] overflow-hidden rounded-control border border-line-strong">
        <TextDiff v-bind="comparison(draft)" />
      </div>
      <p v-if="comparing" class="mt-1 text-xs text-fg-3">
        Removed lines are the app's default; added lines are your text.
      </p>

      <div class="mt-3 flex flex-wrap items-center gap-2">
        <button
          class="btn btn-outline"
          :aria-pressed="comparing"
          @click="comparing = !comparing"
        >
          {{ comparing ? "Back to editing" : "Compare with default" }}
        </button>
        <button
          :disabled="draft.draft === draft.defaultText"
          class="btn btn-outline"
          title="Replaces the text with the app's default. Nothing changes on disk until you save."
          @click="useDefault"
        >
          Use the default text
        </button>
        <span class="flex-1" />
        <span v-if="escHint" class="text-xs text-fg-3">Save or cancel first.</span>
        <button class="btn btn-outline" @click="cancel">
          Cancel
        </button>
        <button
          :disabled="!dirty || saving"
          class="btn btn-primary"
          @click="save"
        >
          Save
        </button>
      </div>
    </template>
  </div>
</template>
