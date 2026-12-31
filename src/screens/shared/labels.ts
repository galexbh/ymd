// Display names for presets and tools, shared by every screen.
import type { TFunction } from "i18next";
import type { DepId, HistoryItem, Preset } from "../../ipc/types";
import { isAddon, type AddonId } from "../../store/deps";
import { isBuiltinId } from "../../store/settings";

type BuiltinId = "best" | "mp4-1080" | "mp4-720" | "mp3-320" | "m4a" | "audio-original";

/** Builtin presets carry translated names; custom ones keep the user's name. */
export function presetName(t: TFunction, p: Pick<Preset, "id" | "name">): string {
  return isBuiltinId(p.id) ? t(`presets.builtin.${p.id as BuiltinId}`) : p.name;
}

/** The preset of a download. The bot of Telegram asks for other formats of a video with ids of its
 * own (`settings.rs`): `other-` before the one of a preset, or `fit-` before a height. */
export function presetOf(
  presets: Preset[] | undefined,
  id: string,
): Pick<Preset, "id" | "name"> | undefined {
  const height = /^fit-(\d+)$/.exec(id)?.[1];
  if (height) return { id, name: `MP4 ${height}p` };
  return presets?.find((p) => p.id === ownId(id));
}

const ownId = (id: string) => id.replace(/^other-/, "");

/** A history row's preset: builtins translated by id, custom presets and old rows by the
 * name stored when the file was archived. ymd made none of the files without a link. */
export function historyPresetName(
  t: TFunction,
  item: Pick<HistoryItem, "url" | "presetId" | "presetName">,
): string {
  if (item.url === null) return t("catalog.own");
  return presetName(t, { id: ownId(item.presetId ?? ""), name: item.presetName });
}

/** Short format code for a ledger cell: "MP4 · 1080p", "MP3 · 320K". */
export function formatCode(t: TFunction, p: Preset | undefined): string {
  if (!p) return "—";
  if (p.kind === "audio") {
    if (p.audio.format === "best") return t("presets.code.audioOriginal");
    const q = /k$/i.test(p.audio.quality) ? ` · ${p.audio.quality.toUpperCase()}` : "";
    return `${p.audio.format.toUpperCase()}${q}`;
  }
  const c = p.video.container === "any" ? t("presets.code.auto") : p.video.container.toUpperCase();
  const h = p.video.maxHeight ? `${p.video.maxHeight}p` : t("presets.code.max");
  return `${c} · ${h}`;
}

const DEP_NAMES: Record<Exclude<DepId, AddonId>, string> = {
  ytdlp: "yt-dlp",
  ffmpeg: "ffmpeg",
  node: "Node.js",
  aria2c: "aria2c",
  atomicparsley: "AtomicParsley",
};

/** Name of a tool. Those of Add-ons are ymd's own, so their names are translated. */
export const depName = (t: TFunction, id: DepId): string =>
  isAddon(id) ? t(`deps.${id}.name`) : DEP_NAMES[id];

/** A limit of Telegram, in the round numbers it gives them in: "50 MB", "2 GB". */
export const limitSize = (bytes: number) =>
  bytes < 1e9 ? `${Math.floor(bytes / 1e6)} MB` : `${Math.floor(bytes / 1e9)} GB`;

export const JS_RUNTIME_NAMES = {
  deno: "Deno",
  node: "Node.js",
  bun: "Bun",
  quickjs: "QuickJS",
} as const;
