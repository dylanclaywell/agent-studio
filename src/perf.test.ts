import { afterEach, describe, expect, it, vi } from "vitest";
import { now, span } from "./perf";

afterEach(() => {
  performance.clearMeasures();
  vi.restoreAllMocks();
});

describe("timing spans", () => {
  it("records a span from its start until now, and returns now", () => {
    const start = now();
    const end = span("diff:fetch", start);
    const [m] = performance.getEntriesByName("diff:fetch", "measure");
    expect(m.startTime).toBe(start);
    expect(m.startTime + m.duration).toBe(end);
  });

  it("never throws when User Timing does", () => {
    vi.spyOn(performance, "measure").mockImplementation(() => {
      throw new Error("unsupported");
    });
    expect(() => span("diff:fetch", now())).not.toThrow();
  });
});
