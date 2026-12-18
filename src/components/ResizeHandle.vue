<script setup lang="ts">
// A drag handle on one edge of a resizable panel. It sits between the panel and its
// neighbour as a zero-width (or, above a panel, zero-height) flex item, so it adds no
// space. Drag to resize, double-click to reset, or focus it and use the arrow keys.
import { ref } from "vue";
import { clampWidth, type PanelWidthSpec } from "../panelWidth";

const props = defineProps<{
  spec: PanelWidthSpec;
  /** Which side of the handle the panel is on: a panel on the right grows when dragged
   *  left, and one below grows when dragged up (its size is then a height). */
  panel: "left" | "right" | "below";
}>();
const width = defineModel<number>({ required: true });
const emit = defineEmits<{ commit: [] }>();

const handle = ref<HTMLDivElement | null>(null);
let start = 0;
let startWidth = 0;
let dragging = false;
const vertical = props.panel === "below";

/** The panel's rendered width, which a max-width can hold below the saved one. */
function panelElement(): HTMLElement | null {
  const el = handle.value?.parentElement;
  return (props.panel === "left" ? el?.previousElementSibling : el?.nextElementSibling) as HTMLElement | null;
}

function panelSize(): number | undefined {
  const rect = panelElement()?.getBoundingClientRect();
  return vertical ? rect?.height : rect?.width;
}

function position(e: PointerEvent): number {
  return vertical ? e.clientY : e.clientX;
}

function onPointerDown(e: PointerEvent) {
  if (e.button !== 0) return;
  e.preventDefault();
  dragging = true;
  start = position(e);
  startWidth = panelSize() ?? width.value;
  handle.value!.setPointerCapture(e.pointerId);
  document.body.classList.add(vertical ? "panel-resizing-rows" : "panel-resizing");
}

function onPointerMove(e: PointerEvent) {
  if (!dragging) return;
  const d = position(e) - start;
  width.value = clampWidth(props.panel === "left" ? startWidth + d : startWidth - d, props.spec);
}

function onPointerUp(e: PointerEvent) {
  if (!dragging) return;
  dragging = false;
  handle.value!.releasePointerCapture(e.pointerId);
  document.body.classList.remove("panel-resizing", "panel-resizing-rows");
  // Keep what's showing: dragging past the room there is doesn't save a width it can't show.
  const shown = panelSize();
  if (shown) width.value = clampWidth(shown, props.spec);
  emit("commit");
}

function reset() {
  width.value = props.spec.default;
  emit("commit");
}

function onKey(e: KeyboardEvent) {
  const step = e.shiftKey ? 64 : 16;
  const grow = vertical ? "ArrowUp" : props.panel === "right" ? "ArrowLeft" : "ArrowRight";
  const shrink = vertical ? "ArrowDown" : props.panel === "right" ? "ArrowRight" : "ArrowLeft";
  if (e.key !== grow && e.key !== shrink) return;
  e.preventDefault();
  width.value = clampWidth(width.value + (e.key === grow ? step : -step), props.spec);
  emit("commit");
}
</script>

<template>
  <div class="relative shrink-0" :class="vertical ? 'h-0' : 'w-0'">
    <div
      ref="handle"
      role="separator"
      :aria-orientation="vertical ? 'horizontal' : 'vertical'"
      :aria-valuenow="width"
      :aria-valuemin="spec.min"
      :aria-valuemax="spec.max"
      tabindex="0"
      title="Drag to resize · double-click to reset"
      class="group absolute z-10 focus-visible:outline-none"
      :class="vertical ? 'inset-x-0 -top-1 h-2 cursor-row-resize' : 'inset-y-0 -left-1 w-2 cursor-col-resize'"
      @pointerdown="onPointerDown"
      @pointermove="onPointerMove"
      @pointerup="onPointerUp"
      @pointercancel="onPointerUp"
      @dblclick="reset"
      @keydown="onKey"
    >
      <!-- A thin rounded line in the middle of the grab area, shown on hover and focus. -->
      <span
        class="pointer-events-none absolute rounded-full group-hover:bg-accent/60 group-focus-visible:bg-accent/60"
        :class="vertical ? 'inset-x-4 top-[3px] h-0.5' : 'inset-y-4 left-[3px] w-0.5'"
      />
    </div>
  </div>
</template>
