// Every error code maps to a concrete next step the user can take from where they are.
import { useTranslation } from "react-i18next";
import { openExternal } from "../../ipc/native";
import type { Browser, ErrorCode } from "../../ipc/types";
import type { NoticeAction } from "../../ui";
import { useDeps } from "../../store/deps";
import { useNav } from "../../store/nav";
import { useSettings } from "../../store/settings";

export type FixKind =
  | "accounts"
  | "openLink"
  | "install"
  | "folders"
  | "closeBrowser"
  | "updateYtdlp"
  | "addons"
  | "none";

/** Each code, with its own line: one that is new does not compile until its fix is decided here,
 * even if it is that there is none. */
const FIXES: Record<ErrorCode, FixKind> = {
  bot_check: "accounts",
  rate_limited: "openLink",
  age_restricted: "accounts",
  login_required: "accounts",
  private: "accounts",
  unavailable: "none",
  geoblocked: "none",
  ffmpeg_missing: "install",
  js_runtime_missing: "install",
  unsupported_url: "updateYtdlp",
  network: "none",
  cookies_locked: "closeBrowser",
  cookies_decrypt: "accounts",
  disk_full: "folders",
  permission_denied: "folders",
  binary_missing: "install",
  no_captions: "none",
  file_changed: "none",
  folder_not_writable: "none",
  in_catalog: "none",
  not_media: "none",
  file_damaged: "none",
  file_in_cloud: "none",
  too_many_files: "none",
  disk_unreachable: "none",
  album_name_invalid: "none",
  album_name_taken: "none",
  album_gone: "none",
  too_many_albums: "none",
  transcriber_missing: "none",
  language_unsupported: "none",
  no_speech: "none",
  transcribe_failed: "updateYtdlp",
  translator_missing: "none",
  translate_failed: "none",
  same_language: "none",
  video_failed: "none",
  separator_missing: "addons",
  separate_failed: "none",
  no_audio: "none",
  karaoke_missing: "addons",
  karaoke_failed: "none",
  no_lyrics: "none",
  no_voice: "none",
  lyrics_too_long: "none",
  song_damaged: "none",
  microphone_failed: "none",
  microphone_blocked: "none",
  speakers_failed: "none",
  delay_unheard: "none",
  song_too_long: "none",
  gallery_unreachable: "none",
  gallery_untrusted: "none",
  character_failed: "none",
  venue_failed: "none",
  room_invitation: "none",
  room_not_found: "none",
  room_unreachable: "none",
  room_limit: "none",
  room_server_missing: "none",
  room_other_version: "none",
  telegram_key: "addons",
  telegram_busy: "addons",
  telegram_blocked: "none",
  telegram_too_large: "none",
  telegram_api: "addons",
  telegram_unreachable: "none",
  telegram_failed: "none",
  cloudflare_denied: "none",
  cloudflare_permission: "none",
  cloudflare_unreachable: "none",
  cloudflare_email: "none",
  cloudflare_name_taken: "none",
  cloudflare_failed: "none",
  unknown: "updateYtdlp",
};

export const fixKind = (code: ErrorCode): FixKind => FIXES[code];

export const BROWSER_NAMES: Record<Browser, string> = {
  brave: "Brave",
  chrome: "Chrome",
  chromium: "Chromium",
  edge: "Edge",
  firefox: "Firefox",
  opera: "Opera",
  safari: "Safari",
  vivaldi: "Vivaldi",
  whale: "Whale",
};

/** Actions for an error; `retry` re-runs whatever failed (a job, a probe) and `link` is its URL. */
export function useErrorFixes() {
  const { t } = useTranslation();
  const navigate = useNav((n) => n.navigate);
  const cookies = useSettings((s) => s.settings?.cookies);
  const browser = cookies?.kind === "browser" ? BROWSER_NAMES[cookies.browser] : null;

  return (code: ErrorCode, retry?: () => void, link?: string): NoticeAction[] => {
    const out: NoticeAction[] = [];
    switch (fixKind(code)) {
      case "accounts":
        out.push({
          label: t("fix.accounts"),
          primary: true,
          onClick: () => navigate("settings", "accounts"),
        });
        break;
      case "openLink":
        // First, because trying again right away only makes the site's limit last longer.
        if (link) {
          out.push({
            label: t("fix.openLink"),
            primary: true,
            onClick: () => void openExternal(link).catch(() => {}),
          });
        }
        break;
      case "install": {
        const id =
          code === "ffmpeg_missing" ? "ffmpeg" : code === "js_runtime_missing" ? "node" : null;
        out.push({
          label:
            id === "ffmpeg"
              ? t("fix.installFfmpeg")
              : id === "node"
                ? t("fix.installNode")
                : t("fix.installMissing"),
          primary: true,
          onClick: () => {
            navigate("deps");
            const deps = useDeps.getState();
            if (id) void deps.install(id);
            else void deps.installRecommended();
          },
        });
        break;
      }
      case "closeBrowser":
        if (retry) {
          out.push({
            label: browser ? t("fix.closedRetryNamed", { browser }) : t("fix.closedRetry"),
            primary: true,
            onClick: retry,
          });
        }
        out.push({
          label: t("fix.cookieSource"),
          onClick: () => navigate("settings", "accounts"),
        });
        return out;
      case "folders":
        out.push({
          label: t("fix.folders"),
          primary: true,
          onClick: () => navigate("settings", "downloads"),
        });
        break;
      case "updateYtdlp":
        out.push({ label: t("fix.updateYtdlp"), onClick: () => navigate("deps") });
        break;
      case "addons":
        out.push({ label: t("fix.addons"), primary: true, onClick: () => navigate("addons") });
        break;
      case "none":
        break;
    }
    if (retry) out.push({ label: t("common.retry"), primary: out.length === 0, onClick: retry });
    return out;
  };
}
