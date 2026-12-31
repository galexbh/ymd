import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { nextChange, partsOf, useMinutes, useSeconds } from "../left";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());
const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms).then(() => {}));

describe("the time that is left", () => {
  it("counts the part that began, and says when there is one less", () => {
    expect([1, 1000, 1001, 0, -5].map((ms) => partsOf(ms, 1000))).toEqual([1, 1, 2, 0, 0]);
    for (const ms of [1, 999, 1000, 1001, 2500]) {
      expect(partsOf(ms - nextChange(ms, 1000), 1000)).toBe(partsOf(ms, 1000) - 1);
      expect(partsOf(ms - nextChange(ms, 1000) + 1, 1000)).toBe(partsOf(ms, 1000));
    }
  });

  it("wakes up once a minute, and not after the end", async () => {
    const drawn = vi.fn();
    const until = Date.now() + 2.5 * 60_000;
    const { result } = renderHook(() => {
      drawn();
      return useMinutes(until);
    });
    expect(result.current).toBe(3);
    const before = drawn.mock.calls.length;
    await wait(29_000);
    expect(drawn).toHaveBeenCalledTimes(before);
    await wait(2000);
    expect(result.current).toBe(2);
    await wait(120_000);
    expect(result.current).toBe(0);
    expect(drawn).toHaveBeenCalledTimes(before + 3);
    expect(vi.getTimerCount()).toBe(0);
  });

  it("counts the seconds of a place that waits, and nothing without one", async () => {
    const { result, rerender } = renderHook(({ until }) => useSeconds(until), {
      initialProps: { until: null as number | null },
    });
    expect(result.current).toBeNull();
    expect(vi.getTimerCount()).toBe(0);
    rerender({ until: Date.now() + 3000 });
    expect(result.current).toBe(3);
    await wait(1100);
    expect(result.current).toBe(2);
    rerender({ until: null });
    expect(result.current).toBeNull();
    expect(vi.getTimerCount()).toBe(0);
  });

  it("is not said until it is known", () => {
    expect(renderHook(() => useMinutes(0)).result.current).toBeNull();
  });
});
