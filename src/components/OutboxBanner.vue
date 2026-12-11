<script setup lang="ts">
import { computed, ref } from "vue";
import { api, errorMessage } from "../api";
import { canSendAnyway, describeOutbox, outboxFor, sendAnyway, watchOutbox } from "../outbox";

const props = defineProps<{ sessionId: string }>();
watchOutbox(props.sessionId);

const outbox = computed(() => outboxFor(props.sessionId));
const line = computed(() => describeOutbox(outbox.value));
const error = ref<string | null>(null);

/** The first waiting message goes in the input box, for the user to send. */
async function putInInput() {
  const first = outbox.value?.waiting[0];
  if (!first) return;
  error.value = null;
  try {
    await api.putInTerminalInput(props.sessionId, first.id);
  } catch (e) {
    error.value = errorMessage(e);
  }
}

/** The user says the input box is empty: the message held for it goes now. */
async function sendNow() {
  error.value = null;
  try {
    await api.sendTerminalOutboxAnyway(props.sessionId);
  } catch (e) {
    error.value = errorMessage(e);
  }
}
</script>

<template>
  <div
    v-if="line"
    class="flex items-center gap-2 border-b border-amber-200 bg-amber-50 px-6 py-2 text-xs dark:border-amber-900 dark:bg-amber-950"
  >
    <span class="flex-1">{{ line }}</span>
    <span v-if="error" class="text-red-600 dark:text-red-400">{{ error }}</span>
    <button
      v-if="canSendAnyway(outbox)"
      class="rounded border border-ink-300 px-2 py-0.5 hover:bg-white dark:border-ink-700 dark:hover:bg-ink-900"
      :title="sendAnyway.title"
      @click="sendNow"
    >
      {{ sendAnyway.label }}
    </button>
    <button
      v-if="outbox?.hold !== 'sending' && outbox?.hold !== 'blocked'"
      class="rounded border border-ink-300 px-2 py-0.5 hover:bg-white dark:border-ink-700 dark:hover:bg-ink-900"
      title="Paste it into the terminal's input box without sending, so you can send it yourself"
      @click="putInInput"
    >
      Put it in the input box
    </button>
  </div>
</template>
