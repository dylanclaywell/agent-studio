<script setup lang="ts">
import { nextTick, onMounted, ref } from "vue";
import { linesLabel, type LineRange } from "../review";
import type { CommentSide } from "../types";

const props = defineProps<{
  filePath: string;
  side: CommentSide;
  range: LineRange;
  snippet: string;
  /** The text so far: an existing comment's body, or empty for a new one. */
  initialBody: string;
  /** Editing a saved comment (Delete is offered) rather than writing a new one. */
  existing: boolean;
  /** Its code isn't in the file any more; the lines are where it was written. */
  outdated?: boolean;
  error: string | null;
  busy: boolean;
}>();
const emit = defineEmits<{ save: [body: string]; delete: []; cancel: [] }>();

const body = ref(props.initialBody);
const box = ref<HTMLTextAreaElement | null>(null);
onMounted(async () => {
  await nextTick();
  box.value?.focus();
});

function onKeydown(e: KeyboardEvent) {
  if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
    e.preventDefault();
    if (body.value.trim()) emit("save", body.value);
  } else if (e.key === "Escape") {
    emit("cancel");
  }
}
</script>

<template>
  <div class="shrink-0 border-t border-zinc-200 px-4 py-3 dark:border-zinc-800">
    <p class="mb-1 text-xs text-zinc-500">
      {{ existing ? "Draft comment" : "New comment" }} on {{ linesLabel(range) }} of
      <span class="font-mono">{{ filePath }}</span>
      ({{ side === "original" ? "before, at the merge base" : "after, in the worktree" }})
    </p>
    <p v-if="outdated" class="mb-1 text-xs text-amber-700 dark:text-amber-400">
      Outdated: this code isn't in the file any more. It was:
    </p>
    <pre
      class="mb-2 max-h-24 overflow-auto rounded bg-zinc-100 px-2 py-1 font-mono text-[11px] dark:bg-zinc-900"
    >{{ snippet }}</pre>
    <textarea
      ref="box"
      v-model="body"
      rows="3"
      class="w-full resize-y rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-900"
      placeholder="What should change here? (Ctrl+Enter to save, Esc to cancel)"
      @keydown="onKeydown"
    />
    <p v-if="error" class="mt-1 text-xs text-red-600 dark:text-red-400">{{ error }}</p>
    <div class="mt-2 flex items-center gap-2">
      <button
        class="rounded bg-zinc-900 px-3 py-1 text-xs text-white disabled:opacity-40 dark:bg-zinc-100 dark:text-zinc-900"
        :disabled="busy || !body.trim()"
        @click="emit('save', body)"
      >
        {{ existing ? "Save" : "Add draft" }}
      </button>
      <button
        class="rounded px-3 py-1 text-xs hover:bg-zinc-100 dark:hover:bg-zinc-800"
        :disabled="busy"
        @click="emit('cancel')"
      >
        Cancel
      </button>
      <span class="flex-1" />
      <button
        v-if="existing"
        class="rounded px-3 py-1 text-xs text-red-600 hover:bg-red-50 disabled:opacity-40 dark:text-red-400 dark:hover:bg-red-950"
        :disabled="busy"
        @click="emit('delete')"
      >
        Delete
      </button>
    </div>
  </div>
</template>
