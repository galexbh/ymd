import { afterEach, describe, expect, it, vi } from "vitest";
import { api } from "../../commands";
import { events } from "../../events";
import type { SingState } from "../../types";
import { installMockBackend } from "..";

afterEach(() => vi.useRealTimers());

describe("mock backend: a song that plays", () => {
  it("does not last longer in a computer that is busy", async () => {
    vi.useFakeTimers();
    const be = installMockBackend({ clock: "real", karaoke: "songs" });
    const { itemId } = be.snapshot().karaoke.songs.find((one) => one.title.includes("papel"))!;
    const heard: SingState[] = [];
    await events.onKaraokeSing((state) => heard.push(state));
    const voices: number[] = [];
    await events.onKaraokeVoice((voice) => voices.push(voice.ms));
    const turn = { name: "Ana", difficulty: "normal", microphone: null, delay: 0 } as const;
    const request = { itemId, music: 1, voice: 1, turn: { ...turn, clean: true }, after: null };
    const asked = api.karaokeSing(request);
    await vi.advanceTimersByTimeAsync(1000);
    const { runId } = await asked;
    await api.karaokeOrder(runId, { do: "play", microphone: true });
    await vi.advanceTimersByTimeAsync(300);
    const before = heard.length;
    const { ms } = heard[before - 1];
    // The next moment comes a second late.
    vi.setSystemTime(Date.now() + 1000);
    await vi.advanceTimersByTimeAsync(100);
    expect(heard).toHaveLength(before + 1);
    expect(heard[before].ms).toBe(ms + 1100);
    // What was sung meanwhile comes with it, in its order.
    expect(voices).toEqual([...voices].sort((a, b) => a - b));
    expect(voices.filter((at) => at > ms).length).toBeGreaterThan(30);
    await vi.advanceTimersByTimeAsync(100);
    expect(heard[before + 1].ms).toBe(ms + 1200);
  });
});
