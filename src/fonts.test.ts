import { describe, expect, it } from "vitest";
import { fontStatus, groupFonts } from "./fonts";

const installed = [
  { name: "Arial", monospace: false },
  { name: "Cascadia Mono", monospace: true },
  { name: "Dank Mono", monospace: false },
  { name: "Consolas", monospace: true },
];

describe("terminal fonts", () => {
  it("groups monospaced fonts apart from the rest, keeping their order", () => {
    expect(groupFonts(installed)).toEqual({
      monospace: ["Cascadia Mono", "Consolas"],
      other: ["Arial", "Dank Mono"],
    });
  });

  it("says whether the chosen font is installed and monospaced", () => {
    expect(fontStatus("Consolas", installed)).toBe("ok");
    expect(fontStatus(" cascadia mono ", installed)).toBe("ok");
    expect(fontStatus("Dank Mono", installed)).toBe("proportional");
    expect(fontStatus("Fira Code", installed)).toBe("missing");
    expect(fontStatus("Fira Code", null)).toBe("unknown");
  });
});
