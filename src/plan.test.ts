import { describe, expect, it } from "vitest";
import { externalLink, isSpecPath, renderMarkdown, specWriteCount } from "./plan";
import { applyEvent, emptyChat } from "./chat/chat";
import type { SessionEvent, StreamEvent } from "./chat/events";

describe("spec paths", () => {
  it("recognizes markdown files directly in .claude/specs", () => {
    expect(isSpecPath("C:\\w\\feature\\.claude\\specs\\retry-sync.md")).toBe(true);
    expect(isSpecPath("/w/feature/.claude/specs/PLAN.MD")).toBe(true);
    expect(isSpecPath(".claude/specs/a.markdown")).toBe(true);
    expect(isSpecPath("/w/.claude/specs/nested/a.md")).toBe(false);
    expect(isSpecPath("/w/.claude/specs/a.txt")).toBe(false);
    expect(isSpecPath("/w/docs/specs/a.md")).toBe(false);
    expect(isSpecPath(undefined)).toBe(false);
  });

  it("counts finished writes to specs", () => {
    const chat = emptyChat();
    const stream = (event: StreamEvent): SessionEvent => ({
      name: "session-stream",
      sessionId: "s",
      event: { type: "stream", parentToolUseId: null, event },
    });
    const tool = (index: number, id: string, name: string, input: object) => {
      applyEvent(chat, stream({ type: "toolUseStart", index, id, name }));
      applyEvent(chat, stream({ type: "inputJsonDelta", index, partialJson: JSON.stringify(input) }));
      applyEvent(chat, stream({ type: "blockStop", index }));
    };
    const finish = (id: string) =>
      applyEvent(chat, {
        name: "session-stream",
        sessionId: "s",
        event: {
          type: "user",
          parentToolUseId: null,
          content: [{ type: "toolResult", toolUseId: id, content: "ok", isError: false }],
        },
      });

    expect(specWriteCount(undefined)).toBe(0);
    tool(0, "t1", "Write", { file_path: "C:\\w\\.claude\\specs\\plan.md", content: "# Plan" });
    expect(specWriteCount(chat)).toBe(0); // still running
    finish("t1");
    expect(specWriteCount(chat)).toBe(1);
    tool(1, "t2", "Edit", { file_path: "C:\\w\\.claude\\specs\\plan.md" });
    tool(2, "t3", "Write", { file_path: "C:\\w\\src\\main.rs" });
    tool(3, "t4", "Read", { file_path: "C:\\w\\.claude\\specs\\plan.md" });
    ["t2", "t3", "t4"].forEach(finish);
    expect(specWriteCount(chat)).toBe(2);
  });
});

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
