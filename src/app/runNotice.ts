// What the work on a catalog entry has to say when it ends or needs an answer. In the window, a
// toast: always with what is finished, and only away from the Catálogo when something is pending,
// because there the row itself says it. In the background, a system notification under the same
// rules as the downloads (`jobNotice.ts`).
import i18n from "../i18n";
import { useNav } from "../store/nav";
import { useSettings } from "../store/settings";
import { useToasts, type NoticeAction, type NoticeTone } from "../ui";
import { windowFocused } from "./jobNotice";
import { notifySystem } from "./updateNotice";

export interface RunNotice {
  tone: NoticeTone;
  title: string;
  body: string;
}

export const onCatalog = () => useNav.getState().route === "catalog";

/** `open` is what can be done with a finished one. What is pending is told where its row is on
 * show: the Catálogo and, for a song, Karaoke. */
export function tellRun(
  notice: RunNotice,
  stage: string,
  open: NoticeAction[],
  route: "catalog" | "karaoke" = "catalog",
) {
  if (stage === "done" || !(onCatalog() || useNav.getState().route === route)) {
    const look = {
      label: i18n.t(route === "karaoke" ? "addons.karaoke.use" : "toast.openCatalog"),
      onClick: () => useNav.getState().navigate(route),
    };
    useToasts.getState().push({
      ...notice,
      // A question waits for its answer.
      timeout: stage === "conflict" ? 0 : undefined,
      actions: stage === "done" ? open : [look],
    });
  }
  if (!windowFocused() && (useSettings.getState().settings?.notifyDownloads ?? true)) {
    void notifySystem(notice.title, notice.body).catch(() => {});
  }
}
