// The user's appearance settings, remembered across restarts in the webview's storage
// (like the sidebar's state). Each field is checked on load, so a missing, old or corrupt
// value falls back to its default instead of breaking the app.

import { computed, reactive, ref, watch } from "vue";

export type ThemeMode = "system" | "light" | "dark";
export const THEME_MODES: readonly ThemeMode[] = ["system", "light", "dark"];

/**
 * The accent colours to choose from: `base` for buttons and selection, `strong` for their
 * hover. Each is dark enough for white text on it (see settings.test.ts). Orange is the
 * app icon's.
 */
export const ACCENTS = {
  orange: { label: "Orange", base: "#e2581f", strong: "#c94a15" },
  teal: { label: "Teal", base: "#13807f", strong: "#0f6b6a" },
  blue: { label: "Blue", base: "#2b6cd4", strong: "#2259b3" },
  violet: { label: "Violet", base: "#7c4ddb", strong: "#6a3cc7" },
  rose: { label: "Rose", base: "#d63864", strong: "#b92b53" },
  green: { label: "Green", base: "#2f8a46", strong: "#26743a" },
} as const;
export type Accent = keyof typeof ACCENTS;

export interface Settings {
  theme: ThemeMode;
  accent: Accent;
}

export const DEFAULT_SETTINGS: Readonly<Settings> = { theme: "system", accent: "orange" };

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
    accent: Object.prototype.hasOwnProperty.call(ACCENTS, saved.accent as string)
      ? (saved.accent as Accent)
      : DEFAULT_SETTINGS.accent,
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

/** The chosen accent's colours. */
export const accentColors = computed(() => ACCENTS[settings.accent]);

/**
 * Applies the settings to the page and keeps them applied: the `dark` class Tailwind's
 * dark variant keys on (see style.css), the native color scheme for scrollbars and form
 * controls, and the accent, which overrides style.css's accent variables. Called once, before the app mounts, so it doesn't flash the wrong mode.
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
  watch(
    accentColors,
    ({ base, strong }) => {
      document.documentElement.style.setProperty("--color-accent", base);
      document.documentElement.style.setProperty("--color-accent-strong", strong);
    },
    { immediate: true },
  );
  watch(settings, () => saveSettings(settings), { deep: true });
}
