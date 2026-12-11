import { describe, expect, it } from "vitest";
import { externalLink, progressLine, progressPercent, renderMarkdown } from "./plan";

describe("rendering", () => {
  it("renders markdown but shows raw HTML as text", () => {
    const html = renderMarkdown("# Plan\n\n- [ ] Slice 1\n\n<script>alert(1)</script>\n<img src=x onerror=alert(1)>");
    expect(html).toContain("<h1>Plan</h1>");
    expect(html).toContain("<li>");
    expect(html).not.toContain("<script>");
    expect(html).not.toContain("<img");
    expect(html).toContain("&lt;script&gt;");
  });

  it("doesn't link to javascript: URLs", () => {
    const html = renderMarkdown("[click](javascript:alert(1)) and https://example.com");
    expect(html).not.toContain('href="javascript:');
    expect(html).toContain('href="https://example.com"');
  });

  it("opens only web and mail links externally", () => {
    expect(externalLink("https://example.com/x")).toBe("https://example.com/x");
    expect(externalLink("mailto:someone@example.com")).toBe("mailto:someone@example.com");
    expect(externalLink("file:///C:/secret")).toBeNull();
    expect(externalLink("#section")).toBeNull();
    expect(externalLink(null)).toBeNull();
  });
});

describe("progressLine", () => {
  it("names the current slice and its place", () => {
    expect(progressLine({ total: 5, done: 2, current: { number: 3, title: "Lexical search on the same filter" } })).toBe(
      "Slice 3 of 5 · Lexical search on the same filter",
    );
  });

  it("leaves out an empty title", () => {
    expect(progressLine({ total: 2, done: 0, current: { number: 1, title: "" } })).toBe("Slice 1 of 2");
  });

  it("says when every slice is done", () => {
    expect(progressLine({ total: 4, done: 4, current: null })).toBe("All 4 slices done");
    expect(progressLine({ total: 1, done: 1, current: null })).toBe("The one slice is done");
  });
});

describe("progressPercent", () => {
  it("fills by the share of slices checked, out of order or not", () => {
    expect(progressPercent({ total: 5, done: 2, current: { number: 3, title: "x" } })).toBe(40);
    expect(progressPercent({ total: 3, done: 1, current: { number: 1, title: "x" } })).toBe(33);
    expect(progressPercent({ total: 4, done: 4, current: null })).toBe(100);
  });
});
