// Thin wrappers over the Tauri plugins that ymd uses (dialog, opener, os, clipboard, notifications).
// Every call is guarded so a missing plugin (tests, mock mode) degrades quietly.
import { readText } from "@tauri-apps/plugin-clipboard-manager";
import { open } from "@tauri-apps/plugin-dialog";
import {
  isPermissionGranted,
  requestPermission,
  sendNotification,
} from "@tauri-apps/plugin-notification";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api } from "./commands";
import type { OpenTarget } from "./types";

export type OsPlatform = "windows" | "macos" | "linux" | "other";

/** Ask for a folder; null when the user closes the picker. */
export async function pickFolder(defaultPath?: string | null): Promise<string | null> {
  const picked = await open({
    directory: true,
    multiple: false,
    defaultPath: defaultPath ?? undefined,
  });
  return typeof picked === "string" ? picked : null;
}

/** Open a finished download or one of ymd's folders; the backend knows where it is. */
export async function openItem(target: OpenTarget): Promise<void> {
  await api.openItem(target);
}

/** Open a web page in the default browser. */
export async function openExternal(url: string): Promise<void> {
  await api.openLink(url);
}

export async function showInFolder(path: string): Promise<void> {
  await revealItemInDir(path);
}

/** Same source as `@tauri-apps/plugin-os` `platform()` (injected by the os plugin). */
export function osPlatform(): OsPlatform {
  try {
    const p = (window as { __TAURI_OS_PLUGIN_INTERNALS__?: { platform?: string } })
      .__TAURI_OS_PLUGIN_INTERNALS__?.platform;
    return p === "windows" || p === "macos" || p === "linux" ? p : "other";
  } catch {
    return "other";
  }
}

export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}

/** A notification of the system (asks for permission once). */
export async function notifySystem(title: string, body: string): Promise<void> {
  let granted = await isPermissionGranted();
  if (!granted) granted = (await requestPermission()) === "granted";
  if (granted) sendNotification({ title, body });
}

/** Whether there is a window of Tauri around, with or without somebody that answers. */
export function inTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** True inside the Tauri webview or under the mock backend (both install the IPC bridge). */
export function hasTauriBridge(): boolean {
  return (
    typeof window !== "undefined" &&
    typeof (window as { __TAURI_INTERNALS__?: { invoke?: unknown } }).__TAURI_INTERNALS__
      ?.invoke === "function"
  );
}

/**
 * Text on the system clipboard through the clipboard-manager plugin; null when there is no
 * bridge, no text, or the read fails. The text is returned to the caller and never kept here.
 */
export async function readClipboardText(): Promise<string | null> {
  if (!hasTauriBridge()) return null;
  try {
    const text = await readText();
    return typeof text === "string" ? text : null;
  } catch {
    return null;
  }
}
