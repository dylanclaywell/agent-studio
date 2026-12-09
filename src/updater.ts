// The app's one update checker, shared by the update card and Settings.
import { check } from "@tauri-apps/plugin-updater";
import { errorMessage } from "./api";
import { createUpdateChecker } from "./updates";

export const updater = createUpdateChecker(() => check(), errorMessage);
