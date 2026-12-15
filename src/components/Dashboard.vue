<script setup lang="ts">
import { computed } from "vue";
import type { Repository, Session, StagedSession } from "../types";
import type { AttentionItem } from "../events";
import { dashboardLayout } from "../dashboard";
import SessionRow from "./SessionRow.vue";
import StagedRow from "./StagedRow.vue";

const props = defineProps<{
  sessions: Session[];
  staged: StagedSession[];
  repos: Repository[];
  showRepo: boolean;
  items: AttentionItem[];
}>();
const emit = defineEmits<{
  remove: [session: Session];
  open: [session: Session];
  review: [session: Session];
  openStaged: [staged: StagedSession];
}>();

const layout = computed(() => dashboardLayout(props.sessions, props.items, props.showRepo));

function openProjectManager() {
  const pm = layout.value.projectManager;
  if (pm) emit("open", pm.session);
}

function repoName(id: string) {
  if (!props.showRepo) return null;
  return props.repos.find((r) => r.id === id)?.name ?? "unknown repository";
}
</script>

<template>
  <div class="space-y-6 py-4">
    <ul v-if="layout.projectManager">
      <SessionRow
        :session="layout.projectManager.session"
        :repo-name="null"
        :items="layout.projectManager.items"
        @open="openProjectManager"
      />
    </ul>
    <section>
      <h2 v-if="layout.projectManager" class="mb-2 text-xs uppercase tracking-wide text-ink-500">Sessions</h2>
      <ul v-if="staged.length || layout.rows.length" class="space-y-2">
        <StagedRow
          v-for="s in staged"
          :key="s.id"
          :staged="s"
          :repo-name="repoName(s.repoId)"
          @open="emit('openStaged', s)"
        />
        <SessionRow
          v-for="r in layout.rows"
          :key="r.session.id"
          :session="r.session"
          :repo-name="repoName(r.session.repoId)"
          :items="r.items"
          @open="emit('open', r.session)"
          @remove="emit('remove', r.session)"
          @review="emit('review', r.session)"
        />
      </ul>
      <p v-else class="py-6 text-center text-sm text-ink-500">No sessions yet. Start one with “New feature”.</p>
    </section>
  </div>
</template>
