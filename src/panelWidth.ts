// Widths of the panels the user can drag to resize, in CSS pixels, remembered across
// restarts in the webview's storage (like the sidebar's collapsed state). A missing, old
// or corrupt value falls back to the panel's default.

import { ref, type Ref } from "vue";

export interface PanelWidthSpec {
  /** Storage key, unique per panel. */
  key: string;
  default: number;
  min: number;
  max: number;
}

export function clampWidth(width: number, spec: PanelWidthSpec): number {
  if (!Number.isFinite(width)) return spec.default;
  return Math.round(Math.min(spec.max, Math.max(spec.min, width)));
}

export function savedPanelWidth(
  spec: PanelWidthSpec,
  storage: Pick<Storage, "getItem"> | undefined = globalThis.localStorage,
): number {
  try {
    const raw = storage?.getItem(spec.key);
    return raw == null || raw === "" ? spec.default : clampWidth(Number(raw), spec);
  } catch {
    return spec.default;
  }
}

export function savePanelWidth(
  spec: PanelWidthSpec,
  width: number,
  storage: Pick<Storage, "setItem"> | undefined = globalThis.localStorage,
) {
  try {
    storage?.setItem(spec.key, String(clampWidth(width, spec)));
  } catch {
    // Not remembered; it starts at its default next time.
  }
}

/** A panel's width as a ref, starting from the saved value; `save` remembers it. */
export function usePanelWidth(spec: PanelWidthSpec): { width: Ref<number>; save: () => void } {
  const width = ref(savedPanelWidth(spec));
  return { width, save: () => savePanelWidth(spec, width.value) };
}

export const PANEL_WIDTHS = {
  // The agent's side pane, plan or info. Its key is the plan's from before they shared one.
  side: { key: "agent-studio.width.plan", default: 560, min: 280, max: 1600 },
  backlogDetail: { key: "agent-studio.width.backlogDetail", default: 480, min: 280, max: 1200 },
  reviewFiles: { key: "agent-studio.width.reviewFiles", default: 288, min: 160, max: 800 },
  sidebar: { key: "agent-studio.width.sidebar", default: 256, min: 180, max: 600 },
  // A height: the Run panel below the agent's terminal.
  runPanel: { key: "agent-studio.height.runPanel", default: 288, min: 120, max: 1400 },
} as const satisfies Record<string, PanelWidthSpec>;
