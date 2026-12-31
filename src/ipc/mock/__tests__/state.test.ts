import { readText } from "@tauri-apps/plugin-clipboard-manager";
import { describe, expect, it } from "vitest";
import { api, isCommandError, toCommandError } from "../../commands";
import { events } from "../../events";
import type {
  DepProgress,
  DepsReport,
  HistoryItem,
  OpenTarget,
  Settings,
  TranscriptJob,
} from "../../types";
import {
  getMockBackend,
  installMockBackend,
  MOCK_API,
  resetMockBackend,
  sanitizeSettings,
  thumbnail,
} from "..";
import { bootMock } from "../boot";

const dep = (r: DepsReport, id: string) => r.deps.find((d) => d.id === id)!;

describe("mock backend — dependencies", () => {
  it("first-run: everything missing, no JS runtime, not onboarded, empty history", async () => {
    installMockBackend({ scenario: "first-run", clock: "manual" });
    const r = await api.depsReport();
    expect(r.deps.map((d) => d.state)).toEqual(Array(9).fill("missing"));
    expect(r.jsRuntime).toBeNull();
    expect(r.binDir).toBe("C:\\Users\\ana\\AppData\\Local\\ymd\\bin");
    expect((await api.settingsGet()).onboarded).toBe(false);
    expect(
      (await api.historyQuery({ search: null, kind: null, album: null, limit: 50, offset: 0 }))
        .total,
    ).toBe(0);
  });

  it("ready: yt-dlp + ffmpeg installed, node detected", async () => {
    installMockBackend({ scenario: "ready", clock: "manual" });
    const r = await api.depsReport();
    expect(dep(r, "ytdlp").state).toBe("installed");
    expect(dep(r, "ffmpeg").state).toBe("installed");
    // Node.js on PATH: the managed-Node row reports the system copy
    expect(dep(r, "node").state).toBe("system");
    expect(dep(r, "node").path).toBe(r.jsRuntime?.path);
    expect(r.jsRuntime?.name).toBe("node");
    expect(r.jsRuntime?.managed).toBe(false);
  });

  it("outdated: yt-dlp has an update available; checkLatest fills `latest`", async () => {
    installMockBackend({ scenario: "outdated", clock: "manual" });
    const r = await api.depsReport();
    expect(dep(r, "ytdlp").updateAvailable).toBe(true);
    expect(dep(r, "ffmpeg").latest).toBeNull();
    const r2 = await api.depsReport(true);
    expect(dep(r2, "ffmpeg").latest).not.toBeNull();
    expect(dep(r2, "ffmpeg").updateAvailable).toBe(false);
  });

  it("deps_install emits resolving → downloading → verifying → extracting → done over ~2s", async () => {
    const be = installMockBackend({ scenario: "first-run", clock: "manual" });
    const progress: DepProgress[] = [];
    const changed: DepsReport[] = [];
    await events.onDepsProgress((p) => progress.push(p));
    await events.onDepsChanged((r) => changed.push(r));

    let result: DepsReport | null = null;
    const pending = api.depsInstall("ffmpeg").then((r) => (result = r));
    await be.manualClock.advanceAsync(1900, 100);
    expect(result).toBeNull();
    expect(dep(be.snapshot().deps, "ffmpeg").state).toBe("installing");
    await be.manualClock.advanceAsync(200, 100);
    await pending;

    const phases = progress.map((p) => p.phase).filter((p, i, a) => a[i - 1] !== p);
    expect(phases).toEqual(["resolving", "downloading", "verifying", "extracting", "done"]);
    const dl = progress.filter((p) => p.phase === "downloading");
    expect(dl[dl.length - 1].received).toBe(dl[dl.length - 1].total);
    expect(dep(result!, "ffmpeg").state).toBe("installed");
    expect(dep(result!, "ffmpeg").verified).toBe(true);
    expect(changed).toHaveLength(1);
  });

  it("yt-dlp is a raw executable: no extracting phase", async () => {
    const be = installMockBackend({ scenario: "first-run", clock: "manual" });
    const phases = new Set<string>();
    await events.onDepsProgress((p) => phases.add(p.phase));
    const p = api.depsInstall("ytdlp");
    await be.manualClock.advanceAsync(2500);
    await p;
    expect(phases.has("extracting")).toBe(false);
  });

  it("a checksum failure rejects, reports error and keeps an installed copy", async () => {
    const be = installMockBackend({ scenario: "ready", clock: "manual", failDeps: ["ffmpeg"] });
    const p = api.depsInstall("ffmpeg").catch((e: unknown) => e);
    await be.manualClock.advanceAsync(2500);
    expect(await p).toMatchObject({ code: "unknown", detail: expect.stringMatching(/SHA-256/) });
    const r = await api.depsReport();
    expect(dep(r, "ffmpeg").state).toBe("installed");
    expect(dep(r, "ffmpeg").error).toMatch(/SHA-256/);

    be.setDepFails("ffmpeg", false);
    be.setDepFails("aria2c", true);
    const p2 = api.depsInstall("aria2c").catch((e: unknown) => e);
    await be.manualClock.advanceAsync(2500);
    await p2;
    expect(dep(await api.depsReport(), "aria2c").state).toBe("error");
  });

  it("installing Node.js makes it the managed JS runtime; removing it falls back", async () => {
    const be = installMockBackend({ scenario: "ready", clock: "manual" });
    const p = api.depsInstall("node");
    await be.manualClock.advanceAsync(2500);
    const r = await p;
    expect(dep(r, "node").state).toBe("installed");
    expect(r.jsRuntime).toMatchObject({ name: "node", managed: true, version: "24.21.0" });
    expect(r.jsRuntimesFound).toHaveLength(2);
    const r2 = await api.depsRemove("node");
    // the system Node.js takes over again
    expect(dep(r2, "node").state).toBe("system");
    expect(r2.jsRuntime).toMatchObject({ name: "node", managed: false });

    const first = installMockBackend({ scenario: "first-run", clock: "manual" });
    const p3 = api.depsInstall("node");
    await first.manualClock.advanceAsync(2500);
    await p3;
    const r3 = await api.depsRemove("node");
    expect(dep(r3, "node").state).toBe("missing");
    expect(r3.jsRuntime).toBeNull();
  });

  it("install_recommended installs required deps and Node.js when no runtime exists", async () => {
    const be = installMockBackend({ scenario: "first-run", clock: "manual" });
    const p = api.depsInstallRecommended();
    await be.manualClock.advanceAsync(10_000, 100);
    const r = await p;
    expect(r.deps.filter((d) => d.state === "installed").map((d) => d.id)).toEqual([
      "ytdlp",
      "ffmpeg",
      "node",
    ]);
  });

  it("guards: double install, ytdlp swap while downloading, aria2c outside Windows", async () => {
    const be = installMockBackend({ scenario: "ready", clock: "manual" });
    const first = api.depsInstall("ffmpeg");
    await expect(api.depsInstall("ffmpeg")).rejects.toMatchObject({ code: "unknown" });
    await expect(api.depsRemove("ffmpeg")).rejects.toMatchObject({ code: "unknown" });
    await be.manualClock.advanceAsync(2500);
    await first;

    await api.enqueue({
      url: "https://www.youtube.com/watch?v=abcdefghijk",
      presetId: "best",
      playlistItems: null,
      outputDir: null,
      videoPassword: null,
      twofactor: null,
      clip: null,
      album: null,
      title: null,
      thumbnail: null,
    });
    await be.manualClock.advanceAsync(300);
    await expect(api.depsInstall("ytdlp")).rejects.toMatchObject({ code: "unknown" });
    await expect(api.depsRemove("ytdlp")).rejects.toMatchObject({ code: "unknown" });

    installMockBackend({ scenario: "ready", clock: "manual", platform: "linux" });
    const aria = dep(await api.depsReport(), "aria2c");
    expect(aria.canInstall).toBe(false);
    expect(aria.manualHint).toMatch(/apt/);
    await expect(api.depsInstall("aria2c")).rejects.toMatchObject({ code: "unknown" });
  });

  it("setScenario switches state at runtime and emits deps://changed", async () => {
    const be = installMockBackend({ scenario: "ready", clock: "manual" });
    const seen: DepsReport[] = [];
    await events.onDepsChanged((r) => seen.push(r));
    be.setScenario("complete");
    expect(seen).toHaveLength(1);
    expect(seen[0].deps.every((d) => d.state === "installed")).toBe(true);
    expect(seen[0].jsRuntime).toMatchObject({ name: "node", managed: true });
  });
});

describe("mock backend — transcripts", () => {
  const all = { search: null, kind: null, album: null, limit: 100, offset: 0 };
  const entry = async (which: (h: HistoryItem) => boolean) =>
    (await api.historyQuery(all)).items.find(which)!;
  const free = (h: HistoryItem) => h.exists && !h.transcript && h.extractor === "youtube";

  async function listen() {
    const seen: TranscriptJob[] = [];
    await events.onTranscriptUpdate((job) => seen.push(job));
    return seen;
  }

  it("goes through its stages, leaves the list and marks the entry", async () => {
    const be = installMockBackend({ scenario: "ready", clock: "manual" });
    const seen = await listen();
    const item = await entry(free);
    const run = await api.transcriptStart({
      itemId: item.id,
      language: null,
      useCaptions: true,
      translateTo: null,
      video: false,
    });
    expect(run).toMatchObject({ itemId: item.id, title: item.title, stage: "queued" });
    // asking again answers with the same run
    expect(
      (
        await api.transcriptStart({
          itemId: item.id,
          language: "en",
          useCaptions: true,
          translateTo: null,
          video: false,
        })
      ).runId,
    ).toBe(run.runId);
    await be.manualClock.advanceAsync(5000);
    expect(seen.map((j) => j.stage)).toEqual(["queued", "captions", "saving", "done"]);
    expect(seen[3]).toMatchObject({ source: "auto_captions", language: "es" });
    expect(await api.transcriptsList()).toEqual([]);
    expect((await entry((h) => h.id === item.id)).transcript).toBe(true);
    await api.openItem({ kind: "transcript", id: item.id });
  });

  it("makes the video once the text is saved, and only that when the text is there", async () => {
    const be = installMockBackend({ scenario: "ready", clock: "manual" });
    const seen = await listen();
    const item = await entry((h) => free(h) && h.kind === "video");
    const ask = { itemId: item.id, language: null, useCaptions: true, translateTo: null };
    await api.transcriptStart({ ...ask, video: true });
    await be.manualClock.advanceAsync(9000);
    const stages = () => [...new Set(seen.splice(0).map((j) => j.stage))];
    expect(stages()).toEqual(["queued", "captions", "saving", "burning", "done"]);
    const target = { kind: "captionedVideo", id: item.id, folder: false } as const;
    await api.openItem({ ...target, language: "es" });
    await expect(api.openItem({ ...target, language: "en" })).rejects.toMatchObject({
      code: "unknown",
    });

    const { runId } = await api.transcriptStart({ ...ask, video: true });
    await be.manualClock.advanceAsync(10);
    const [run] = await api.transcriptsList();
    expect(run).toMatchObject({ stage: "conflict", onlyVideo: true });
    expect(run.conflicts[0]).toMatch(/ \(subtítulos es\)\.mp4$/);
    await api.transcriptResolve(runId, true);
    await be.manualClock.advanceAsync(9000);
    expect(stages()).toEqual(["queued", "conflict", "burning", "done"]);
  });

  it("waits for an answer when the files are there", async () => {
    const be = installMockBackend({ scenario: "ready", clock: "manual" });
    const item = await entry((h) => h.transcript);
    const { runId } = await api.transcriptStart({
      itemId: item.id,
      language: "pt",
      useCaptions: true,
      translateTo: null,
      video: false,
    });
    await be.manualClock.advanceAsync(5000);
    const [run] = await api.transcriptsList();
    expect(run.stage).toBe("conflict");
    expect(run.conflicts.map((name) => name.slice(-7))).toEqual([".pt.srt", ".pt.txt"]);
    await api.transcriptResolve(runId, true);
    expect(await api.transcriptsList()).toEqual([]);
    await expect(api.transcriptResolve(runId, true)).rejects.toMatchObject({ code: "unknown" });
  });

  it("a failed run can be tried again; an entry that is gone drops its run", async () => {
    const be = installMockBackend({ scenario: "ready", clock: "manual" });
    const seen = await listen();
    const item = await entry((h) => h.exists && h.extractor !== "youtube");
    const first = await api.transcriptStart({
      itemId: item.id,
      language: null,
      useCaptions: true,
      translateTo: null,
      video: false,
    });
    await be.manualClock.advanceAsync(5000);
    expect((await api.transcriptsList())[0]).toMatchObject({
      source: "local",
      skipped: "no_captions",
      error: { code: "transcriber_missing" },
    });
    const second = await api.transcriptStart({
      itemId: item.id,
      language: null,
      useCaptions: true,
      translateTo: null,
      video: false,
    });
    expect(second.runId).not.toBe(first.runId);

    await api.historyDelete(item.id);
    expect(await api.transcriptsList()).toEqual([]);
    expect(seen.slice(-1)[0]).toMatchObject({ runId: second.runId, stage: "canceled" });
    await expect(
      api.transcriptStart({
        itemId: item.id,
        language: null,
        useCaptions: true,
        translateTo: null,
        video: false,
      }),
    ).rejects.toMatchObject({
      code: "file_changed",
    });
  });

  it("the transcriber does what the site doesn't have, and can't be changed meanwhile", async () => {
    const be = installMockBackend({ scenario: "complete", clock: "manual" });
    const seen = await listen();
    const item = await entry((h) => h.exists && !h.transcript && h.extractor !== "youtube");
    await api.transcriptStart({
      itemId: item.id,
      language: null,
      useCaptions: true,
      translateTo: null,
      video: false,
    });
    await be.manualClock.advanceAsync(3500);
    expect((await api.transcriptsList())[0]).toMatchObject({
      stage: "transcribing",
      source: "local",
      skipped: "no_captions",
      progress: 0.1,
    });
    await expect(api.depsRemove("transcriber")).rejects.toMatchObject({ code: "unknown" });
    await expect(api.depsInstall("transcriber")).rejects.toMatchObject({ code: "unknown" });
    await be.manualClock.advanceAsync(5000);
    expect([...new Set(seen.map((j) => j.stage))]).toEqual([
      "queued",
      "captions",
      "audio",
      "transcribing",
      "saving",
      "done",
    ]);
    // It doesn't say the language it heard.
    expect(seen.slice(-1)[0]).toMatchObject({ source: "local", language: null, progress: null });
  });

  it("without the captions of the site it doesn't even ask for them", async () => {
    const be = installMockBackend({ scenario: "complete", clock: "manual" });
    const seen = await listen();
    const item = await entry(free);
    const ask = { itemId: item.id, useCaptions: false, translateTo: null, video: false };
    await api.transcriptStart({ ...ask, language: "ja" });
    await be.manualClock.advanceAsync(1);
    expect(seen.slice(-1)[0].error?.code).toBe("language_unsupported");
    await api.transcriptStart({ ...ask, language: "pt" });
    await be.manualClock.advanceAsync(9000);
    expect(seen.some((j) => j.stage === "captions")).toBe(false);
    expect(seen.slice(-1)[0]).toMatchObject({ stage: "done", language: "pt", skipped: null });
  });

  it("a system without a transcriber only has what the site has", async () => {
    const be = installMockBackend({ clock: "manual", noAddons: true });
    const item = await entry((h) => h.exists && h.extractor !== "youtube");
    await api.transcriptStart({
      itemId: item.id,
      language: null,
      useCaptions: true,
      translateTo: null,
      video: false,
    });
    await be.manualClock.advanceAsync(5000);
    const [run] = await api.transcriptsList();
    expect(run).toMatchObject({ source: null, error: { code: "no_captions" } });
  });
});

describe("mock backend — the API of Telegram", () => {
  it("raises the limit of a file until it is removed, refused or turned off", async () => {
    const be = installMockBackend({ scenario: "ready", clock: "manual", telegram: "on" });
    const setUp = async () => {
      const done = api.telegramSetApi(` ${MOCK_API.id} `, MOCK_API.hash.toUpperCase());
      await be.manualClock.advanceAsync(2000, 500);
      return done;
    };
    const large = { api: "on", fileLimit: 2_000_000_000, partSize: 1_900_000_000 };
    const small = { fileLimit: 50_000_000, partSize: 48_000_000 };
    expect(await setUp()).toMatchObject(large);
    expect(await api.telegramForgetApi()).toMatchObject({ stage: "on", api: "off", ...small });
    await setUp();
    be.refuseTelegramApi();
    expect(await api.telegramStatus()).toMatchObject({ stage: "on", api: "refused", ...small });
    await setUp();
    expect(await api.telegramOff()).toMatchObject({ stage: "off", api: "off", ...small });
  });

  it.each([
    ["", MOCK_API.hash],
    ["0", MOCK_API.hash],
    ["-5", MOCK_API.hash],
    ["2147483648", MOCK_API.hash],
    ["12a", MOCK_API.hash],
    [MOCK_API.id, ""],
    [MOCK_API.id, MOCK_API.hash.slice(1)],
    [MOCK_API.id, "z".repeat(32)],
  ])("refuses what can't be the data of an app: %j, %j", async (id, hash) => {
    installMockBackend({ scenario: "ready", clock: "manual", telegram: "on" });
    await expect(api.telegramSetApi(id, hash)).rejects.toMatchObject({ code: "telegram_api" });
    expect((await api.telegramStatus()).api).toBe("off");
  });

  it("needs a bot", async () => {
    installMockBackend({ scenario: "ready", clock: "manual" });
    const set = api.telegramSetApi(MOCK_API.id, MOCK_API.hash);
    await expect(set).rejects.toMatchObject({ code: "telegram_key" });
  });
});

describe("mock backend — history", () => {
  it("is seeded with ~25 mixed items, some missing on disk", async () => {
    installMockBackend({ clock: "manual" });
    const page = await api.historyQuery({
      search: null,
      kind: null,
      album: null,
      limit: 100,
      offset: 0,
    });
    expect(page.total).toBe(25);
    expect(page.items.some((i) => i.kind === "audio")).toBe(true);
    expect(page.items.some((i) => i.kind === "video")).toBe(true);
    expect(page.items.filter((i) => !i.exists).length).toBeGreaterThan(0);
    const dates = page.items.map((i) => i.completedAt);
    expect([...dates].sort().reverse()).toEqual(dates);
  });

  it("searches title/url/filepath case-insensitively, filters by kind and paginates", async () => {
    installMockBackend({ clock: "manual" });
    const q = (
      search: string | null,
      kind: "video" | "audio" | null = null,
      limit = 50,
      offset = 0,
    ) => api.historyQuery({ search, kind, album: null, limit, offset });
    expect((await q("MASA MADRE")).items.map((i) => i.title)).toEqual([
      "Cómo hacer pan de masa madre en casa",
    ]);
    expect((await q("vimeo.com")).total).toBe(2);
    expect((await q(".mp3")).items.every((i) => i.kind === "audio")).toBe(true);
    const audio = await q(null, "audio");
    expect(audio.items.every((i) => i.kind === "audio")).toBe(true);
    const p1 = await q(null, null, 10, 0);
    const p3 = await q(null, null, 10, 20);
    expect(p1.items).toHaveLength(10);
    expect(p3.items).toHaveLength(5);
    expect(p3.total).toBe(25);
  });

  it("counts and clears only the entries whose file is gone", async () => {
    installMockBackend({ clock: "manual" });
    expect(await api.historyMissing()).toBe(4);
    await api.historyClearMissing();
    expect(await api.historyMissing()).toBe(0);
    const page = await api.historyQuery({
      search: null,
      kind: null,
      album: null,
      limit: 50,
      offset: 0,
    });
    expect(page.total).toBe(21);
    expect(page.items.every((i) => i.exists)).toBe(true);
  });

  it("deletes one item or clears all", async () => {
    installMockBackend({ clock: "manual" });
    const { items } = await api.historyQuery({
      search: null,
      kind: null,
      album: null,
      limit: 1,
      offset: 0,
    });
    await api.historyDelete(items[0].id);
    expect(
      (await api.historyQuery({ search: null, kind: null, album: null, limit: 50, offset: 0 }))
        .total,
    ).toBe(24);
    await api.historyClear();
    expect(
      (await api.historyQuery({ search: null, kind: null, album: null, limit: 50, offset: 0 }))
        .total,
    ).toBe(0);
  });
});

describe("mock backend — settings", () => {
  it("returns defaults with the builtin presets", async () => {
    installMockBackend({ clock: "manual" });
    const s = await api.settingsGet();
    expect(s.presets.map((p) => p.id)).toEqual([
      "best",
      "mp4-1080",
      "mp4-720",
      "mp3-320",
      "m4a",
      "audio-original",
    ]);
    expect(s.concurrency).toBe(3);
    expect(s.cookies).toEqual({ kind: "none" });
  });

  it("sanitizes on save like settings::sanitize", async () => {
    installMockBackend({ clock: "manual" });
    const s = await api.settingsGet();
    const saved = await api.settingsSet({
      ...s,
      concurrency: 42,
      filenameTemplate: "  ",
      theme: { ...s.theme, fontScale: 3, accent: "#ABCDEF" },
      presets: [s.presets[0], s.presets[0], s.presets[3]],
      defaultPresetId: "gone",
    });
    expect(saved.concurrency).toBe(8);
    expect(saved.theme.fontScale).toBe(1.25);
    expect(saved.theme.accent).toBe("#abcdef");
    expect(saved.filenameTemplate).toBe("%(title).180B.%(ext)s");
    expect(saved.presets.map((p) => p.id)).toEqual(["best", "mp3-320"]);
    expect(saved.defaultPresetId).toBe("best");
    expect(await api.settingsGet()).toEqual(saved);

    const low = await api.settingsSet({
      ...saved,
      concurrency: 0,
      theme: { ...saved.theme, fontScale: 0.1, accent: "red" },
      presets: [],
    });
    expect(low.concurrency).toBe(1);
    expect(low.theme.fontScale).toBe(0.875);
    expect(low.theme.accent).toBeNull();
    expect(low.presets).toHaveLength(6);
  });

  it("returned settings are copies (no shared mutable state)", async () => {
    installMockBackend({ clock: "manual" });
    const s = await api.settingsGet();
    s.concurrency = 7;
    expect((await api.settingsGet()).concurrency).toBe(3);
  });

  it("sanitizeSettings fills empty folders and keeps a valid binDir", () => {
    const base = installMockBackend({ clock: "manual" }).snapshot().settings;
    const out = sanitizeSettings(
      { ...base, videoDir: "", audioDir: " ", binDir: "  " } as Settings,
      base,
    );
    expect(out.videoDir).toBe(base.videoDir);
    expect(out.audioDir).toBe(base.audioDir);
    expect(out.binDir).toBeNull();
  });

  it("raising concurrency starts queued jobs", async () => {
    const be = installMockBackend({
      clock: "manual",
      settings: { concurrency: 1 } as Partial<Settings>,
    });
    const r = (n: number) => ({
      url: `https://www.youtube.com/watch?v=abcdefghij${n}`,
      presetId: "best",
      playlistItems: null,
      outputDir: null,
      videoPassword: null,
      twofactor: null,
      clip: null,
      album: null,
      title: null,
      thumbnail: null,
    });
    await api.enqueue(r(1));
    await api.enqueue(r(2));
    expect((await api.jobsList()).map((j) => j.stage)).toEqual(["downloading", "queued"]);
    await api.settingsSet({ ...be.snapshot().settings, concurrency: 2 });
    expect((await api.jobsList()).map((j) => j.stage)).toEqual(["downloading", "downloading"]);
  });
});

describe("mock backend — auth", () => {
  it("detects Brave (2 profiles, running) and Firefox", async () => {
    installMockBackend({ clock: "manual" });
    const b = await api.browsersDetect();
    expect(b.map((x) => x.browser)).toEqual(["brave", "firefox"]);
    expect(b[0].profiles.map((p) => p.name)).toEqual(["Personal", "Trabajo"]);
    expect(b[0].running).toBe(true);
  });

  it("cookies test fails with cookies_locked while Brave runs", async () => {
    const be = installMockBackend({ clock: "manual" });
    const res = await api.cookiesTest({ kind: "browser", browser: "brave", profile: "Default" });
    expect(res.ok).toBe(false);
    expect(res.error?.code).toBe("cookies_locked");

    // Closed on Windows: app-bound encryption, yt-dlp cannot decrypt (real behaviour).
    be.setBrowserRunning("brave", false);
    const closed = await api.cookiesTest({ kind: "browser", browser: "brave", profile: null });
    expect(closed.error?.code).toBe("cookies_decrypt");
    // Firefox works on Windows.
    expect((await api.cookiesTest({ kind: "browser", browser: "firefox", profile: null })).ok).toBe(
      true,
    );
  });

  it("closed Brave works off Windows", async () => {
    const be = installMockBackend({ clock: "manual", platform: "linux" });
    be.setBrowserRunning("brave", false);
    expect((await api.cookiesTest({ kind: "browser", browser: "brave", profile: null })).ok).toBe(
      true,
    );
  });

  it("the extension writes the copy; clearing it removes it", async () => {
    const be = installMockBackend({ clock: "manual" });
    expect((await api.cookiesTest({ kind: "extension" })).ok).toBe(false);
    be.simulateExtensionSync("brave", 42, [".youtube.com"]);
    const info = await api.cookiesInfo();
    expect(info?.origin).toBe("extension:brave");
    expect(info?.cookieCount).toBe(42);
    expect((await api.cookiesTest({ kind: "extension" })).ok).toBe(true);
    await api.cookiesClear();
    expect(await api.cookiesInfo()).toBeNull();
  });

  it("cookies ymd can read may still be turned down", async () => {
    const be = installMockBackend({ clock: "manual" });
    const firefox = { kind: "browser", browser: "firefox", profile: null } as const;
    const error = { code: "bot_check", detail: "WARNING: not a bot" } as const;
    be.setCookiesRefused(error);
    expect(await api.cookiesTest(firefox)).toEqual({ ok: false, error });
    // Not synced yet: there is nothing to turn down.
    expect((await api.cookiesTest({ kind: "extension" })).error?.code).toBe("unknown");
    be.simulateExtensionSync("brave", 42, [".youtube.com"]);
    expect(await api.cookiesTest({ kind: "extension" })).toEqual({ ok: false, error });
    be.setCookiesRefused(null);
    expect((await api.cookiesTest(firefox)).ok).toBe(true);
  });

  it("cookie test per source", async () => {
    installMockBackend({ clock: "manual" });
    expect((await api.cookiesTest({ kind: "none" })).ok).toBe(true);
    expect((await api.cookiesTest({ kind: "browser", browser: "firefox", profile: null })).ok).toBe(
      true,
    );
    expect((await api.cookiesTest({ kind: "browser", browser: "chrome", profile: null })).ok).toBe(
      false,
    );
  });

  it("credentials CRUD never returns passwords", async () => {
    installMockBackend({ clock: "manual" });
    expect(await api.credentialsList()).toEqual([]);
    await api.credentialsSet(" vimeo ", " ana@example.com ", "typed-in-test");
    const list = await api.credentialsSet("nebula", "ana", "pw");
    expect(list).toEqual([
      { extractor: "nebula", username: "ana" },
      { extractor: "vimeo", username: "ana@example.com" },
    ]);
    expect(JSON.stringify(list)).not.toContain("typed-in-test");
    await expect(api.credentialsSet("x", "", "pw")).rejects.toMatchObject({ code: "unknown" });
    expect(await api.credentialsDelete("vimeo")).toEqual([
      { extractor: "nebula", username: "ana" },
    ]);
  });
});

describe("mock backend — diagnostics", () => {
  it("open_item opens ymd's folders and what it knows by id, and nothing else", async () => {
    installMockBackend({ clock: "manual" });
    const { items } = await api.historyQuery({
      search: null,
      kind: null,
      album: null,
      limit: 1,
      offset: 0,
    });
    await api.openItem({ kind: "binDir" });
    await api.openItem({ kind: "dataDir" });
    await api.openItem({ kind: "history", id: items[0].id });
    for (const target of [
      { kind: "history", id: -1 },
      { kind: "job", id: "nope" },
      { kind: "file", path: "C:\\Windows\\System32\\calc.exe" },
    ]) {
      await expect(api.openItem(target as OpenTarget)).rejects.toMatchObject({ code: "unknown" });
    }
  });

  it("diagnostics_export returns the dated zip path, or null when the dialog is cancelled", async () => {
    const be = installMockBackend({
      clock: "manual",
      platform: "linux",
      startTime: new Date(2026, 9, 9, 7, 5).getTime(),
    });
    expect(await api.diagnosticsExport()).toBe(
      "/home/ana/Downloads/ymd-diagnostico-20261009-0705.zip",
    );
    be.setSaveDialogCancels(true);
    expect(await api.diagnosticsExport()).toBeNull();
    be.setSaveDialogCancels(false);
    expect(await api.diagnosticsExport()).toMatch(/\.zip$/);
  });
});

describe("mock backend — transport & helpers", () => {
  it("unknown commands reject with a CommandError; plugin calls succeed", async () => {
    const be = installMockBackend({ clock: "manual" });
    const { invoke } = await import("@tauri-apps/api/core");
    await expect(invoke("does_not_exist")).rejects.toMatchObject({ code: "unknown" });
    expect(await invoke("plugin:dialog|open", { options: { directory: true } })).toMatch(/ymd$/);
    expect(await invoke("plugin:dialog|open", { options: {} })).toMatch(/cookies\.txt$/);
    expect(await invoke("plugin:opener|reveal_item_in_dir", { paths: ["/a"] })).toBeNull();
    expect(be.calls.map((c) => c.cmd)).toContain("plugin:opener|reveal_item_in_dir");
  });

  it("there is no server for the rooms, nor a room", async () => {
    installMockBackend({ clock: "manual" });
    await expect(api.room()).resolves.toBeNull();
    await expect(api.roomServer()).resolves.toMatchObject({ state: { kind: "none" } });
    const me = { name: "Ana", character: null };
    await expect(api.roomOpen(me)).rejects.toMatchObject({ code: "room_server_missing" });
    await expect(api.roomJoin("x", me)).rejects.toMatchObject({ code: "room_invitation" });
    await expect(api.roomStart()).rejects.toMatchObject({ code: "unknown" });
  });

  it("open_link opens web pages, and nothing else", async () => {
    installMockBackend({ clock: "manual" });
    for (const url of ["https://galexbh.dev/", "http://example.org/a?b=c"]) {
      await expect(api.openLink(url)).resolves.toBeNull();
    }
    for (const url of ["file:///etc/passwd", "ssh://host", "C:\\Windows\\calc.exe", ""]) {
      await expect(api.openLink(url)).rejects.toMatchObject({ code: "unknown" });
    }
  });

  it("command latency is applied in simulated time", async () => {
    const be = installMockBackend({ clock: "manual", delays: { command: 100 } });
    let done = false;
    const p = api.settingsGet().then(() => (done = true));
    await be.manualClock.advanceAsync(50);
    expect(done).toBe(false);
    await be.manualClock.advanceAsync(60);
    await p;
    expect(done).toBe(true);
  });

  it("reset removes the backend and stops timers", () => {
    const be = installMockBackend({ clock: "manual" });
    expect(getMockBackend()).toBe(be);
    resetMockBackend();
    expect(getMockBackend()).toBeNull();
    expect(be.manualClock.pending).toBe(0);
  });

  it("manualClock throws for real clocks; runAll drains timers", async () => {
    const real = installMockBackend();
    expect(() => real.manualClock).toThrow(/manual/);
    const be = installMockBackend({ clock: "manual" });
    void api.depsInstall("node");
    be.manualClock.runAll();
    expect(be.manualClock.pending).toBe(0);
  });

  it("isCommandError / toCommandError normalise rejections", () => {
    expect(isCommandError({ code: "network", detail: "x" })).toBe(true);
    expect(isCommandError("nope")).toBe(false);
    expect(toCommandError(new Error("boom"))).toEqual({ code: "unknown", detail: "boom" });
    expect(toCommandError("plain")).toEqual({ code: "unknown", detail: "plain" });
    const e = { code: "private", detail: "d" } as const;
    expect(toCommandError(e)).toBe(e);
  });

  it("thumbnails are local SVG data URIs, stable per seed", () => {
    expect(thumbnail("a")).toBe(thumbnail("a"));
    expect(thumbnail("a")).not.toBe(thumbnail("b"));
    expect(decodeURIComponent(thumbnail("x", "audio", "<Tom & Jerry>"))).toContain(
      "&lt;Tom &amp; Jerry&gt;",
    );
  });

  it("bootMock installs a realistic backend and exposes it on window", async () => {
    window.history.replaceState(null, "", "/?scenario=first-run&speed=3&brave=closed");
    const be = bootMock();
    expect(window.__YMD_MOCK__).toBe(be);
    expect(window.__TAURI_OS_PLUGIN_INTERNALS__?.platform).toBe("windows");
    const browsers = be.snapshot();
    expect(browsers.deps.deps.every((d) => d.state === "missing")).toBe(true);
    window.history.replaceState(null, "", "/?scenario=bogus");
    bootMock();
    expect(getMockBackend()!.snapshot().deps.deps[0].state).toBe("installed");
    window.history.replaceState(null, "", "/");
  });
});

describe("mock backend — clipboard plugin", () => {
  it("read_text returns the simulated clipboard and follows setClipboard", async () => {
    const be = installMockBackend({ clock: "manual", clipboard: "https://youtu.be/abc" });
    expect(await readText()).toBe("https://youtu.be/abc");
    be.setClipboard("hola");
    expect(await readText()).toBe("hola");
    expect(be.calls.filter((c) => c.cmd === "plugin:clipboard-manager|read_text")).toHaveLength(2);
  });

  it("an empty clipboard rejects like the OS", async () => {
    const be = installMockBackend({ clock: "manual" });
    await expect(readText()).rejects.toBeDefined();
    be.setClipboard("x");
    await expect(readText()).resolves.toBe("x");
    be.setClipboard(null);
    await expect(readText()).rejects.toBeDefined();
  });

  it("settings carry clipboardWatch (default known, invalid values fall back)", async () => {
    installMockBackend({ clock: "manual" });
    const s = await api.settingsGet();
    expect(s.clipboardWatch).toBe("known");
    expect((await api.settingsSet({ ...s, clipboardWatch: "any" })).clipboardWatch).toBe("any");
    const bad = { ...s, clipboardWatch: "always" } as unknown as Settings;
    expect((await api.settingsSet(bad)).clipboardWatch).toBe("known");
    const old: Partial<Settings> = { ...s };
    delete old.clipboardWatch;
    expect(sanitizeSettings(old as Settings, s).clipboardWatch).toBe("known");
  });

  it("presets carry the audio tidy-up flags (off by default, missing ones load as off)", async () => {
    installMockBackend({ clock: "manual" });
    const s = await api.settingsGet();
    for (const p of s.presets) {
      expect(p.postprocess).toMatchObject({
        splitArtistTitle: false,
        squareCover: false,
        normalizeVolume: false,
      });
    }
    const presets = s.presets.map((p) =>
      p.id === "mp3-320"
        ? { ...p, postprocess: { ...p.postprocess, squareCover: true, normalizeVolume: true } }
        : p,
    );
    const saved = await api.settingsSet({ ...s, presets });
    expect(saved.presets.find((p) => p.id === "mp3-320")!.postprocess).toMatchObject({
      splitArtistTitle: false,
      squareCover: true,
      normalizeVolume: true,
    });
    const old = structuredClone(s);
    const pp: Partial<Settings["presets"][number]["postprocess"]> = old.presets[3].postprocess;
    delete pp.splitArtistTitle;
    delete pp.squareCover;
    delete pp.normalizeVolume;
    expect(sanitizeSettings(old, s).presets[3].postprocess).toMatchObject({
      splitArtistTitle: false,
      squareCover: false,
      normalizeVolume: false,
    });
  });

  it("settings carry closeToTray (default on) and a sticky trayHintShown", async () => {
    const be = installMockBackend({ clock: "manual" });
    const s = await api.settingsGet();
    expect(s.closeToTray).toBe(true);
    expect(s.trayHintShown).toBe(false);
    expect((await api.settingsSet({ ...s, closeToTray: false })).closeToTray).toBe(false);
    const old: Partial<Settings> = { ...s };
    delete old.closeToTray;
    delete old.trayHintShown;
    const fixed = sanitizeSettings(old as Settings, s);
    expect(fixed.closeToTray).toBe(true);
    expect(fixed.trayHintShown).toBe(false);

    await api.settingsSet({ ...s, closeToTray: true });
    expect(be.simulateWindowClose()).toBe(true);
    expect(be.snapshot().settings.trayHintShown).toBe(true);
    expect((await api.settingsSet({ ...s, trayHintShown: false })).trayHintShown).toBe(true);
  });

  it("the window tells only the changes of the whole screen, and leaves it in the tray", async () => {
    const be = installMockBackend({ clock: "manual" });
    const told: boolean[] = [];
    const stop = await events.onFullScreen((on) => told.push(on));
    await api.fullScreen(true);
    await api.fullScreen(true);
    expect(told).toEqual([true]);
    expect(be.simulateWindowClose()).toBe(true);
    expect(told).toEqual([true, false]);
    expect(be.snapshot().fullScreen).toBe(false);
    await api.fullScreen(false);
    expect(told).toEqual([true, false]);
    stop();
  });

  it("settings carry notifyDownloads (default on, missing → on)", async () => {
    installMockBackend({ clock: "manual" });
    const s = await api.settingsGet();
    expect(s.notifyDownloads).toBe(true);
    expect((await api.settingsSet({ ...s, notifyDownloads: false })).notifyDownloads).toBe(false);
    const old: Partial<Settings> = { ...s };
    delete old.notifyDownloads;
    expect(sanitizeSettings(old as Settings, s).notifyDownloads).toBe(true);
  });

  it("settings carry network options sanitized like the backend (missing → defaults)", async () => {
    installMockBackend({ clock: "manual" });
    const s = await api.settingsGet();
    const none = { proxy: null, ipVersion: "auto", socketTimeoutS: null, retries: null };
    expect(s.network).toEqual(none);

    const saved = await api.settingsSet({
      ...s,
      network: {
        proxy: " SOCKS5://[::1]:1080 ",
        ipVersion: "v6",
        socketTimeoutS: 300,
        retries: 0,
      },
    });
    expect(saved.network).toEqual({
      proxy: "socks5://[::1]:1080",
      ipVersion: "v6",
      socketTimeoutS: 300,
      retries: 0,
    });

    // credentials, a path, out-of-range numbers and an unknown IP version all fall back
    for (const proxy of ["http://u:p@host:8080", "http://host:8080/path?q", "-x", "ftp://h"]) {
      const bad = await api.settingsSet({
        ...s,
        network: {
          proxy,
          ipVersion: "v5" as never,
          socketTimeoutS: 301,
          retries: 51,
        },
      });
      expect(bad.network).toEqual(none);
    }
    expect(JSON.stringify(getMockBackend()!.snapshot().settings)).not.toContain("u:p@");

    const old: Partial<Settings> = { ...s };
    delete old.network;
    expect(sanitizeSettings(old as Settings, s).network).toEqual(none);
  });

  it("bootMock seeds the clipboard from ?clipboard= without remembering it", async () => {
    window.localStorage.clear();
    const link = "https://vimeo.com/123456";
    window.history.replaceState(null, "", `/?clipboard=${encodeURIComponent(link)}`);
    bootMock();
    expect(await readText()).toBe(link);
    const stored = Object.keys(window.localStorage).map((k) => window.localStorage.getItem(k));
    expect(stored.join("\n")).not.toContain("vimeo");
    window.history.replaceState(null, "", "/");
  });
});
