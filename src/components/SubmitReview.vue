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
  <div class="shrink-0 border-t border-line bg-raised px-4 py-3">
    <p class="mb-1.5 text-xs text-fg-2">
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
      class="field resize-y py-1.5 text-[13px]"
      :placeholder="`${approve ? 'Approval comment' : 'Overall message'} (optional; Ctrl+Enter to ${approve ? 'approve' : 'submit'}, Esc to cancel)`"
      @keydown="onKeydown"
    />
    <p v-if="error" class="mt-1 text-xs text-danger">{{ error }}</p>
    <div class="mt-2 flex items-center justify-end gap-2">
      <button class="btn btn-sm btn-outline" :disabled="busy" @click="emit('cancel')">Cancel</button>
      <button
        class="btn btn-sm btn-primary"
        :disabled="busy"
        @click="emit('submit', summary)"
      >
        {{ approve ? "Approve" : "Submit review" }}
      </button>
    </div>
  </div>
</template>
