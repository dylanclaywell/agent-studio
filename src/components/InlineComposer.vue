<script setup lang="ts">
import { nextTick, onMounted, ref } from "vue";

// Writing or editing a comment inside the diff, under its lines. Mounted by DiffView
// into a Monaco overlay widget, so it's styled by the thread rules there.
const props = defineProps<{
  /** "line 3" or "lines 3–5" */
  where: string;
  /**
   * `new`: a draft comment. `edit`: a saved draft (Delete is offered). `reply`: an
   * answer in a sent comment's thread, sent to the agent at once.
   */
  mode: "new" | "edit" | "reply";
  /** The thread's colour, for a reply (see statusLook). */
  tone?: string;
  error: string | null;
  busy: boolean;
}>();
const emit = defineEmits<{ save: [body: string]; delete: []; cancel: [] }>();

/** Kept by the parent as it's typed, so the text outlives this component. */
const body = defineModel<string>("body", { required: true });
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
  <div class="thread" :class="mode === 'reply' ? `thread-${tone ?? 'sent'} thread-reply-box` : 'thread-draft'">
    <div class="thread-entry">
      <span class="thread-avatar" aria-hidden="true">You</span>
      <div class="thread-main">
        <div class="thread-head">
          <span class="thread-author">
            {{ mode === "reply" ? "Reply to the agent" : mode === "edit" ? "Edit your comment on " + where : "Comment on " + where }}
          </span>
        </div>
        <textarea
          ref="box"
          v-model="body"
          rows="3"
          class="thread-input"
          :placeholder="mode === 'reply' ? 'Answer, or ask a follow-up' : 'What should change here?'"
          @keydown="onKeydown"
          @keyup.stop
          @keypress.stop
        />
        <p v-if="error" class="thread-error">{{ error }}</p>
        <div class="thread-actions">
          <button v-if="mode === 'edit'" class="thread-button thread-button-danger" :disabled="busy" @click="emit('delete')">
            Delete
          </button>
          <span class="thread-hint">
            {{ mode === "reply" ? "Sent to the agent right away. Ctrl+Enter to send, Esc to cancel" : "Ctrl+Enter to save, Esc to cancel" }}
          </span>
          <button class="thread-button" :disabled="busy" @click="emit('cancel')">Cancel</button>
          <button
            class="thread-button thread-button-primary"
            :disabled="busy || !body.trim()"
            @click="emit('save', body)"
          >
            {{ mode === "reply" ? "Send reply" : mode === "edit" ? "Save" : "Add draft" }}
          </button>
        </div>
      </div>
    </div>
  </div>
</template>
