<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import type * as Monaco from "monaco-editor";
import { api, errorMessage } from "../api";
import { languageFor, type DiffLayout } from "../review";
import type { ChangedFile, FileDiff } from "../types";

const props = defineProps<{
  sessionId: string;
  file: ChangedFile;
  layout: DiffLayout;
  /** Changes when the change set reloads, so the open file is read again. */
  version: number;
}>();

const host = ref<HTMLElement | null>(null);
const diff = ref<FileDiff | null>(null);
const error = ref<string | null>(null);
// Monaco objects aren't made reactive (design doc §5.5).
const monaco = shallowRef<typeof Monaco | null>(null);
const editor = shallowRef<Monaco.editor.IStandaloneDiffEditor | null>(null);
let models: Monaco.editor.ITextModel[] = [];
let latest = 0;

const dark = window.matchMedia("(prefers-color-scheme: dark)");
const theme = () => (dark.matches ? "vs-dark" : "vs");
const onScheme = () => monaco.value?.editor.setTheme(theme());

async function ensureEditor() {
  if (editor.value || !host.value) return;
  const m = (await import("../monaco")).monaco;
  if (!host.value || editor.value) return;
  monaco.value = m;
  editor.value = m.editor.createDiffEditor(host.value, {
    readOnly: true,
    originalEditable: false,
    automaticLayout: true,
    renderSideBySide: props.layout === "split",
    // Keep the layout the user picked, even in a narrow window.
    useInlineViewWhenSpaceIsLimited: false,
    scrollBeyondLastLine: false,
    minimap: { enabled: false },
    theme: theme(),
  });
}

async function load() {
  const run = ++latest;
  try {
    const d = await api.fileDiff(props.sessionId, props.file.path);
    if (run !== latest) return;
    diff.value = d;
    error.value = null;
    if (d.binary || d.tooLarge) return;
    await ensureEditor();
    const m = monaco.value;
    if (run !== latest || !m || !editor.value) return;
    const language = languageFor(d.path);
    const next = [
      m.editor.createModel(d.original ?? "", language),
      m.editor.createModel(d.modified ?? "", language),
    ];
    editor.value.setModel({ original: next[0], modified: next[1] });
    models.forEach((model) => model.dispose());
    models = next;
  } catch (e) {
    if (run === latest) error.value = errorMessage(e);
  }
}

onMounted(() => {
  dark.addEventListener("change", onScheme);
  load();
});
watch(() => [props.file.path, props.version], load);
watch(
  () => props.layout,
  (layout) => editor.value?.updateOptions({ renderSideBySide: layout === "split" }),
);
onBeforeUnmount(() => {
  dark.removeEventListener("change", onScheme);
  editor.value?.dispose();
  models.forEach((model) => model.dispose());
});
</script>

<template>
  <div class="relative min-h-0 flex-1">
    <p v-if="error" class="p-6 text-sm text-red-600 dark:text-red-400">{{ error }}</p>
    <p v-else-if="diff?.binary" class="p-6 text-sm text-zinc-500">Binary file; no text diff.</p>
    <p v-else-if="diff?.tooLarge" class="p-6 text-sm text-zinc-500">
      This file is over 2 MB, too large to show here.
    </p>
    <!-- Kept mounted (just hidden) so the editor survives switching to a binary file. -->
    <div
      ref="host"
      class="absolute inset-0"
      :class="error || diff?.binary || diff?.tooLarge ? 'invisible' : ''"
    />
  </div>
</template>
