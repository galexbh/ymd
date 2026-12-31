// Says what became of the files that somebody chose to add to the catalog.
import type { TFunction } from "i18next";
import type { FilesAdded, RefusedFile } from "../../ipc/types";
import { useToasts } from "../../ui";
import { listed } from "../karaoke/rooms/words";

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

/** The notice of what was refused the last time, if it is still there. */
let told: number | null = null;

export function tellAdded(t: TFunction, { items, already, refused }: FilesAdded): void {
  const { push, dismiss } = useToasts.getState();
  if (told !== null) dismiss(told);
  told = null;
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
    told = push({
      tone: "warning",
      title: t("catalog.add.refused", { count: refused.length }),
      body: reasons(t, refused),
      timeout: 0,
    });
  }
}
