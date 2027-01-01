import { describe, expect, it } from "vitest";
import { api } from "../../commands";
import { events } from "../../events";
import type { SingState } from "../../types";
import { installMockBackend } from "..";

async function start() {
  const be = installMockBackend({ clock: "manual", karaoke: "songs" });
  const { itemId } = be.snapshot().karaoke.songs.find((one) => one.title.includes("papel"))!;
  const heard: SingState[] = [];
  await events.onKaraokeSing((state) => heard.push(state));
  const after = async <T>(asked: Promise<T>, ms = 100) => {
    // Who rejects is looked at later.
    asked.catch(() => {});
    await be.manualClock.advanceAsync(ms);
    return asked;
  };
  const key = async () => (await api.karaokeSongs()).find((one) => one.itemId === itemId)?.key;
  const sing = async () => {
    const request = { itemId, music: 1, voice: 1, turn: null, after: null };
    const { runId } = await after(api.karaokeSing(request), 1000);
    return runId;
  };
  return { be, itemId, heard, after, key, sing };
}

describe("mock backend: the key of a song", () => {
  it("is the original until it is changed, and stays when it is prepared again", async () => {
    const { itemId, after, key } = await start();
    expect(await key()).toBe(0);
    await after(api.karaokeSetKey(itemId, -4));
    expect(await key()).toBe(-4);
    const ready: string[] = [];
    await events.onKaraokePrep((run) => ready.push(run.stage));
    await api.karaokePrepare({ itemId, lyrics: { kind: "pasted", text: "la la\nle le" } });
    await after(Promise.resolve(), 60_000);
    expect(ready.pop()).toBe("done");
    expect(await key()).toBe(-4);
  });

  it("is a whole number up to six, of a song that is prepared", async () => {
    const { itemId, after, key } = await start();
    for (const wrong of [7, -7, 0.5, Number.NaN]) {
      await expect(after(api.karaokeSetKey(itemId, wrong))).rejects.toMatchObject({
        code: "unknown",
      });
    }
    await expect(after(api.karaokeSetKey(-1, 1))).rejects.toMatchObject({ code: "song_damaged" });
    expect(await key()).toBe(0);
  });

  it("is said again by the program where it was, only if it plays and is another", async () => {
    const { be, itemId, heard, after, sing } = await start();
    await after(api.karaokeSetKey(itemId, 2));
    const runId = await sing();
    expect(be.snapshot().karaoke.sounds).toBe(2);
    await after(api.karaokeOrder(runId, { do: "play", microphone: false }), 500);
    await api.karaokeOrder(runId, { do: "pause" });
    const paused = heard.length;
    await after(api.karaokeSetKey(itemId, 3));
    expect(be.snapshot().karaoke.sounds).toBe(3);
    expect(heard).toHaveLength(paused);
    await api.karaokeOrder(runId, { do: "play", microphone: false });
    await after(api.karaokeSetKey(itemId, 3), 50);
    const { ms } = heard[heard.length - 1];
    await after(api.karaokeSetKey(itemId, -1), 20);
    expect(be.snapshot().karaoke.sounds).toBe(-1);
    const last = heard[heard.length - 1];
    expect(last.phase).toBe("playing");
    expect(last.ms - ms).toBeLessThanOrEqual(100);
  });
});
