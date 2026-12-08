<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from "vue";
import { chatFor, loadHistory } from "../chat/store";
import { setMode } from "../chat/actions";
import { WORKING_MODES, modeLabel, type PermissionMode, type Session } from "../types";
import ToolCallRow from "./ToolCallRow.vue";
import PermissionCard from "./PermissionCard.vue";
import QuestionCard from "./QuestionCard.vue";
import { isQuestion } from "../chat/question";
import ChatComposer from "./ChatComposer.vue";
import ReviewMessage from "./ReviewMessage.vue";
import { parseReviewMessage, parseThreadReply } from "../chat/reviewMessage";
import PlanPanel from "./PlanPanel.vue";
import InfoPanel from "./InfoPanel.vue";
import { specWriteCount } from "../plan";
import { useSpecs } from "../useSpecs";

const props = defineProps<{ session: Session; focusItemId?: string | null }>();
const emit = defineEmits<{ back: []; review: []; terminal: [] }>();

// The session object is kept current from events by the app (see App.vue).
const chat = computed(() => chatFor(props.session.id));
const status = computed(() => props.session.status);
const mode = computed(() => props.session.currentMode ?? props.session.workingMode);
const cost = computed(() => props.session.costUsd);

watch(() => props.session.id, loadHistory, { immediate: true });

// The session object is the app's shared state, so it is updated in place.
async function changeMode(e: Event) {
  const select = e.target as HTMLSelectElement;
  const previous = props.session.workingMode;
  const mode = select.value as PermissionMode;
  props.session.workingMode = mode;
  if (!(await setMode(props.session.id, mode))) {
    props.session.workingMode = previous;
    select.value = previous;
  }
}

// The Plan panel: reloads when the agent finishes writing a spec, or the status changes
// (e.g. a turn ended). It opens by itself the first time a spec appears, unless the
// user has opened or closed it.
const spec = useSpecs(
  () => props.session.id,
  () => `${specWriteCount(chat.value)}:${props.session.status}`,
);
// One side panel at a time: the plan or the session info.
const panel = ref<"plan" | "info" | null>(null);
let planToggled = false;
watch(
  () => spec.specs.value.length > 0,
  (has) => {
    if (has && !planToggled && panel.value === null) panel.value = "plan";
  },
);
function togglePanel(which: "plan" | "info") {
  if (which === "plan") planToggled = true;
  panel.value = panel.value === which ? null : which;
}
function panelButton(which: "plan" | "info") {
  return panel.value === which
    ? "border-zinc-400 bg-zinc-100 dark:border-zinc-600 dark:bg-zinc-800"
    : "border-zinc-300 hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800";
}

const scroller = ref<HTMLElement | null>(null);
const pinned = ref(true);

function onScroll() {
  const el = scroller.value;
  if (el) pinned.value = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
}

// Opened from a dashboard item: show its card. Otherwise start at the newest output.
onMounted(async () => {
  await nextTick();
  const el = scroller.value;
  if (!el) return;
  const card = props.focusItemId
    ? el.querySelector<HTMLElement>(`[data-item-id="${CSS.escape(props.focusItemId)}"]`)
    : null;
  if (card) {
    card.scrollIntoView({ block: "center" });
    onScroll();
  } else {
    el.scrollTo({ top: el.scrollHeight });
  }
});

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
      <button
        class="shrink-0 rounded border px-2 py-1 text-xs"
        :class="panelButton('plan')"
        title="Show the spec the agent is working from (.claude/specs/ in the worktree)"
        @click="togglePanel('plan')"
      >
        Plan<template v-if="spec.specs.value.length"> ({{ spec.specs.value.length }})</template>
      </button>
      <button
        class="shrink-0 rounded border px-2 py-1 text-xs"
        :class="panelButton('info')"
        title="Session details, settings files and what the agent has loaded"
        @click="togglePanel('info')"
      >
        Info
      </button>
      <button
        class="shrink-0 rounded border border-zinc-300 px-2 py-1 text-xs hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
        title="Review the session's changes"
        @click="emit('review')"
      >
        Review
      </button>
      <button
        class="shrink-0 rounded border border-zinc-300 px-2 py-1 text-xs hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
        title="Work with the agent in its own interface, in a terminal"
        @click="emit('terminal')"
      >
        Terminal
      </button>
      <label class="flex shrink-0 items-center gap-2 text-xs text-zinc-500">
        Mode
        <select
          :value="session.workingMode"
          class="rounded border border-zinc-300 bg-white px-1.5 py-1 text-xs text-zinc-900 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
          title="The mode the agent works in. Applies to the running agent right away."
          @change="changeMode"
        >
          <option v-for="m in WORKING_MODES" :key="m.value" :value="m.value">{{ m.label }}</option>
        </select>
      </label>
    </header>

    <div class="flex min-h-0 flex-1">
      <div class="flex min-w-0 flex-1 flex-col">
        <section ref="scroller" class="flex-1 space-y-3 overflow-y-auto px-6 py-4" @scroll="onScroll">
          <p v-if="chat.items.length === 0" class="py-10 text-center text-sm text-zinc-500">
            No messages yet.
          </p>

          <template v-for="item in chat.items" :key="item.id">
            <ReviewMessage
              v-if="item.kind === 'user' && parseReviewMessage(item.text)"
              :review="parseReviewMessage(item.text)!"
              :text="item.text"
            />
            <ReviewMessage
              v-else-if="item.kind === 'user' && parseThreadReply(item.text)"
              :thread="parseThreadReply(item.text)!"
              :text="item.text"
            />
            <div v-else-if="item.kind === 'user'" class="flex justify-end">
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

            <QuestionCard
              v-else-if="item.kind === 'permission' && isQuestion(item.request)"
              :data-item-id="item.id"
              :session-id="session.id"
              :item-id="item.id"
              :request="item.request"
              :state="item.state"
              :answer="item.answer"
            />

            <PermissionCard
              v-else-if="item.kind === 'permission'"
              :data-item-id="item.id"
              :session-id="session.id"
              :item-id="item.id"
              :request="item.request"
              :state="item.state"
              :answer="item.answer"
            />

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

        <ChatComposer :session-id="session.id" :chat="chat" />
      </div>

      <PlanPanel
        v-if="panel === 'plan'"
        class="w-[45%] max-w-2xl shrink-0"
        :specs="spec.specs.value"
        :selected="spec.selected.value"
        :text="spec.text.value"
        :error="spec.error.value"
        @select="spec.select"
        @refresh="spec.reload"
        @close="togglePanel('plan')"
      />
      <InfoPanel
        v-else-if="panel === 'info'"
        class="w-[45%] max-w-md shrink-0"
        :session="session"
        :chat="chat"
        @close="togglePanel('info')"
      />
    </div>
  </div>
</template>
