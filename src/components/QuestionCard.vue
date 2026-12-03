<script setup lang="ts">
import { computed, reactive, ref } from "vue";
import type { PermissionRequest } from "../chat/events";
import { answerPermission } from "../chat/actions";
import { buildAnswers, questionsOf, toggle, type Selection } from "../chat/question";

const props = defineProps<{
  sessionId: string;
  itemId: string;
  request: PermissionRequest;
  state: "pending" | "answered";
  answer: string | null;
}>();

const questions = computed(() => questionsOf(props.request));
const selections = reactive<Selection[]>(questions.value.map(() => ({ chosen: [], other: "" })));
const answers = computed(() => buildAnswers(questions.value, selections));
const busy = ref(false);

function onOther(i: number) {
  // For a single choice, typing an answer replaces the picked option.
  if (!questions.value[i].multiSelect && selections[i].other.trim()) selections[i].chosen = [];
}

async function submit() {
  const a = answers.value;
  if (!a) return;
  busy.value = true;
  try {
    await answerPermission(props.sessionId, props.itemId, "answer", Object.values(a).join("; "), undefined, a);
  } finally {
    busy.value = false;
  }
}

async function decline() {
  busy.value = true;
  try {
    await answerPermission(
      props.sessionId,
      props.itemId,
      "deny",
      "Declined to answer",
      "The user declined to answer. Continue without it, or ask in plain text.",
    );
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <div
    class="rounded-lg border text-sm"
    :class="
      state === 'pending'
        ? 'border-sky-300 bg-sky-50 dark:border-sky-700 dark:bg-sky-950'
        : 'border-zinc-200 dark:border-zinc-800'
    "
  >
    <div class="px-3 pt-2 font-medium">The agent has a question</div>

    <div v-if="questions.length === 0" class="px-3 py-2 text-xs text-zinc-600 dark:text-zinc-400">
      The question couldn't be read.
      <pre class="mt-1 overflow-auto font-mono whitespace-pre-wrap">{{ JSON.stringify(request.input, null, 2) }}</pre>
    </div>

    <fieldset
      v-for="(q, i) in questions"
      :key="q.question"
      class="mx-3 my-2 space-y-1"
      :disabled="state === 'answered' || busy"
    >
      <legend class="mb-1">
        <span v-if="q.header" class="mr-1 rounded bg-white/70 px-1.5 py-0.5 text-xs dark:bg-black/30">
          {{ q.header }}
        </span>
        {{ q.question }}
        <span v-if="q.multiSelect" class="text-xs text-zinc-500">(choose any)</span>
      </legend>
      <label
        v-for="o in q.options"
        :key="o.label"
        class="flex cursor-pointer items-start gap-2 rounded px-2 py-1 hover:bg-black/5"
      >
        <input
          :type="q.multiSelect ? 'checkbox' : 'radio'"
          :name="`${itemId}-${i}`"
          class="mt-1"
          :checked="selections[i].chosen.includes(o.label)"
          @change="toggle(q, selections[i], o.label)"
        />
        <span>
          {{ o.label }}
          <span v-if="o.description" class="block text-xs text-zinc-600 dark:text-zinc-400">
            {{ o.description }}
          </span>
        </span>
      </label>
      <input
        v-model="selections[i].other"
        class="w-full rounded border border-zinc-300 bg-white px-2 py-1 text-sm dark:border-zinc-700 dark:bg-zinc-900"
        placeholder="Other…"
        @input="onOther(i)"
      />
    </fieldset>

    <div v-if="state === 'answered'" class="px-3 pb-2 text-xs text-zinc-500">
      {{ answer ?? "Resolved" }}
    </div>
    <div v-else class="flex gap-2 px-3 pb-3">
      <button
        class="rounded bg-zinc-900 px-3 py-1 text-xs text-white disabled:opacity-40 dark:bg-zinc-100 dark:text-zinc-900"
        :disabled="busy || !answers"
        @click="submit"
      >
        Answer
      </button>
      <button
        class="rounded px-3 py-1 text-xs hover:bg-black/5 disabled:opacity-40"
        :disabled="busy"
        @click="decline"
      >
        Don't answer
      </button>
    </div>
  </div>
</template>
