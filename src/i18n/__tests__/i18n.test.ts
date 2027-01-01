import { describe, expect, it } from "vitest";
import type { ErrorCode, JobStage } from "../../ipc/types";
import en from "../en.json";
import es from "../es.json";
import { resolveLanguage } from "../index";

type Tree = { [k: string]: string | Tree };

function flatten(tree: Tree, prefix = ""): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [k, v] of Object.entries(tree)) {
    const key = prefix ? `${prefix}.${k}` : k;
    if (typeof v === "string") out[key] = v;
    else Object.assign(out, flatten(v, key));
  }
  return out;
}

const flatEs = flatten(es as Tree);
const flatEn = flatten(en as Tree);

const ERROR_CODES = {
  bot_check: true,
  rate_limited: true,
  age_restricted: true,
  login_required: true,
  private: true,
  unavailable: true,
  geoblocked: true,
  ffmpeg_missing: true,
  js_runtime_missing: true,
  unsupported_url: true,
  network: true,
  cookies_locked: true,
  cookies_decrypt: true,
  disk_full: true,
  permission_denied: true,
  binary_missing: true,
  no_captions: true,
  file_changed: true,
  folder_not_writable: true,
  in_catalog: true,
  not_media: true,
  file_damaged: true,
  file_in_cloud: true,
  too_many_files: true,
  disk_unreachable: true,
  transcriber_missing: true,
  language_unsupported: true,
  no_speech: true,
  transcribe_failed: true,
  translator_missing: true,
  translate_failed: true,
  same_language: true,
  video_failed: true,
  separator_missing: true,
  separate_failed: true,
  no_audio: true,
  karaoke_missing: true,
  karaoke_failed: true,
  microphone_failed: true,
  microphone_blocked: true,
  speakers_failed: true,
  delay_unheard: true,
  no_lyrics: true,
  no_voice: true,
  lyrics_too_long: true,
  song_damaged: true,
  song_too_long: true,
  album_name_invalid: true,
  album_name_taken: true,
  album_gone: true,
  too_many_albums: true,
  gallery_unreachable: true,
  gallery_untrusted: true,
  character_failed: true,
  venue_failed: true,
  room_invitation: true,
  room_not_found: true,
  room_unreachable: true,
  room_limit: true,
  room_server_missing: true,
  room_other_version: true,
  telegram_key: true,
  telegram_busy: true,
  telegram_blocked: true,
  telegram_too_large: true,
  telegram_api: true,
  telegram_unreachable: true,
  telegram_failed: true,
  cloudflare_denied: true,
  cloudflare_permission: true,
  cloudflare_unreachable: true,
  cloudflare_email: true,
  cloudflare_name_taken: true,
  cloudflare_failed: true,
  unknown: true,
} satisfies Record<ErrorCode, true>;

const STAGES = {
  queued: true,
  downloading: true,
  merging: true,
  postprocessing: true,
  paused: true,
  done: true,
  error: true,
  canceled: true,
} satisfies Record<JobStage, true>;

describe("locales", () => {
  it("have identical key sets", () => {
    expect(Object.keys(flatEs).sort()).toEqual(Object.keys(flatEn).sort());
  });

  it("have no empty strings", () => {
    for (const [k, v] of [...Object.entries(flatEs), ...Object.entries(flatEn)]) {
      expect(v.trim(), k).not.toBe("");
    }
  });

  it("cover every error code with a title and an actionable next step", () => {
    for (const code of Object.keys(ERROR_CODES)) {
      for (const flat of [flatEs, flatEn]) {
        expect(flat[`error.${code}.title`], code).toBeTruthy();
        const action = flat[`error.${code}.action`];
        expect(action, code).toBeTruthy();
        expect(action.trim().endsWith("."), `${code} action is a sentence`).toBe(true);
      }
    }
    expect(Object.keys((es as Tree).error as Tree).sort()).toEqual(Object.keys(ERROR_CODES).sort());
  });

  it("cover every job stage", () => {
    for (const st of Object.keys(STAGES)) {
      expect(flatEs[`stage.${st}`]).toBeTruthy();
      expect(flatEn[`stage.${st}`]).toBeTruthy();
    }
  });

  it("keep the product's bot-check guidance", () => {
    expect(flatEs["error.bot_check.title"]).toBe("YouTube pide confirmar que no eres un bot");
    expect(flatEs["error.bot_check.action"]).toContain("Ajustes → Cuentas");
  });
});

describe("resolveLanguage", () => {
  it("honors explicit choices", () => {
    expect(resolveLanguage("en", ["es-HN"])).toBe("en");
    expect(resolveLanguage("es", ["en-US"])).toBe("es");
  });
  it("follows the system list for 'system'", () => {
    expect(resolveLanguage("system", ["en-US", "es"])).toBe("en");
    expect(resolveLanguage("system", ["fr-FR", "es-HN"])).toBe("es");
    expect(resolveLanguage("system", ["fr-FR"])).toBe("es");
  });
});
