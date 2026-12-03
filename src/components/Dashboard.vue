<script setup lang="ts">
import { computed } from "vue";
import type { Repository, Session } from "../types";
import type { AttentionItem, PermissionRequest } from "../chat/events";
import { peekChat } from "../chat/store";
import { isQuestion } from "../chat/question";
import { groupSessions, latestActivity } from "../dashboard";
import SessionRow from "./SessionRow.vue";
import PermissionCard from "./PermissionCard.vue";
import QuestionCard from "./QuestionCard.vue";

const props = defineProps<{
  sessions: Session[];
  repos: Repository[];
  showRepo: boolean;
  items: AttentionItem[];
}>();
const emit = defineEmits<{
  remove: [session: Session];
  open: [session: Session, itemId?: string];
  review: [session: Session];
}>();

const groups = computed(() => groupSessions(props.sessions, props.items));

function repoName(id: string) {
  if (!props.showRepo) return null;
  return props.repos.find((r) => r.id === id)?.name ?? "unknown repository";
}

/** Permissions and questions can be answered here; the rest open the session. */
const answerable = (i: AttentionItem) =>
  (i.kind === "PERMISSION" || i.kind === "QUESTION") && i.payload !== null;
const request = (i: AttentionItem) => i.payload as PermissionRequest;
</script>

<template>
  <div class="space-y-6 py-2">
    <section v-if="groups.needsYou.length">
      <h2 class="text-xs font-semibold tracking-wide text-amber-700 uppercase dark:text-amber-400">
        Needs you
      </h2>
      <ul class="divide-y divide-zinc-200 dark:divide-zinc-800">
        <SessionRow
          v-for="g in groups.needsYou"
          :key="g.session.id"
          :session="g.session"
          :repo-name="repoName(g.session.repoId)"
          @open="emit('open', g.session, g.items.find(answerable)?.id)"
          @remove="emit('remove', g.session)"
          @review="emit('review', g.session)"
        >
          <div class="mt-2 space-y-2">
            <template v-for="item in g.items" :key="item.id">
              <template v-if="answerable(item)">
                <QuestionCard
                  v-if="isQuestion(request(item))"
                  :session-id="g.session.id"
                  :item-id="item.id"
                  :request="request(item)"
                  state="pending"
                  :answer="null"
                />
                <PermissionCard
                  v-else
                  :session-id="g.session.id"
                  :item-id="item.id"
                  :request="request(item)"
                  state="pending"
                  :answer="null"
                />
              </template>
              <button
                v-else
                class="flex w-full items-center gap-2 rounded border px-3 py-2 text-left text-sm hover:bg-black/5"
                :class="
                  item.kind === 'ERROR'
                    ? 'border-red-300 text-red-700 dark:border-red-800 dark:text-red-400'
                    : 'border-emerald-300 dark:border-emerald-800'
                "
                @click="item.kind === 'ERROR' ? emit('open', g.session, item.id) : emit('review', g.session)"
              >
                <span class="text-xs font-semibold uppercase">
                  {{ item.kind === "ERROR" ? "Error" : "Ready" }}
                </span>
                <span class="min-w-0 flex-1 truncate">{{ item.summary }}</span>
                <span class="text-xs text-zinc-500">Open →</span>
              </button>
            </template>
          </div>
        </SessionRow>
      </ul>
    </section>

    <section v-if="groups.working.length">
      <h2 class="text-xs font-semibold tracking-wide text-zinc-500 uppercase">Working</h2>
      <ul class="divide-y divide-zinc-200 dark:divide-zinc-800">
        <SessionRow
          v-for="s in groups.working"
          :key="s.id"
          :session="s"
          :repo-name="repoName(s.repoId)"
          :activity="latestActivity(peekChat(s.id))"
          @open="emit('open', s)"
          @remove="emit('remove', s)"
          @review="emit('review', s)"
        />
      </ul>
    </section>

    <section v-if="groups.rest.length">
      <h2 class="text-xs font-semibold tracking-wide text-zinc-500 uppercase">Idle &amp; done</h2>
      <ul class="divide-y divide-zinc-200 dark:divide-zinc-800">
        <SessionRow
          v-for="s in groups.rest"
          :key="s.id"
          :session="s"
          :repo-name="repoName(s.repoId)"
          @open="emit('open', s)"
          @remove="emit('remove', s)"
          @review="emit('review', s)"
        />
      </ul>
    </section>
  </div>
</template>
