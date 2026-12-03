<script setup lang="ts">
import { computed, ref } from "vue";
import type { ChatState } from "../chat/chat";
import { composerControls, isSendKey } from "../chat/composer";
import { interrupt, sendMessage, stop } from "../chat/actions";

const props = defineProps<{ sessionId: string; chat: ChatState }>();

const text = ref("");
const plan = ref(false);
const stopping = ref(false);
const controls = computed(() => composerControls(props.chat));

function send() {
  const message = text.value.trim();
  if (!controls.value.canSend(message)) return;
  const usePlan = controls.value.showPlanOption && plan.value;
  text.value = "";
  plan.value = false;
  sendMessage(props.sessionId, message, usePlan);
}

function onKeydown(e: KeyboardEvent) {
  if (isSendKey(e)) {
    e.preventDefault();
    send();
  }
}

async function onStop() {
  stopping.value = true;
  try {
    await stop(props.sessionId);
  } finally {
    stopping.value = false;
  }
}
</script>

<template>
  <footer class="space-y-2 border-t border-zinc-200 px-6 py-3 dark:border-zinc-800">
    <p v-if="controls.waitingOnYou" class="text-xs text-amber-700 dark:text-amber-400">
      The agent is waiting for your answer above.
    </p>
    <textarea
      v-model="text"
      rows="3"
      class="w-full resize-y rounded border border-zinc-300 bg-white px-3 py-2 text-sm dark:border-zinc-700 dark:bg-zinc-900"
      :placeholder="
        controls.canInterrupt
          ? 'Message (sent after the current turn)'
          : 'Message the agent. Enter to send, Shift+Enter for a new line.'
      "
      @keydown="onKeydown"
    />
    <div class="flex items-center gap-3">
      <label v-if="controls.showPlanOption" class="flex items-center gap-1.5 text-xs">
        <input v-model="plan" type="checkbox" />
        Start with a plan
      </label>
      <div class="ml-auto flex gap-2">
        <button
          v-if="controls.canInterrupt"
          class="rounded border border-zinc-300 px-3 py-1.5 text-sm hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
          @click="interrupt(sessionId)"
        >
          Interrupt
        </button>
        <button
          v-if="controls.canStop"
          class="rounded border border-zinc-300 px-3 py-1.5 text-sm hover:bg-zinc-100 disabled:opacity-40 dark:border-zinc-700 dark:hover:bg-zinc-800"
          :disabled="stopping"
          title="End the agent's process. The next message resumes the conversation."
          @click="onStop"
        >
          {{ stopping ? "Stopping…" : "Stop" }}
        </button>
        <button
          class="rounded bg-zinc-900 px-3 py-1.5 text-sm text-white disabled:opacity-40 dark:bg-zinc-100 dark:text-zinc-900"
          :disabled="!controls.canSend(text)"
          @click="send"
        >
          Send
        </button>
      </div>
    </div>
  </footer>
</template>
