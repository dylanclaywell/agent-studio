<script setup lang="ts">
// A read-only, inline diff of two texts, for comparing an edited planning skill with the
// app's default. Loads Monaco on first use, as the review's diff does.
import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import type * as Monaco from "monaco-editor";
import { loadMonaco } from "../monacoLoader";
import { accentColors, isDark } from "../settings";

const props = defineProps<{ original: string; modified: string; language?: string }>();

const host = ref<HTMLElement | null>(null);
let monaco: typeof Monaco | null = null;
let editor: Monaco.editor.IStandaloneDiffEditor | null = null;
let models: Monaco.editor.ITextModel[] = [];
let defineThemes: ((accent: string) => void) | null = null;

const theme = () => (isDark.value ? "studio-dark" : "studio-light");
watch([isDark, accentColors], () => {
  defineThemes?.(accentColors.value.base);
  monaco?.editor.setTheme(theme());
});

function show() {
  if (!monaco || !editor) return;
  const next = [
    monaco.editor.createModel(props.original, props.language ?? "markdown"),
    monaco.editor.createModel(props.modified, props.language ?? "markdown"),
  ];
  editor.setModel({ original: next[0], modified: next[1] });
  models.forEach((m) => m.dispose());
  models = next;
}

onMounted(async () => {
  const loaded = await loadMonaco();
  if (!host.value) return;
  monaco = loaded.monaco;
  defineThemes = loaded.defineStudioThemes;
  defineThemes(accentColors.value.base);
  editor = monaco.editor.createDiffEditor(host.value, {
    readOnly: true,
    originalEditable: false,
    automaticLayout: true,
    renderSideBySide: false,
    renderMarginRevertIcon: false,
    renderGutterMenu: false,
    scrollBeyondLastLine: false,
    minimap: { enabled: false },
    wordWrap: "on",
    theme: theme(),
  });
  show();
});

watch(() => [props.original, props.modified], show);

onBeforeUnmount(() => {
  editor?.dispose();
  models.forEach((m) => m.dispose());
});
</script>

<template>
  <div ref="host" class="h-full min-h-0 w-full" />
</template>
