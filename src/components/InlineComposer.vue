<script setup lang="ts">
import { nextTick, onMounted, ref } from "vue";

// Writing or editing a comment inside the diff, under its lines. Mounted by DiffView
// into a Monaco overlay widget, so it's styled by the thread rules there.
const props = defineProps<{
  /** "line 3" or "lines 3–5" */
  where: string;
  /** Editing a saved draft (Delete is offered) rather than writing a new one. */
  existing: boolean;
  initialBody: string;
  error: string | null;
  busy: boolean;
}>();
const emit = defineEmits<{ save: [body: string]; delete: []; cancel: [] }>();

const body = ref(props.initialBody);
const box = ref<HTMLTextAreaElement | null>(null);
onMounted(async () => {
  await nextTick();
  box.value?.focus();
  box.value?.setSelectionRange(body.value.length, body.value.length);
});

function onKeydown(e: KeyboardEvent) {
  // Keys typed here are for the comment, not the editor around it.
  e.stopPropagation();
  if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
    e.preventDefault();
    if (body.value.trim() && !props.busy) emit("save", body.value);
  } else if (e.key === "Escape") {
    e.preventDefault();
    emit("cancel");
  }
}
</script>

<template>
  <div class="thread thread-draft">
    <div class="thread-entry">
      <span class="thread-avatar" aria-hidden="true">You</span>
      <div class="thread-main">
        <div class="thread-head">
          <span class="thread-author">{{ existing ? "Edit your comment" : "Comment" }} on {{ where }}</span>
        </div>
        <textarea
          ref="box"
          v-model="body"
          rows="3"
          class="thread-input"
          placeholder="What should change here?"
          @keydown="onKeydown"
          @keyup.stop
          @keypress.stop
        />
        <p v-if="error" class="thread-error">{{ error }}</p>
        <div class="thread-actions">
          <button v-if="existing" class="thread-button thread-button-danger" :disabled="busy" @click="emit('delete')">
            Delete
          </button>
          <span class="thread-hint">Ctrl+Enter to save, Esc to cancel</span>
          <button class="thread-button" :disabled="busy" @click="emit('cancel')">Cancel</button>
          <button
            class="thread-button thread-button-primary"
            :disabled="busy || !body.trim()"
            @click="emit('save', body)"
          >
            {{ existing ? "Save" : "Add draft" }}
          </button>
        </div>
      </div>
    </div>
  </div>
</template>
