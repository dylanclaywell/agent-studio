// The user's appearance settings, remembered across restarts in the webview's storage
// (like the sidebar's state). Each field is checked on load, so a missing, old or corrupt
// value falls back to its default instead of breaking the app.

import { computed, reactive, ref, watch } from "vue";

export type ThemeMode = "system" | "light" | "dark";
export const THEME_MODES: readonly ThemeMode[] = ["system", "light", "dark"];

export interface Settings {
  theme: ThemeMode;
}

export const DEFAULT_SETTINGS: Readonly<Settings> = { theme: "system" };

const KEY = "agent-studio.settings";

export function loadSettings(
  storage: Pick<Storage, "getItem"> | undefined = globalThis.localStorage,
): Settings {
  let saved: Record<string, unknown> = {};
  try {
    const parsed: unknown = JSON.parse(storage?.getItem(KEY) ?? "{}");
    if (parsed && typeof parsed === "object") saved = parsed as Record<string, unknown>;
  } catch {
    // Unreadable: the defaults.
  }
  return {
    theme: THEME_MODES.includes(saved.theme as ThemeMode)
      ? (saved.theme as ThemeMode)
      : DEFAULT_SETTINGS.theme,
  };
}

export function saveSettings(
  settings: Settings,
  storage: Pick<Storage, "setItem"> | undefined = globalThis.localStorage,
) {
  try {
    storage?.setItem(KEY, JSON.stringify(settings));
  } catch {
    // Not remembered; the defaults apply next time.
  }
}

/** Whether the app shows dark, given the chosen mode and what Windows asks for. */
export function resolveDark(mode: ThemeMode, systemDark: boolean): boolean {
  return mode === "system" ? systemDark : mode === "dark";
}

/** The live settings. Changing a field saves it and applies it. */
export const settings = reactive(loadSettings());

const systemQuery = globalThis.matchMedia?.("(prefers-color-scheme: dark)");
const systemDark = ref(systemQuery?.matches ?? false);

/** Whether the app is showing dark right now. */
export const isDark = computed(() => resolveDark(settings.theme, systemDark.value));

/**
 * Applies the settings to the page and keeps them applied: the `dark` class Tailwind's
 * dark variant keys on (see style.css), and the native color scheme for scrollbars and
 * form controls. Called once, before the app mounts, so it doesn't flash the wrong mode.
 */
export function startSettings() {
  systemQuery?.addEventListener("change", (e) => (systemDark.value = e.matches));
  watch(
    isDark,
    (dark) => {
      document.documentElement.classList.toggle("dark", dark);
      document.documentElement.style.colorScheme = dark ? "dark" : "light";
    },
    { immediate: true },
  );
  watch(settings, () => saveSettings(settings), { deep: true });
}
