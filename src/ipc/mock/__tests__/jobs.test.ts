import { describe, expect, it, vi } from "vitest";
import { api } from "../../commands";
import { events } from "../../events";
import type { EnqueueRequest, Job } from "../../types";
import { MAX_FINISHED_JOBS, installMockBackend, type MockBackendOptions } from "..";

const VIDEO = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
const PLAYLIST = "https://www.youtube.com/playlist?list=PLabc123";

function req(
  url: string,
  presetId = "mp4-1080",
  extra: Partial<EnqueueRequest> = {},
): EnqueueRequest {
  return {
    url,
    presetId,
    playlistItems: null,
    outputDir: null,
    videoPassword: null,
    twofactor: null,
    clip: null,
    album: null,
    title: null,
    thumbnail: null,
    ...extra,
  };
}

function setup(opts: MockBackendOptions = {}) {
  const be = installMockBackend({ clock: "manual", ...opts });
  const updates: Job[] = [];
  const removed: string[] = [];
  return {
    be,
    clock: be.manualClock,
    updates,
    removed,
    async listen() {
      await events.onJobUpdate((j) => updates.push(j));
      await events.onJobRemoved((id) => removed.push(id));
    },
  };
}

describe("mock backend — jobs", () => {
  it("video job goes queued → downloading → merging → done and lands in history", async () => {
    const t = setup();
    await t.listen();
    const next = await api.jobsNextSeq();
    const job = await api.enqueue(req(VIDEO));
    // accession numbers continue from the archive
    expect(job.seq).toBe(next);
    expect(next).toBe(Math.max(...t.be.snapshot().history.map((h) => h.seq ?? 0)) + 1);
    expect(await api.jobsNextSeq()).toBe(next + 1);
    expect(job.kind).toBe("video");
    expect(job.outputDir).toBe("C:\\Users\\ana\\Videos");

    await t.clock.advanceAsync(60_000, 250);

    const stages = [...new Set(t.updates.filter((u) => u.id === job.id).map((u) => u.stage))];
    expect(stages).toEqual(["queued", "downloading", "merging", "done"]);

    const downloading = t.updates.filter((u) => u.stage === "downloading" && u.speed !== null);
    expect(downloading.length).toBeGreaterThan(4);
    for (const u of downloading) {
      expect(u.speed).toBeGreaterThan(1_000_000);
      expect(u.eta).toBeGreaterThanOrEqual(0);
      expect(u.downloadedBytes).toBeLessThanOrEqual(u.totalBytes!);
    }
    const progress = downloading.map((u) => u.progress);
    expect([...progress].sort((a, b) => a - b)).toEqual(progress);

    const [done] = await api.jobsList();
    expect(done.stage).toBe("done");
    expect(done.progress).toBe(1);
    expect(done.filepath).toMatch(/^C:\\Users\\ana\\Videos\\.+\.mp4$/);
    expect(done.finishedAt).not.toBeNull();

    const page = await api.historyQuery({
      search: null,
      kind: null,
      album: null,
      limit: 1,
      offset: 0,
    });
    expect(page.items[0].filepath).toBe(done.filepath);
  });

  it("emits updates at ~4 Hz while downloading", async () => {
    const t = setup();
    await t.listen();
    await api.enqueue(req(VIDEO));
    await t.clock.advanceAsync(2000, 250);
    const ticks = t.updates.filter((u) => u.stage === "downloading" && u.speed !== null);
    expect(ticks.length).toBe(8);
  });

  it("audio job uses postprocessing instead of merging", async () => {
    const t = setup();
    await t.listen();
    const job = await api.enqueue(req(VIDEO, "mp3-320"));
    expect(job.outputDir).toBe("C:\\Users\\ana\\Music");
    await t.clock.advanceAsync(60_000, 250);
    const stages = [...new Set(t.updates.map((u) => u.stage))];
    expect(stages).toEqual(["queued", "downloading", "postprocessing", "done"]);
    const [done] = await api.jobsList();
    expect(done.filepath).toMatch(/\.mp3$/);
  });

  it.each([
    ["https://www.youtube.com/watch?v=bot123", "bot_check"],
    ["https://www.youtube.com/watch?v=private1", "private"],
  ] as const)("%s fails with %s", async (url, code) => {
    const t = setup();
    const job = await api.enqueue(req(url));
    await t.clock.advanceAsync(2000, 250);
    const [failed] = await api.jobsList();
    expect(failed.id).toBe(job.id);
    expect(failed.stage).toBe("error");
    expect(failed.error?.code).toBe(code);
    expect(failed.error?.detail).toMatch(/ERROR/);
  });

  it("cancel stops a running job, retry re-queues it, remove/clear emit job://removed", async () => {
    const t = setup();
    await t.listen();
    const a = await api.enqueue(req(VIDEO));
    await t.clock.advanceAsync(1000, 250);
    await api.jobCancel(a.id);
    let [job] = await api.jobsList();
    expect(job.stage).toBe("canceled");
    expect(job.speed).toBeNull();

    const n = t.updates.length;
    await t.clock.advanceAsync(5000, 250);
    expect(t.updates.length).toBe(n); // no more ticks after cancel

    const retried = await api.jobRetry(a.id);
    expect(retried.stage).toBe("queued");
    [job] = await api.jobsList();
    expect(job.stage).toBe("downloading");

    await expect(api.jobRemove(a.id)).rejects.toMatchObject({ code: "unknown" });
    await api.jobCancel(a.id);
    await api.jobRemove(a.id);
    expect(t.removed).toEqual([a.id]);
    expect(await api.jobsList()).toEqual([]);

    const b = await api.enqueue(req("https://www.youtube.com/watch?v=bot1"));
    const c = await api.enqueue(req(VIDEO, "mp3-320"));
    await t.clock.advanceAsync(1000, 250);
    expect(await api.jobsClearFinished()).toEqual([b.id]);
    expect((await api.jobsList()).map((j) => j.id)).toEqual([c.id]);
  });

  it("retry is rejected for jobs that are not finished; unknown ids reject", async () => {
    const t = setup();
    const a = await api.enqueue(req(VIDEO));
    await expect(api.jobRetry(a.id)).rejects.toMatchObject({ code: "unknown" });
    await expect(api.jobCancel("nope")).rejects.toMatchObject({ code: "unknown" });
    t.be.dispose();
  });

  it("respects settings.concurrency and starts queued jobs when a slot frees", async () => {
    const t = setup({ settings: { concurrency: 2 } as MockBackendOptions["settings"] });
    for (let i = 0; i < 4; i++) await api.enqueue(req(`${VIDEO}&i=${i}`));
    await t.clock.advanceAsync(300, 100);
    let stages = (await api.jobsList()).map((j) => j.stage);
    expect(stages).toEqual(["downloading", "downloading", "queued", "queued"]);

    const [first] = await api.jobsList();
    await api.jobCancel(first.id);
    stages = (await api.jobsList()).map((j) => j.stage);
    expect(stages).toEqual(["canceled", "downloading", "downloading", "queued"]);
  });

  it("pauses without starting others, and resumes at the front from where it was", async () => {
    const t = setup({ settings: { concurrency: 1 } });
    await t.listen();
    const first = await api.enqueue(req(VIDEO));
    const second = await api.enqueue(req(`${VIDEO}2`));
    const third = await api.enqueue(req(`${VIDEO}3`));
    await t.clock.advanceAsync(1000, 250);
    await api.jobsPause([first.id, second.id]);
    const stages = async () => (await api.jobsList()).map((j) => j.stage);
    expect(await stages()).toEqual(["paused", "paused", "downloading"]);
    const [paused] = await api.jobsList();
    expect(paused).toMatchObject({ speed: null, eta: null, finishedAt: null });
    expect(paused.downloadedBytes).toBeGreaterThan(0);

    const fourth = await api.enqueue(req(`${VIDEO}4`));
    const back = await api.jobsResume([second.id, first.id]);
    expect(back.map((j) => j.id)).toEqual([first.id, second.id]);
    expect(await stages()).toEqual(["queued", "queued", "downloading", "queued"]);
    await t.clock.advanceAsync(120_000, 250);
    const done = t.updates.filter((u) => u.stage === "done").map((u) => u.id);
    expect(done).toEqual([third.id, first.id, second.id, fourth.id]);
    // it never went back to zero
    const bytes = t.updates.filter((u) => u.id === first.id).map((u) => u.downloadedBytes ?? 0);
    expect(bytes).toEqual([...bytes].sort((a, b) => a - b));

    // a paused download is unfinished when ymd closes, and canceling one ends it
    const last = await api.enqueue(req(`${VIDEO}5`));
    await api.jobsPause([last.id]);
    await api.jobCancel(last.id);
    expect((await stages()).pop()).toBe("canceled");
    await api.jobsPause([last.id, "missing"]);
    expect((await stages()).pop()).toBe("canceled");
    expect(await api.jobsResume([last.id])).toEqual([]);
    const kept = await api.enqueue(req(`${VIDEO}6`));
    await api.jobsPause([kept.id]);
    t.be.simulateRestart();
    expect((await api.jobsPending()).map((p) => p.id)).toEqual([kept.id]);
  });

  it("playlist job walks through the selected entries", async () => {
    const t = setup();
    await t.listen();
    const probe = await api.probe(PLAYLIST);
    expect(probe.kind).toBe("playlist");
    expect(probe.entries).toHaveLength(12);
    const job = await api.enqueue(req(PLAYLIST, "mp3-320", { playlistItems: [2, 5, 7] }));
    expect(job.playlistCount).toBe(3);
    await t.clock.advanceAsync(120_000, 250);
    const indexes = new Set(t.updates.map((u) => u.playlistIndex));
    expect(indexes).toEqual(new Set([1, 2, 3]));
    const page = await api.historyQuery({
      search: null,
      kind: "audio",
      album: null,
      limit: 3,
      offset: 0,
    });
    expect(page.items.map((i) => i.title).sort()).toEqual(
      [probe.entries[1].title, probe.entries[4].title, probe.entries[6].title].sort(),
    );
  });

  it("says which downloads the catalog could not store; they are done all the same", async () => {
    const t = setup();
    const before = t.be.snapshot().history.length;
    t.be.setCatalogFull(true);
    await api.enqueue(req(VIDEO));
    await t.clock.advanceAsync(60_000, 250);
    t.be.setCatalogFull(false);
    await api.enqueue(req("https://vimeo.com/76979871"));
    await t.clock.advanceAsync(60_000, 250);
    const jobs = (await api.jobsList()).sort((a, b) => a.seq - b.seq);
    expect(jobs.map((j) => [j.stage, j.notFiled])).toEqual([
      ["done", true],
      ["done", false],
    ]);
    expect(jobs[0].filepath).not.toBeNull();
    expect(t.be.snapshot().history).toHaveLength(before + 1);
  });

  it("enqueue validates the preset and requires yt-dlp", async () => {
    setup();
    await expect(api.enqueue(req(VIDEO, "missing"))).rejects.toMatchObject({ code: "unknown" });
    installMockBackend({ clock: "manual", scenario: "first-run" });
    await expect(api.enqueue(req(VIDEO))).rejects.toMatchObject({ code: "binary_missing" });
  });

  it("works with vi fake timers and the real clock (speed factor)", async () => {
    vi.useFakeTimers();
    installMockBackend({ speed: 10 });
    await api.enqueue(req(VIDEO, "mp3-320"));
    await vi.advanceTimersByTimeAsync(10_000);
    const [job] = await api.jobsList();
    expect(job.stage).toBe("done");
  });
});

describe("mock backend — probe", () => {
  it("returns a realistic video with an offline thumbnail", async () => {
    setup();
    const p = await api.probe(`  ${VIDEO}  `);
    expect(p.kind).toBe("video");
    expect(p.id).toBe("dQw4w9WgXcQ");
    expect(p.title.length).toBeGreaterThan(5);
    expect(p.uploader).toBeTruthy();
    expect(p.duration).toBeGreaterThan(0);
    expect(p.thumbnail).toMatch(/^data:image\/svg\+xml/);
    expect(p.formats.length).toBeGreaterThan(2);
    expect(p.maxHeight).toBeGreaterThanOrEqual(720);
  });

  it("is deterministic per URL", async () => {
    setup();
    expect(await api.probe(VIDEO)).toEqual(await api.probe(VIDEO));
  });

  it.each([
    ["not a url", "unsupported_url"],
    ["https://www.youtube.com/watch?v=notfound", "unavailable"],
    ["https://offline.example.com/x", "network"],
    ["https://www.youtube.com/watch?v=ratelimit", "rate_limited"],
  ] as const)("%s rejects with %s", async (url, code) => {
    setup();
    await expect(api.probe(url)).rejects.toMatchObject({ code });
  });

  it("honours probe delays", async () => {
    const t = setup({ delays: { probe: 900 } });
    let done = false;
    const p = api.probe(VIDEO).then(() => (done = true));
    await t.clock.advanceAsync(800);
    expect(done).toBe(false);
    await t.clock.advanceAsync(200);
    await p;
    expect(done).toBe(true);
  });
  it("filed history rows carry the accession number and preset id; search finds them by number", async () => {
    const t = setup();
    const job = await api.enqueue(req(VIDEO));
    await t.clock.advanceAsync(60_000, 250);
    const page = await api.historyQuery({
      search: String(job.seq).padStart(6, "0"),
      kind: null,
      album: null,
      limit: 10,
      offset: 0,
    });
    expect(page.items).toHaveLength(1);
    expect(page.items[0]).toMatchObject({ seq: job.seq, presetId: "mp4-1080" });
    const bare = await api.historyQuery({
      search: String(job.seq),
      kind: null,
      album: null,
      limit: 10,
      offset: 0,
    });
    expect(bare.items[0].seq).toBe(job.seq);
  });

  it("an outdated system yt-dlp reports an update and still downloads", async () => {
    setup({ scenario: "system-outdated" });
    const r = await api.depsReport(false);
    const y = r.deps.find((d) => d.id === "ytdlp")!;
    expect(y).toMatchObject({ state: "system", version: "2026.03.17", updateAvailable: true });
    expect((await api.probe(VIDEO)).kind).toBe("video");
  });
});

describe("mock backend — speed limit and scheduled start", () => {
  it("limitRateMbps caps the simulated speed and is sanitized to 1..=1000", async () => {
    const t = setup({ settings: { limitRateMbps: 1 } });
    await t.listen();
    await api.enqueue(req(VIDEO));
    await t.clock.advanceAsync(5_000, 250);
    const speeds = t.updates.map((u) => u.speed).filter((v): v is number => v !== null);
    expect(speeds.length).toBeGreaterThan(4);
    for (const v of speeds) expect(v).toBeLessThanOrEqual(1024 * 1024);

    const s = await api.settingsGet();
    for (const [raw, want] of [
      [20, 20],
      [0, null],
      [1001, null],
      [2.5, null],
      [null, null],
    ] as const) {
      const saved = await api.settingsSet({ ...s, limitRateMbps: raw });
      expect(saved.limitRateMbps).toBe(want);
    }
  });

  it("holds queued jobs until the scheduled instant, then starts them", async () => {
    const t = setup();
    await t.listen();
    const schedules: (string | null)[] = [];
    await events.onQueueSchedule((s) => schedules.push(s.startAt));
    const at = new Date(t.clock.now() + 60_000).toISOString();
    const stored = await api.queueSchedule(at);
    expect(stored).toBe(at.replace(/\.\d{3}Z$/, "Z"));
    expect(await api.queueScheduleGet()).toBe(stored);
    expect(t.be.snapshot().queueStartAt).toBe(stored);

    const job = await api.enqueue(req(VIDEO));
    await t.clock.advanceAsync(59_000, 1_000);
    expect((await api.jobsList())[0].stage).toBe("queued");

    await t.clock.advanceAsync(1_000);
    expect((await api.jobsList())[0].stage).toBe("downloading");
    expect(await api.queueScheduleGet()).toBeNull();
    expect(schedules).toEqual([stored, null]);
    expect(t.updates.some((u) => u.id === job.id && u.stage === "downloading")).toBe(true);
  });

  it("clearing starts now, replacing supersedes the timer, past or bad times", async () => {
    const t = setup();
    await api.queueSchedule(new Date(t.clock.now() + 10_000).toISOString());
    await api.enqueue(req(VIDEO));
    // replaced by a later time: the first timer must not start the queue
    await api.queueSchedule(new Date(t.clock.now() + 3_600_000).toISOString());
    await t.clock.advanceAsync(20_000, 1_000);
    expect((await api.jobsList())[0].stage).toBe("queued");
    // «Empezar ahora»
    expect(await api.queueSchedule(null)).toBeNull();
    expect((await api.jobsList())[0].stage).toBe("downloading");
    // a time that already passed is «now»
    expect(await api.queueSchedule(new Date(t.clock.now() - 1_000).toISOString())).toBeNull();
    await expect(api.queueSchedule("tonight")).rejects.toMatchObject({ code: "unknown" });
  });
});

describe("mock backend — resume after restart", () => {
  it("simulateRestart turns unfinished jobs into pending rows and empties the list", async () => {
    const t = setup({ settings: { concurrency: 1 } });
    await t.listen();
    expect(await api.jobsPending()).toEqual([]);
    const done = await api.enqueue(req(VIDEO));
    await t.clock.advanceAsync(60_000, 250);
    const running = await api.enqueue(req(PLAYLIST, "mp3-320", { playlistItems: [2, 3] }));
    const locked = await api.enqueue(req(VIDEO, "best", { videoPassword: "placeholder-pw" }));
    const coded = await api.enqueue(req(VIDEO, "best", { twofactor: "123456" }));
    await t.clock.advanceAsync(500, 250);
    expect((await api.jobsList()).find((j) => j.id === running.id)?.stage).toBe("downloading");

    const rows = t.be.simulateRestart();
    expect(rows.map((p) => p.id)).toEqual([running.id, locked.id, coded.id]);
    expect(await api.jobsList()).toEqual([]);
    expect(t.removed).toEqual(expect.arrayContaining([done.id, running.id, locked.id, coded.id]));
    const pending = await api.jobsPending();
    expect(pending).toEqual(rows);
    expect(pending[0]).toMatchObject({
      seq: running.seq,
      playlistItems: [2, 3],
      kind: "audio",
      needsSecret: false,
    });
    expect(pending.slice(1).every((p) => p.needsSecret)).toBe(true);
    // secrets are flagged, never kept
    expect(JSON.stringify(t.be.snapshot().pending)).not.toMatch(/placeholder-pw|123456/);

    // nothing runs on its own
    await t.clock.advanceAsync(5_000, 250);
    expect(await api.jobsList()).toEqual([]);
  });

  it("resume keeps id and number, skips secret-needing rows; discard forgets", async () => {
    const t = setup({ settings: { concurrency: 1 } });
    const a = await api.enqueue(req(VIDEO));
    const b = await api.enqueue(req(VIDEO, "best", { videoPassword: "x" }));
    t.be.simulateRestart();
    const next = await api.jobsNextSeq();

    const resumed = await api.jobsResume([a.id, b.id, "nope"]);
    expect(resumed.map((j) => [j.id, j.seq, j.createdAt])).toEqual([[a.id, a.seq, a.createdAt]]);
    expect((await api.jobsPending()).map((p) => p.id)).toEqual([b.id]);
    // a second resume of the same row is a no-op
    expect(await api.jobsResume([a.id])).toEqual([]);
    await t.clock.advanceAsync(60_000, 250);
    expect((await api.jobsList()).find((j) => j.id === a.id)?.stage).toBe("done");
    // numbering is not disturbed
    expect((await api.enqueue(req(VIDEO))).seq).toBe(next);

    await api.jobsDiscardPending([b.id]);
    expect(await api.jobsPending()).toEqual([]);
  });

  it("evicts the oldest finished jobs beyond MAX_FINISHED_JOBS with job://removed", async () => {
    const t = setup();
    await t.listen();
    const ids: string[] = [];
    for (let i = 0; i < MAX_FINISHED_JOBS + 2; i++) {
      const j = await api.enqueue(req(VIDEO));
      ids.push(j.id);
      await api.jobCancel(j.id);
    }
    // a live job is never evicted
    const live = await api.enqueue(req(VIDEO));
    await t.clock.advanceAsync(0);
    expect(t.removed).toEqual([ids[0], ids[1]]);
    const list = await api.jobsList();
    expect(list).toHaveLength(MAX_FINISHED_JOBS + 1);
    expect(list.some((j) => j.id === live.id)).toBe(true);
    expect(list.some((j) => j.id === ids[0])).toBe(false);
  });
});

describe("mock backend — time range (clip)", () => {
  it("validates the range like the backend", async () => {
    setup();
    const bad: Partial<EnqueueRequest>[] = [
      { clip: { start: 10, end: 3 } },
      { clip: { start: 5, end: 5 } },
      { clip: { start: -1, end: 5 } },
      { clip: { start: Number.NaN, end: 5 } },
    ];
    for (const extra of bad) {
      await expect(api.enqueue(req(VIDEO, "mp4-1080", extra))).rejects.toMatchObject({
        code: "unknown",
        detail: expect.stringContaining("invalid time range"),
      });
    }
    await expect(
      api.enqueue(req(PLAYLIST, "mp4-1080", { clip: { start: 0, end: 5 }, playlistItems: [] })),
    ).rejects.toMatchObject({ detail: expect.stringContaining("playlist") });
    expect(await api.jobsList()).toEqual([]);
  });

  it("names a file by its title, and keeps the id when another file has that name", async () => {
    const t = setup({ settings: { concurrency: 1 } });
    const files: string[] = [];
    for (const preset of ["mp4-1080", "mp4-720"]) {
      const job = await api.enqueue(req(VIDEO, preset));
      await t.clock.advanceAsync(60_000, 250);
      files.push((await api.jobsList()).find((j) => j.id === job.id)!.filepath!);
    }
    expect(files[0]).toMatch(/[^\]]\.mp4$/);
    expect(files[1]).toMatch(/ \[[\w-]{11}\]\.mp4$/);
    expect(files[1].replace(/ \[[\w-]{11}\]/, "")).toBe(files[0]);
  });

  it("keeps the clip on the job, in the file name and through a restart", async () => {
    const t = setup({ settings: { concurrency: 1 } });
    const clip = { start: 90, end: 165.5 };
    const done = await api.enqueue(req(VIDEO, "mp4-1080", { clip }));
    expect(done.clip).toEqual(clip);
    await t.clock.advanceAsync(60_000, 250);
    const finished = (await api.jobsList()).find((j) => j.id === done.id)!;
    expect(finished.stage).toBe("done");
    expect(finished.filepath).toMatch(/ \[1\.30-2\.45\]\.mp4$/);

    const later = await api.enqueue(req(VIDEO, "mp3-320", { clip: { start: 3725, end: 3730 } }));
    const [row] = t.be.simulateRestart();
    expect(row).toMatchObject({ id: later.id, clip: { start: 3725, end: 3730 } });
    const [resumed] = await api.jobsResume([later.id]);
    expect(resumed.clip).toEqual({ start: 3725, end: 3730 });
    await t.clock.advanceAsync(60_000, 250);
    const file = (await api.jobsList()).find((j) => j.id === later.id)!.filepath;
    expect(file).toMatch(/ \[1\.02\.05-1\.02\.10\]\.mp3$/);
  });
});
