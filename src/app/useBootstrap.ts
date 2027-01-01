// App start-up: settings first (theme + language), then live jobs and dependencies.
import { useEffect } from "react";
import i18n from "../i18n";
import type { Job, JobStage } from "../ipc/types";
import { type Toast, useToasts } from "../ui";
import { useAlbums } from "../store/albums";
import { connectDeps } from "../store/deps";
import { connectFullScreen } from "../store/fullScreen";
import { useHistory } from "../store/history";
import { connectJobs, onJobChange } from "../store/jobs";
import { connectBrowserLinks, connectClipboard } from "../store/clipboard";
import { connectKaraoke } from "../store/karaoke";
import { useNav } from "../store/nav";
import { connectRooms } from "../store/rooms";
import { useSettings } from "../store/settings";
import { connectSeparations } from "../store/separations";
import { connectTelegram } from "../store/telegram";
import { connectTranscripts } from "../store/transcripts";
import { connectJobNotice } from "./jobNotice";
import { connectKaraokeNotice } from "./karaokeNotice";
import { showInFolder } from "../ipc/native";
import { connectRoomNotice } from "./roomNotice";
import { connectSeparationNotice } from "./separationNotice";
import { connectTelegramNotice } from "./telegramNotice";
import { connectTranscriptNotice } from "./transcriptNotice";
import { connectTrayNotice } from "./trayNotice";
import { connectAppUpdates } from "./updateNotice";

/** Where a download stops, for good or not. */
const STOPPED: readonly JobStage[] = ["done", "error", "paused", "canceled"];

export function announce(job: Job, prev: Job | undefined) {
  if (!prev || prev.stage === job.stage || !STOPPED.includes(job.stage)) return;
  // the catalog gains rows when something is filed, and a list that did not get to its end may have
  // filed some: only re-query when it is on screen (the catalog refreshes itself on every visit),
  // not once per finished job while in the tray
  if (useNav.getState().route === "catalog" && useHistory.getState().status !== "idle") {
    void useHistory.getState().refresh();
    void useAlbums.getState().load();
  }
  if (job.stage !== "done") return;
  const title = job.title ?? job.url;
  const list = job.playlistCount !== null && job.playlistCount > 1;
  const missing = job.notFiled
    ? i18n.t(`ledger.notFiled.${list ? "list" : "file"}`)
    : job.noAlbum && i18n.t("ledger.noAlbum");
  const how: Pick<Toast, "tone" | "title" | "body"> = missing
    ? { tone: "warning", title: missing, body: title }
    : { tone: "success", title: i18n.t("toast.archived", { title }) };
  useToasts.getState().push({
    ...how,
    actions: job.filepath
      ? [
          {
            label: i18n.t("ledger.action.reveal"),
            onClick: () => void showInFolder(job.filepath!).catch(() => {}),
          },
        ]
      : undefined,
  });
}

export function useBootstrap() {
  useEffect(() => {
    let alive = true;
    const offs: (() => void)[] = [];
    offs.push(onJobChange(announce));
    offs.push(connectClipboard());
    offs.push(connectBrowserLinks());
    void useSettings.getState().load();
    offs.push(connectAppUpdates());
    offs.push(connectTrayNotice());
    offs.push(connectJobNotice());
    offs.push(connectTranscriptNotice(), connectSeparationNotice(), connectTelegramNotice());
    offs.push(connectKaraokeNotice(), connectRoomNotice());
    void Promise.allSettled([
      connectJobs(),
      connectDeps(),
      connectTranscripts(),
      connectSeparations(),
      connectKaraoke(),
      connectRooms(),
      connectTelegram(),
      connectFullScreen(),
    ]).then((results) => {
      for (const r of results) {
        if (r.status === "rejected") {
          console.error("ymd: could not subscribe to backend events", r.reason);
          continue;
        }
        if (alive) offs.push(r.value);
        else r.value();
      }
    });
    return () => {
      alive = false;
      offs.forEach((f) => f());
    };
  }, []);
}
