import { describe, expect, it } from "vitest";
import { DEFAULT_SETTINGS, loadSettings, resolveDark, saveSettings } from "./settings";

function memoryStorage(initial?: string) {
  const store = new Map<string, string>();
  if (initial !== undefined) store.set("agent-studio.settings", initial);
  return {
    getItem: (k: string) => store.get(k) ?? null,
    setItem: (k: string, v: string) => void store.set(k, v),
  };
}

describe("settings", () => {
  it("start from the defaults when nothing is saved", () => {
    expect(loadSettings(memoryStorage())).toEqual(DEFAULT_SETTINGS);
    expect(loadSettings(undefined)).toEqual(DEFAULT_SETTINGS);
  });

  it("are remembered", () => {
    const storage = memoryStorage();
    saveSettings({ theme: "dark" }, storage);
    expect(loadSettings(storage)).toEqual({ theme: "dark" });
  });

  it("fall back to the default for a corrupt or unknown value", () => {
    expect(loadSettings(memoryStorage("not json"))).toEqual(DEFAULT_SETTINGS);
    expect(loadSettings(memoryStorage('"dark"'))).toEqual(DEFAULT_SETTINGS);
    expect(loadSettings(memoryStorage('{"theme":"sepia"}'))).toEqual(DEFAULT_SETTINGS);
    const blocked = {
      getItem: () => {
        throw new Error("blocked");
      },
    };
    expect(loadSettings(blocked)).toEqual(DEFAULT_SETTINGS);
  });

  it("show dark when chosen, or when following a dark system", () => {
    expect(resolveDark("dark", false)).toBe(true);
    expect(resolveDark("light", true)).toBe(false);
    expect(resolveDark("system", true)).toBe(true);
    expect(resolveDark("system", false)).toBe(false);
  });
});
