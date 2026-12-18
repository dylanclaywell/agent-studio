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
    class="mx-3 my-2 flex items-center gap-2 rounded-control bg-warn/10 px-3 py-1.5 text-xs text-fg"
  >
    <span class="size-1.5 shrink-0 rounded-full bg-warn" aria-hidden="true"></span>
    <span class="flex-1">{{ line }}</span>
    <span v-if="error" class="text-danger">{{ error }}</span>
    <button
      v-if="canSendAnyway(outbox)"
      class="btn btn-sm btn-outline"
      :title="sendAnyway.title"
      @click="sendNow"
    >
      {{ sendAnyway.label }}
    </button>
    <button
      v-if="outbox?.hold !== 'sending' && outbox?.hold !== 'blocked'"
      class="btn btn-sm btn-outline"
      title="Paste it into the terminal's input box without sending, so you can send it yourself"
      @click="putInInput"
    >
      Put it in the input box
    </button>
  </div>
</template>
