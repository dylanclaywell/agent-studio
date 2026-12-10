<script setup lang="ts">
import { ref, watchEffect } from "vue";
import { commentCard, type CardOptions } from "../threadCard";
import type { ReviewComment } from "../types";

// The thread card the diff shows (threadCard.ts), for a page outside the editor.
const props = defineProps<{ comment: ReviewComment; options: CardOptions }>();
const host = ref<HTMLElement | null>(null);
watchEffect(() => host.value?.replaceChildren(commentCard(props.comment, props.options)));
</script>

<template>
  <div ref="host" />
</template>
