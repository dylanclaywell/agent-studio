<script setup lang="ts">
// A right-click menu at the pointer. Closes on choosing, Esc, a click anywhere else or
// the window losing focus.
import { nextTick, onMounted, onUnmounted, ref, type Component } from "vue";
import { menuPosition } from "../contextMenu";

export interface MenuItem {
  label: string;
  icon?: Component;
  danger?: boolean;
  run: () => void;
}

const props = defineProps<{ x: number; y: number; items: MenuItem[] }>();
const emit = defineEmits<{ close: [] }>();

const root = ref<HTMLElement | null>(null);
const at = ref({ left: props.x, top: props.y });

function close() {
  emit("close");
}
function onPointerDown(e: PointerEvent) {
  if (!root.value?.contains(e.target as Node)) close();
}
function onKeyDown(e: KeyboardEvent) {
  if (e.key === "Escape") close();
}

onMounted(async () => {
  document.addEventListener("pointerdown", onPointerDown, true);
  document.addEventListener("keydown", onKeyDown, true);
  window.addEventListener("blur", close);
  await nextTick();
  const el = root.value;
  if (el) {
    at.value = menuPosition(
      props.x,
      props.y,
      { width: el.offsetWidth, height: el.offsetHeight },
      { width: window.innerWidth, height: window.innerHeight },
    );
    el.querySelector<HTMLElement>("[role=menuitem]")?.focus();
  }
});
onUnmounted(() => {
  document.removeEventListener("pointerdown", onPointerDown, true);
  document.removeEventListener("keydown", onKeyDown, true);
  window.removeEventListener("blur", close);
});

function choose(item: MenuItem) {
  close();
  item.run();
}
</script>

<template>
  <Teleport to="body">
    <div
      ref="root"
      role="menu"
      class="fixed z-50 min-w-40 rounded border border-ink-200 bg-white py-1 shadow-md dark:border-ink-700 dark:bg-ink-900"
      :style="{ left: `${at.left}px`, top: `${at.top}px` }"
      @contextmenu.prevent
    >
      <button
        v-for="item in items"
        :key="item.label"
        role="menuitem"
        class="flex w-full items-center gap-2 px-3 py-1.5 text-left text-sm hover:bg-ink-100 focus:bg-ink-100 focus:outline-none dark:hover:bg-ink-800 dark:focus:bg-ink-800"
        :class="item.danger ? 'text-red-600 dark:text-red-400' : ''"
        @click="choose(item)"
      >
        <component :is="item.icon" v-if="item.icon" class="size-3.5" /> {{ item.label }}
      </button>
    </div>
  </Teleport>
</template>
