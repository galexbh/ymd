// ymd's own version and its updates, which Tauri's updater looks for, checks and installs.
export { getVersion } from "@tauri-apps/api/app";
export { relaunch } from "@tauri-apps/plugin-process";
export { check, type Update } from "@tauri-apps/plugin-updater";
