// What each store does with its own runs is in the tests of its screen. Here, what they share.
import { afterEach, describe, expect, it, vi } from "vitest";
import { create } from "zustand";
import { makeRuns, stopWaiting, waitFor, type Run, type Runs, type WaitingRuns } from "../runs";

function place(list: () => Promise<Run[]> = async () => []) {
  const heard: string[] = [];
  const runs = makeRuns<Run>({
    what: "the runs",
    list,
    onUpdate: (run, prev) => heard.push(`store ${run.stage} after ${prev?.stage}`),
  });
  const store = create<Runs<Run> & WaitingRuns>((set, get) => ({
    ...runs.slice(set, get),
    waiting: {},
  }));
  runs.onChange((run, prev) => heard.push(`told ${run.stage} after ${prev?.stage}`));
  return { runs, store, heard };
}
const run = (runId: string, stage: string, itemId = 1): Run => ({ runId, itemId, stage });
const known = (store: ReturnType<typeof place>["store"]) =>
  Object.values(store.getState().byItem).map(({ runId, stage }) => `${runId} ${stage}`);

afterEach(() => vi.restoreAllMocks());

describe("the runs of a kind", () => {
  it("leave the list when they end well or are canceled, and stay when they fail", () => {
    const { store } = place();
    const { apply } = store.getState();
    apply(run("a", "working"));
    apply(run("b", "working", 2));
    apply(run("c", "working", 3));
    expect(known(store)).toEqual(["a working", "b working", "c working"]);
    apply(run("a", "done"));
    apply(run("b", "canceled", 2));
    apply(run("c", "error", 3));
    expect(known(store)).toEqual(["c error"]);
  });

  it("are told after the store has them, each one with how it was before", () => {
    const { store, heard } = place();
    store.getState().apply(run("a", "queued"));
    store.getState().apply(run("a", "working"));
    expect(heard).toEqual([
      "store queued after undefined",
      "told queued after undefined",
      "store working after queued",
      "told working after queued",
    ]);
  });

  it("don't lose the one that took the place of another when that one ends", () => {
    const { store, heard } = place();
    store.getState().apply(run("new", "working"));
    store.getState().apply(run("old", "canceled"));
    expect(known(store)).toEqual(["new working"]);
    expect(heard[heard.length - 1]).toBe("told canceled after undefined");
  });

  it("stop telling who is not listening any more", () => {
    const { runs, store } = place();
    const fn = vi.fn();
    const off = runs.onChange(fn);
    store.getState().apply(run("a", "queued"));
    off();
    store.getState().apply(run("a", "working"));
    expect(fn).toHaveBeenCalledTimes(1);
  });

  it("are read from ymd, and a failure keeps the ones there were", async () => {
    const list = vi.fn(async () => [run("a", "working"), run("b", "error", 2)]);
    const { store } = place(list);
    await store.getState().load();
    expect(known(store)).toEqual(["a working", "b error"]);
    const said = vi.spyOn(console, "error").mockImplementation(() => {});
    list.mockRejectedValueOnce(new Error("no"));
    await store.getState().load();
    expect(known(store)).toEqual(["a working", "b error"]);
    expect(said).toHaveBeenCalledWith("ymd: could not read the runs", expect.anything());
  });
});

describe("a run that waits for what it needs", () => {
  /** One whose installation ends when it is told. */
  function wait() {
    const { store } = place();
    store.getState().apply(run("a", "error"));
    let end = () => {};
    const went: boolean[] = [];
    const done = waitFor(
      run("a", "error"),
      { set: store.setState, get: store.getState },
      async (wanted) => {
        await new Promise<void>((resolve) => (end = resolve));
        went.push(wanted());
      },
    );
    return { store, done, went, end: () => end() };
  }

  it("waits until it ends, and is still wanted", async () => {
    const { store, done, went, end } = wait();
    expect(store.getState().waiting).toEqual({ 1: "a" });
    end();
    await done;
    expect(went).toEqual([true]);
    expect(store.getState().waiting).toEqual({});
  });

  it.each([
    [
      "given up",
      (s: ReturnType<typeof wait>["store"]) => stopWaiting(1, { set: s.setState, get: s.getState }),
    ],
    [
      "dismissed",
      (s: ReturnType<typeof wait>["store"]) => s.getState().apply(run("a", "canceled")),
    ],
    [
      "started again",
      (s: ReturnType<typeof wait>["store"]) => s.getState().apply(run("b", "working")),
    ],
  ])("is not wanted once it was %s", async (_how, change) => {
    const { store, done, went, end } = wait();
    change(store);
    end();
    await done;
    expect(went).toEqual([false]);
    expect(store.getState().waiting).toEqual({});
  });

  it("does not take away the wait of the one that came after it", async () => {
    const { store, done, end } = wait();
    store.setState({ waiting: { 1: "b" } });
    end();
    await done;
    expect(store.getState().waiting).toEqual({ 1: "b" });
  });

  it("stops waiting when it can't be installed, and says so", async () => {
    const { store } = place();
    const at = { set: store.setState, get: store.getState };
    const fails = waitFor(run("a", "error"), at, () => Promise.reject(new Error("offline")));
    await expect(fails).rejects.toThrow("offline");
    expect(store.getState().waiting).toEqual({});
  });
});
