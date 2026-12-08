// The Info panel: the settings files that apply to the session (design doc §5.6).

import type { SettingsKind } from "./types";

export const SETTINGS_LABELS: Record<SettingsKind, string> = {
  user: "User settings",
  project: "Project settings",
  local: "Local settings",
  mcp: "MCP servers (.mcp.json)",
};
