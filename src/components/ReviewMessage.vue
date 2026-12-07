<script setup lang="ts">
import { ref } from "vue";
import type { ReviewMessage, ThreadReplyMessage } from "../chat/reviewMessage";

// A submitted review in the chat (its summary and one line per comment), or an answer
// sent in a comment's thread (which comment, and what was said), with the full message
// as sent behind a toggle.
defineProps<{ review?: ReviewMessage; thread?: ThreadReplyMessage; text: string }>();

const full = ref(false);
</script>

<template>
  <div class="flex justify-end">
    <div class="max-w-[80%] rounded-lg border border-zinc-300 px-3 py-2 text-sm dark:border-zinc-700">
      <template v-if="review">
        <p class="font-semibold">
          Code review · {{ review.comments.length }} comment{{ review.comments.length === 1 ? "" : "s" }}
        </p>
        <p v-if="review.summary" class="mt-1 whitespace-pre-wrap">{{ review.summary }}</p>
        <ul class="mt-1 space-y-0.5">
          <li v-for="c in review.comments" :key="c.label" class="truncate text-xs" :title="c.body">
            <span class="font-mono text-zinc-500">{{ c.label }}</span>
            <span class="text-zinc-500"> {{ c.location }} — </span>{{ c.body }}
          </li>
        </ul>
      </template>
      <template v-else-if="thread">
        <p class="font-semibold">Reply on review comment {{ thread.label }}</p>
        <p class="truncate text-xs text-zinc-500" :title="thread.location">{{ thread.location }}</p>
        <p class="mt-1 whitespace-pre-wrap">{{ thread.body }}</p>
      </template>
      <button class="mt-1 text-xs text-zinc-500 underline" @click="full = !full">
        {{ full ? "Hide the message as sent" : "Show the message as sent" }}
      </button>
      <pre
        v-if="full"
        class="mt-1 max-h-80 overflow-auto rounded bg-zinc-100 px-2 py-1 font-mono text-[11px] whitespace-pre-wrap dark:bg-zinc-900"
      >{{ text }}</pre>
    </div>
  </div>
</template>
