<script setup lang="ts">
import { computed, ref } from "vue";
import type { PermissionDecision } from "../api";
import type { PermissionRequest } from "../chat/events";
import { answerPermission } from "../chat/actions";

const props = defineProps<{
  sessionId: string;
  itemId: string;
  request: PermissionRequest;
  state: "pending" | "answered";
  answer: string | null;
}>();

const isPlan = computed(() => props.request.toolName === "ExitPlanMode");
const input = computed(() => (props.request.input ?? {}) as Record<string, unknown>);
const str = (k: string) => (typeof input.value[k] === "string" ? (input.value[k] as string) : null);

const title = computed(() =>
  isPlan.value
    ? "The plan is ready for review"
    : `${props.request.displayName ?? props.request.toolName} needs your permission`,
);

/** The part of the input worth reading before deciding. */
const detail = computed(() => {
  if (isPlan.value) return str("plan");
  return (
    str("command") ??
    [str("file_path"), str("content") ?? str("new_string")].filter(Boolean).join("\n\n") ??
    null
  ) || JSON.stringify(props.request.input, null, 2);
});

// "Allow for this session" only differs from "allow once" when the CLI suggests rules.
const canAllowForSession = computed(
  () => !isPlan.value && props.request.permissionSuggestions.length > 0,
);

const writingMessage = ref(false);
const message = ref("");
const busy = ref(false);

async function decide(decision: PermissionDecision, label: string, msg?: string) {
  busy.value = true;
  try {
    await answerPermission(props.sessionId, props.itemId, decision, label, msg);
  } finally {
    busy.value = false;
    writingMessage.value = false;
  }
}
</script>

<template>
  <div
    class="rounded-lg border text-sm"
    :class="
      state === 'pending'
        ? 'border-amber-300 bg-amber-50 dark:border-amber-700 dark:bg-amber-950'
        : 'border-zinc-200 dark:border-zinc-800'
    "
  >
    <div class="px-3 pt-2">
      <div class="font-medium">{{ title }}</div>
      <div v-if="request.description && !isPlan" class="text-xs text-zinc-600 dark:text-zinc-400">
        {{ request.description }}
      </div>
    </div>
    <pre
      class="mx-3 my-2 max-h-72 overflow-auto rounded bg-white/70 p-2 text-xs whitespace-pre-wrap dark:bg-black/30"
      :class="isPlan ? 'font-sans text-sm' : 'font-mono'"
      >{{ detail }}</pre
    >

    <div v-if="state === 'answered'" class="px-3 pb-2 text-xs text-zinc-500">
      {{ answer ?? "Resolved" }}
    </div>

    <div v-else-if="writingMessage" class="space-y-2 px-3 pb-3">
      <textarea
        v-model="message"
        rows="2"
        class="w-full rounded border border-zinc-300 bg-white px-2 py-1 dark:border-zinc-700 dark:bg-zinc-900"
        :placeholder="isPlan ? 'What should change in the plan?' : 'Tell the agent why, or what to do instead'"
      />
      <div class="flex gap-2">
        <button
          class="rounded bg-zinc-900 px-3 py-1 text-xs text-white disabled:opacity-40 dark:bg-zinc-100 dark:text-zinc-900"
          :disabled="busy || !message.trim()"
          @click="decide('deny', isPlan ? 'Sent back with feedback' : 'Denied with a message', message.trim())"
        >
          {{ isPlan ? "Send feedback" : "Deny with message" }}
        </button>
        <button class="rounded px-3 py-1 text-xs hover:bg-black/5" @click="writingMessage = false">
          Cancel
        </button>
      </div>
    </div>

    <div v-else class="flex flex-wrap gap-2 px-3 pb-3">
      <button
        class="rounded bg-zinc-900 px-3 py-1 text-xs text-white disabled:opacity-40 dark:bg-zinc-100 dark:text-zinc-900"
        :disabled="busy"
        @click="decide('allowOnce', isPlan ? 'Plan approved' : 'Allowed once')"
      >
        {{ isPlan ? "Approve plan & start" : "Allow once" }}
      </button>
      <button
        v-if="canAllowForSession"
        class="rounded border border-zinc-300 px-3 py-1 text-xs hover:bg-black/5 disabled:opacity-40 dark:border-zinc-700"
        :disabled="busy"
        @click="decide('allowForSession', 'Allowed for this session')"
      >
        Allow for this session
      </button>
      <button
        class="rounded border border-zinc-300 px-3 py-1 text-xs hover:bg-black/5 disabled:opacity-40 dark:border-zinc-700"
        :disabled="busy"
        @click="writingMessage = true"
      >
        {{ isPlan ? "Keep planning…" : "Deny with message…" }}
      </button>
      <button
        v-if="!isPlan"
        class="rounded px-3 py-1 text-xs text-red-700 hover:bg-red-100 disabled:opacity-40 dark:text-red-400 dark:hover:bg-red-950"
        :disabled="busy"
        @click="decide('deny', 'Denied')"
      >
        Deny
      </button>
    </div>
  </div>
</template>
