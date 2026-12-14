import { describe, expect, it } from "vitest";
import { dirChanged, inheritedDir, normalizeDir } from "./claudeConfig";

describe("Claude config folder", () => {
  it("is trimmed, and blank means unset", () => {
    expect(normalizeDir("  C:\\Users\\me\\.claude-work ")).toBe("C:\\Users\\me\\.claude-work");
    expect(normalizeDir("   ")).toBeNull();
  });

  it("counts as changed only when the saved value would differ", () => {
    expect(dirChanged(" C:\\a ", "C:\\a")).toBe(false);
    expect(dirChanged("", null)).toBe(false);
    expect(dirChanged("C:\\b", "C:\\a")).toBe(true);
    expect(dirChanged(" ", "C:\\a")).toBe(true);
  });

  it("names what a blank repository folder falls back to", () => {
    expect(inheritedDir("C:\\work")).toBe("the app-wide folder, C:\\work");
    expect(inheritedDir(null)).toContain("Claude Code's default");
  });
});
