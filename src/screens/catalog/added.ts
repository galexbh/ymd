// Adds files of the person to the catalog, chosen or dropped, and says what became of them.
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { toCommandError } from "../../ipc/commands";
import type { FilesAdded, RefusedFile } from "../../ipc/types";
import { useHistory } from "../../store/history";
import { useToasts } from "../../ui";
import { listed } from "../karaoke/rooms/words";
import { useErrorFixes } from "../shared/errorFixes";

/** Of the files that are refused for the same reason, how many are named. */
const NAMED = 5;

/** The reasons with a sentence of their own. */
const WHY = [
  "not_media",
  "file_damaged",
  "file_in_cloud",
  "file_changed",
  "permission_denied",
  "too_many_files",
  "disk_unreachable",
] as const;

/** Each reason once, with the names of its files. */
function reasons(t: TFunction, refused: RefusedFile[]): string {
  const files = new Map<(typeof WHY)[number] | "unknown", string[]>();
  for (const { name, error } of refused) {
    const why = WHY.find((code) => code === error.code) ?? "unknown";
    files.set(why, [...(files.get(why) ?? []), name]);
  }
  const sentences = [...files].map(([why, all]) => {
    const names = all.slice(0, NAMED);
    const more = all.length - names.length;
    if (more > 0) names.push(t("catalog.add.more", { count: more }));
    return t(`catalog.add.why.${why}`, { count: all.length, names: listed(names) });
  });
  return sentences.join(" ");
}

/** The notices of what was refused, until other files are added. */
let told: number[] = [];

/** `before`: what was told when they began to be added. */
function tellAdded(t: TFunction, { items, already, refused }: FilesAdded, before: number[]): void {
  const { push, dismiss } = useToasts.getState();
  before.forEach(dismiss);
  told = told.filter((id) => !before.includes(id));
  if (items.length > 0) {
    push({ tone: "success", title: t("catalog.add.added", { count: items.length }) });
  }
  if (already.length > 0) {
    push({
      tone: "info",
      title: t("catalog.add.already", { count: already.length }),
      body: already.length === 1 ? already[0].title : undefined,
    });
  }
  if (refused.length > 0) {
    // It has names to be read, and nowhere else says them.
    const id = push({
      tone: "warning",
      title: t("catalog.add.refused", { count: refused.length }),
      body: reasons(t, refused),
      timeout: 0,
    });
    told = [...told, id];
  }
}

/** Adds the files that `ask` brings, and tells how it went. */
export function useAddFiles() {
  const { t } = useTranslation();
  const fixes = useErrorFixes();
  return async (ask: () => Promise<FilesAdded | null>) => {
    // Others can be added meanwhile, and what is told of them is as new as this.
    const before = told;
    try {
      const added = await useHistory.getState().addFiles(ask);
      if (added) tellAdded(t, added, before);
    } catch (e) {
      const { code, detail } = toCommandError(e);
      const isMissing = code === "ffmpeg_missing";
      useToasts.getState().push({
        tone: "error",
        title: t(isMissing ? "error.ffmpeg_missing.title" : "catalog.add.failed"),
        body: isMissing ? t("error.ffmpeg_missing.action") : detail,
        actions: isMissing ? fixes(code) : undefined,
      });
    }
  };
}
