<script setup lang="ts">
import { nextTick, onMounted, ref } from "vue";

const props = defineProps<{
  /** Approving rather than asking for changes. */
  approve: boolean;
  /** Drafts that will be sent. */
  toSend: number;
  /** Outdated drafts, which stay drafts. */
  outdated: number;
  error: string | null;
  busy: boolean;
}>();
const emit = defineEmits<{ submit: [summary: string]; cancel: [] }>();

/** Kept by the parent as it's typed, so the text outlives this component. */
const summary = defineModel<string>("summary", { required: true });
const box = ref<HTMLTextAreaElement | null>(null);
onMounted(async () => {
  await nextTick();
  box.value?.focus();
});

function onKeydown(e: KeyboardEvent) {
  if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
    e.preventDefault();
    if (!props.busy) emit("submit", summary.value);
  } else if (e.key === "Escape") {
    emit("cancel");
  }
}
</script>

<template>
  <div class="shrink-0 border-t border-ink-200 px-4 py-3 dark:border-ink-800">
    <p class="mb-1 text-xs text-ink-500">
      <template v-if="approve">
        Tells the agent the changes are approved and leaves the next step to it<template v-if="toSend">,
          with {{ toSend }} comment{{ toSend === 1 ? "" : "s" }} as suggestions</template>.
        Then switches to the Agent tab.
      </template>
      <template v-else>
        Sends {{ toSend }} comment{{ toSend === 1 ? "" : "s" }} to the agent as one message.
      </template>
      <template v-if="outdated">
        {{ outdated }} outdated draft{{ outdated === 1 ? "" : "s" }} won't be sent and stay{{ outdated === 1 ? "s" : "" }} a draft.
      </template>
    </p>
    <textarea
      ref="box"
      v-model="summary"
      rows="2"
      class="w-full resize-y rounded border border-ink-300 bg-white px-2 py-1.5 text-sm dark:border-ink-700 dark:bg-ink-900"
      :placeholder="`${approve ? 'Approval comment' : 'Overall message'} (optional; Ctrl+Enter to ${approve ? 'approve' : 'submit'}, Esc to cancel)`"
      @keydown="onKeydown"
    />
    <p v-if="error" class="mt-1 text-xs text-red-600 dark:text-red-400">{{ error }}</p>
    <div class="mt-2 flex items-center gap-2">
      <button
        class="rounded bg-accent font-medium hover:bg-accent-strong px-3 py-1 text-xs text-accent-ink disabled:opacity-40"
        :disabled="busy"
        @click="emit('submit', summary)"
      >
        {{ approve ? "Approve" : "Submit review" }}
      </button>
      <button
        class="rounded px-3 py-1 text-xs hover:bg-ink-100 dark:hover:bg-ink-800"
        :disabled="busy"
        @click="emit('cancel')"
      >
        Cancel
      </button>
    </div>
  </div>
</template>
