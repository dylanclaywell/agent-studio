<script setup lang="ts">
// A drag handle on one edge of a resizable panel. It sits between the panel and its
// neighbour as a zero-width flex item, so it adds no space. Drag to resize, double-click
// to reset, or focus it and use the arrow keys.
import { ref } from "vue";
import { clampWidth, type PanelWidthSpec } from "../panelWidth";

const props = defineProps<{
  spec: PanelWidthSpec;
  /** Which side of the handle the panel is on: a panel on the right grows when dragged left. */
  panel: "left" | "right";
}>();
const width = defineModel<number>({ required: true });
const emit = defineEmits<{ commit: [] }>();

const handle = ref<HTMLDivElement | null>(null);
let startX = 0;
let startWidth = 0;
let dragging = false;

/** The panel's rendered width, which a max-width can hold below the saved one. */
function panelElement(): HTMLElement | null {
  const el = handle.value?.parentElement;
  return (props.panel === "right" ? el?.nextElementSibling : el?.previousElementSibling) as HTMLElement | null;
}

function onPointerDown(e: PointerEvent) {
  if (e.button !== 0) return;
  e.preventDefault();
  dragging = true;
  startX = e.clientX;
  startWidth = panelElement()?.getBoundingClientRect().width ?? width.value;
  handle.value!.setPointerCapture(e.pointerId);
  document.body.classList.add("panel-resizing");
}

function onPointerMove(e: PointerEvent) {
  if (!dragging) return;
  const dx = e.clientX - startX;
  width.value = clampWidth(props.panel === "right" ? startWidth - dx : startWidth + dx, props.spec);
}

function onPointerUp(e: PointerEvent) {
  if (!dragging) return;
  dragging = false;
  handle.value!.releasePointerCapture(e.pointerId);
  document.body.classList.remove("panel-resizing");
  // Keep what's showing: dragging past the room there is doesn't save a width it can't show.
  const shown = panelElement()?.getBoundingClientRect().width;
  if (shown) width.value = clampWidth(shown, props.spec);
  emit("commit");
}

function reset() {
  width.value = props.spec.default;
  emit("commit");
}

function onKey(e: KeyboardEvent) {
  const step = e.shiftKey ? 64 : 16;
  const grow = props.panel === "right" ? "ArrowLeft" : "ArrowRight";
  const shrink = props.panel === "right" ? "ArrowRight" : "ArrowLeft";
  if (e.key !== grow && e.key !== shrink) return;
  e.preventDefault();
  width.value = clampWidth(width.value + (e.key === grow ? step : -step), props.spec);
  emit("commit");
}
</script>

<template>
  <div class="relative w-0 shrink-0">
    <div
      ref="handle"
      role="separator"
      aria-orientation="vertical"
      :aria-valuenow="width"
      :aria-valuemin="spec.min"
      :aria-valuemax="spec.max"
      tabindex="0"
      title="Drag to resize · double-click to reset"
      class="absolute inset-y-0 -left-1 z-10 w-2 cursor-col-resize hover:bg-accent/40 focus-visible:bg-accent/40 focus-visible:outline-none"
      @pointerdown="onPointerDown"
      @pointermove="onPointerMove"
      @pointerup="onPointerUp"
      @pointercancel="onPointerUp"
      @dblclick="reset"
      @keydown="onKey"
    />
  </div>
</template>
