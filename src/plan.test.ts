import { describe, expect, it } from "vitest";
import { externalLink, renderMarkdown } from "./plan";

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
