// The Info panel: what the running agent loaded (from its init event) and the settings
// files that apply to the session (design doc §5.6). Pure helpers, tested without the app.

import type { SystemInit } from "./chat/events";
import type { SettingsKind } from "./types";

/** Names from a raw init list: plain strings, or objects with a string `name`. */
export function names(list: unknown[] | undefined): string[] {
  const out: string[] = [];
  for (const entry of list ?? []) {
    if (typeof entry === "string") out.push(entry);
    else if (entry && typeof entry === "object") {
      const name = (entry as { name?: unknown }).name;
      if (typeof name === "string") out.push(name);
    }
  }
  return out;
}

export interface McpServer {
  name: string;
  /** e.g. "connected", "failed", "needs-auth"; null if the CLI didn't say. */
  status: string | null;
}

export function mcpServers(list: unknown[] | undefined): McpServer[] {
  const out: McpServer[] = [];
  for (const entry of list ?? []) {
    if (typeof entry === "string") out.push({ name: entry, status: null });
    else if (entry && typeof entry === "object") {
      const { name, status } = entry as { name?: unknown; status?: unknown };
      if (typeof name === "string") {
        out.push({ name, status: typeof status === "string" ? status : null });
      }
    }
  }
  return out;
}

/** A server that isn't working; shown so it can be fixed (usually in the terminal). */
export function mcpProblem(server: McpServer): boolean {
  return server.status !== null && server.status !== "connected";
}

export interface InfoSection {
  title: string;
  items: string[];
}

/** The lists the Info panel shows, in order; empty lists are kept so "none" can show. */
export function infoSections(init: SystemInit | null): InfoSection[] {
  if (!init) return [];
  return [
    { title: "Skills", items: names(init.skills) },
    { title: "Agents", items: names(init.agents) },
    { title: "Slash commands", items: names(init.slashCommands) },
    { title: "Plugins", items: names(init.plugins) },
    { title: "Tools", items: init.tools ?? [] },
  ];
}

export const SETTINGS_LABELS: Record<SettingsKind, string> = {
  user: "User settings",
  project: "Project settings",
  local: "Local settings",
  mcp: "MCP servers (.mcp.json)",
};

/**
 * Whether "Restart to apply" can stop the agent now: a process is running and idle (no
 * turn in progress). The next message starts it again with the new settings.
 */
export function canRestart(chat: { alive: boolean; pendingTurns: number }): boolean {
  return chat.alive && chat.pendingTurns === 0;
}
