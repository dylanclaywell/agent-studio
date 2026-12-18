<script setup lang="ts">
// A header button that opens a menu: the terminal's "Open", the "More" that takes the
// buttons a narrow header has no room for, and the chevron beside Run. Closes on choosing, Esc or a click anywhere else.
import { onUnmounted, ref, watch, type Component } from "vue";
import { Check, ChevronDown, Circle, CircleDot } from "@lucide/vue";

export interface HeaderMenuItem {
  label: string;
  title: string;
  icon: Component;
  /** Set for something that is on or off: the menu marks it when on. */
  checked?: boolean;
  /** A word after the label, such as "default", that marks it without suggesting that
   *  choosing it turns something on. */
  note?: string;
  run: () => void;
}

/** Items of which at most one is on, shown together under a heading as radio items. */
export interface HeaderMenuChoice {
  label: string;
  items: HeaderMenuItem[];
  /** Such as when to hide it, for one whose buttons stay in the header longer. */
  class?: string;
}

defineProps<{
  label: string;
  title: string;
  icon: Component;
  items: HeaderMenuItem[];
  /** Shown above the items. */
  choices?: HeaderMenuChoice[];
  /** A heading over the items, for a menu that also has choices. */
  itemsLabel?: string;
  /** Classes for the label, such as when to hide it. */
  labelClass?: string;
  /** Shows only the icon, without the label or the chevron. */
  iconOnly?: boolean;
  /** Only a chevron, joined to the button on its left as the second half of a split
   *  button; the label is for screen readers. */
  split?: boolean;
  /** Something inside the menu to notice, shown on the button. */
  badge?: { text: string; title: string; class?: string };
}>();

const open = ref(false);
const root = ref<HTMLElement | null>(null);

function onPointerDown(e: PointerEvent) {
  if (!root.value?.contains(e.target as Node)) open.value = false;
}
function onKeyDown(e: KeyboardEvent) {
  if (e.key === "Escape") open.value = false;
}
function listen(on: boolean) {
  if (on) {
    document.addEventListener("pointerdown", onPointerDown, true);
    document.addEventListener("keydown", onKeyDown, true);
  } else {
    document.removeEventListener("pointerdown", onPointerDown, true);
    document.removeEventListener("keydown", onKeyDown, true);
  }
}
watch(open, listen);
// The watcher is already stopped by the time this runs.
onUnmounted(() => listen(false));

function choose(item: HeaderMenuItem) {
  open.value = false;
  item.run();
}
</script>

<template>
  <div ref="root" class="relative shrink-0">
    <button
      v-if="split"
      class="btn btn-outline -ml-px [--btn-h:24px] [--btn-px:4px] [--btn-radius:0_var(--radius-chip)_var(--radius-chip)_0]"
      :class="open && '[--btn-bg:var(--color-selected)]'"
      :title="title"
      aria-haspopup="menu"
      :aria-expanded="open"
      @click="open = !open"
    >
      <span class="sr-only">{{ label }}</span>
      <ChevronDown class="size-3" />
    </button>
    <button
      v-else
      class="btn btn-sm btn-outline"
      :class="open && '[--btn-bg:var(--color-selected)]'"
      :title="title"
      aria-haspopup="menu"
      :aria-expanded="open"
      @click="open = !open"
    >
      <component :is="icon" class="size-3.5" />
      <span :class="iconOnly ? 'sr-only' : labelClass">{{ label }}</span>
      <span
        v-if="badge"
        class="rounded-full bg-warn/15 px-1.5 text-[10px] leading-4 text-warn"
        :class="badge.class"
        :title="badge.title"
      >
        {{ badge.text }}
      </span>
      <ChevronDown v-if="!iconOnly" class="size-3" />
    </button>
    <div
      v-if="open"
      role="menu"
      class="absolute right-0 z-20 mt-1 min-w-44 rounded-card border border-line-strong bg-overlay p-1 shadow-pop"
    >
      <div
        v-for="choice in choices"
        :key="choice.label"
        role="group"
        :aria-label="choice.label"
        class="mb-1 border-b border-line pb-1"
        :class="choice.class"
      >
        <p class="px-2.5 py-1 text-[11px] text-fg-3" aria-hidden="true">{{ choice.label }}</p>
        <button
          v-for="item in choice.items"
          :key="item.label"
          role="menuitemradio"
          :aria-checked="item.checked"
          class="flex w-full items-center gap-2 rounded-chip px-2.5 py-1.5 text-left text-xs whitespace-nowrap hover:bg-hover"
          :class="item.checked ? 'font-medium' : ''"
          :title="item.title"
          @click="choose(item)"
        >
          <component :is="item.checked ? CircleDot : Circle" class="size-3.5" :class="item.checked ? '' : 'opacity-40'" />
          {{ item.label }}
        </button>
      </div>
      <p v-if="itemsLabel" class="px-2.5 py-1 text-[11px] text-fg-3" aria-hidden="true">{{ itemsLabel }}</p>
      <button
        v-for="item in items"
        :key="item.label"
        :role="item.checked === undefined ? 'menuitem' : 'menuitemcheckbox'"
        :aria-checked="item.checked"
        class="flex w-full items-center gap-2 rounded-chip px-2.5 py-1.5 text-left text-xs whitespace-nowrap hover:bg-hover"
        :title="item.title"
        @click="choose(item)"
      >
        <component :is="item.icon" class="size-3.5" /> {{ item.label }}
        <span v-if="item.note" class="ml-auto pl-3 text-[11px] text-fg-3">{{ item.note }}</span>
        <Check v-if="item.checked" class="ml-auto size-3.5" />
      </button>
    </div>
  </div>
</template>
