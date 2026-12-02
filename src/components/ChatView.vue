<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { chatFor } from "../chat/store";
import { modeLabel, type Session } from "../types";
import ToolCallRow from "./ToolCallRow.vue";

const props = defineProps<{ session: Session }>();
const emit = defineEmits<{ back: [] }>();

// The session object is kept current from events by the app (see App.vue).
const chat = computed(() => chatFor(props.session.id));
const status = computed(() => props.session.status);
const mode = computed(() => props.session.currentMode ?? props.session.workingMode);
const cost = computed(() => props.session.costUsd);

const scroller = ref<HTMLElement | null>(null);
const pinned = ref(true);

function onScroll() {
  const el = scroller.value;
  if (el) pinned.value = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
}

// Follow new output, unless the user has scrolled up to read.
watch(
  () => {
    const items = chat.value.items;
    const last = items[items.length - 1];
    return [items.length, last?.kind === "text" ? last.text.length : 0, chat.value.thinking];
  },
  async () => {
    if (!pinned.value) return;
    await nextTick();
    scroller.value?.scrollTo({ top: scroller.value.scrollHeight });
  },
);
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col">
    <header class="flex items-center gap-3 border-b border-zinc-200 px-6 py-3 dark:border-zinc-800">
      <button
        class="rounded px-2 py-1 text-sm hover:bg-zinc-100 dark:hover:bg-zinc-800"
        @click="emit('back')"
      >
        ← Sessions
      </button>
      <div class="min-w-0 flex-1">
        <h1 class="truncate text-base font-semibold">{{ session.branchName }}</h1>
        <p class="truncate text-xs text-zinc-500">
          {{ status }} · {{ mode === "plan" ? "Planning" : modeLabel(mode) }} · ${{ cost.toFixed(4) }}
          <template v-if="chat.model"> · {{ chat.model }}</template>
        </p>
      </div>
    </header>

    <section ref="scroller" class="flex-1 space-y-3 overflow-y-auto px-6 py-4" @scroll="onScroll">
      <p v-if="chat.items.length === 0" class="py-10 text-center text-sm text-zinc-500">
        <template v-if="session.conversationStarted">
          Earlier messages aren't shown yet. New messages appear here.
        </template>
        <template v-else>No messages yet.</template>
      </p>

      <template v-for="item in chat.items" :key="item.id">
        <div v-if="item.kind === 'user'" class="flex justify-end">
          <div class="max-w-[80%] rounded-lg bg-zinc-900 px-3 py-2 text-sm whitespace-pre-wrap text-white dark:bg-zinc-100 dark:text-zinc-900">
            {{ item.text }}
          </div>
        </div>

        <div v-else-if="item.kind === 'text'" class="text-sm leading-relaxed whitespace-pre-wrap">
          {{ item.text }}<span v-if="item.streaming" class="ml-0.5 inline-block h-4 w-1.5 animate-pulse bg-zinc-400 align-text-bottom" />
        </div>

        <ToolCallRow
          v-else-if="item.kind === 'tool'"
          :name="item.name"
          :input="item.input"
          :partial-input="item.partialInput"
          :state="item.state"
          :result="item.result"
        />

        <div
          v-else-if="item.kind === 'permission'"
          class="rounded border border-amber-300 bg-amber-50 px-3 py-2 text-sm dark:border-amber-700 dark:bg-amber-950"
        >
          <span class="font-medium">{{ item.request.displayName ?? item.request.toolName }}</span>
          wants permission
          <span v-if="item.request.description" class="text-zinc-600 dark:text-zinc-400">: {{ item.request.description }}</span>
          <span class="ml-1 text-xs text-zinc-500">
            {{ item.state === "pending" ? "(waiting for you)" : `(${item.answer ?? "resolved"})` }}
          </span>
        </div>

        <p
          v-else-if="item.kind === 'notice'"
          class="text-center text-xs"
          :class="item.level === 'error' ? 'text-red-600 dark:text-red-400' : 'text-zinc-500'"
        >
          {{ item.text }}
        </p>
      </template>

      <p v-if="chat.thinking" class="animate-pulse text-xs text-zinc-500">Thinking…</p>
    </section>

    <footer class="border-t border-zinc-200 px-6 py-3 text-xs text-zinc-500 dark:border-zinc-800">
      Sending messages comes in the next step.
    </footer>
  </div>
</template>
