import { describe, expect, it } from "vitest";
import { saveSidebarCollapsed, savedSidebarCollapsed } from "./sidebar";

describe("sidebar state", () => {
  it("is remembered, and starts expanded when unknown or unreadable", () => {
    const store = new Map<string, string>();
    const storage = {
      getItem: (k: string) => store.get(k) ?? null,
      setItem: (k: string, v: string) => void store.set(k, v),
    };
    expect(savedSidebarCollapsed(storage)).toBe(false);
    saveSidebarCollapsed(true, storage);
    expect(savedSidebarCollapsed(storage)).toBe(true);
    saveSidebarCollapsed(false, storage);
    expect(savedSidebarCollapsed(storage)).toBe(false);
    const blocked = {
      getItem: () => {
        throw new Error("blocked");
      },
    };
    expect(savedSidebarCollapsed(blocked)).toBe(false);
  });
});
