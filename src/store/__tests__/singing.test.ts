import { beforeEach, describe, expect, it } from "vitest";
import { installMockBackend, type MockBackend } from "../../ipc/mock";
import {
  LAG_MAX,
  NAME_MAX,
  delayOf,
  isClean,
  isDeaf,
  isEarKnown,
  lagOf,
  microphoneOf,
  resetSingingStore,
  turnOf,
  useSinging,
} from "../singing";

const KEY = "ymd.karaokeSinging";
const st = () => useSinging.getState();
const kept = () => JSON.parse(localStorage.getItem(KEY)!) as Record<string, unknown>;

beforeEach(() => {
  localStorage.clear();
  resetSingingStore();
});

describe("who sings", () => {
  it("is from one to four, and somebody always does", () => {
    st().dismiss(0);
    expect(st().cast).toEqual([""]);
    for (let i = 0; i < 5; i++) st().invite();
    expect(st().cast).toHaveLength(4);
    st().setName(1, "Luis".padEnd(60, "o"));
    expect(st().cast[1]).toHaveLength(NAME_MAX);
    st().dismiss(0);
    expect(st().cast[0]).toMatch(/^Luis/);
  });

  it("is remembered once they sing, the last ones first and each one once", () => {
    st().setName(0, " Ana ");
    st().invite("Luis");
    st().invite();
    expect(st().known).toEqual([]);
    st().remember();
    expect(st().cast).toEqual(["Ana", "Luis", ""]);
    st().dismiss(0);
    st().setName(0, "Sam");
    st().remember();
    expect(kept()).toMatchObject({ cast: ["Sam", ""], known: ["Sam", "Ana", "Luis"] });
    resetSingingStore();
    expect(st().cast).toEqual(["Sam", ""]);
  });
});

describe("the microphone", () => {
  it("gives way to the one of the system when it is not connected", async () => {
    const be = installMockBackend({ karaoke: "songs" });
    st().choose({ microphone: "mic:laptop" });
    expect(microphoneOf(st())).toBe("mic:laptop");
    await st().loadDevices();
    expect(turnOf(st(), "Ana")).toEqual({
      name: "Ana",
      difficulty: "normal",
      microphone: "mic:laptop",
      delay: 0,
      clean: true,
    });
    be.karaoke.setDevices({ microphones: [{ id: "mic:new", name: "Otro", default: true }] });
    await st().loadDevices();
    expect(microphoneOf(st())).toBeNull();
    // It is still the one that was chosen, for when it comes back.
    expect(kept()).toMatchObject({ microphone: "mic:laptop" });
  });

  it("without one, or without wanting it, nobody has a turn", async () => {
    const be = installMockBackend({ karaoke: "songs" });
    expect(isDeaf(st())).toBe(false);
    be.karaoke.setDevices({ microphones: [] });
    await st().loadDevices();
    expect(isDeaf(st())).toBe(true);
    expect(turnOf(st(), "Ana")).toBeNull();
    be.karaoke.setDevices({ microphones: [{ id: "mic:new", name: "Otro", default: true }] });
    await st().loadDevices();
    expect(turnOf(st(), "Ana")).not.toBeNull();
    st().choose({ scored: false });
    expect(turnOf(st(), "Ana")).toBeNull();
  });
});

describe("the characters", () => {
  const looks = () => st().characters;

  it("each one has theirs, and they go with their name", () => {
    st().setName(0, "Ana");
    st().invite("Luis");
    st().setCharacter(1, "kiri");
    expect(looks()).toEqual([null, "kiri"]);
    st().remember();
    st().dismiss(1);
    expect(looks()).toEqual([null]);
    // The same name, in another place: they are who they were.
    st().setName(0, "Luis");
    expect(looks()).toEqual(["kiri"]);
    st().invite("Ana");
    expect(looks()[1] ?? null).toBeNull();
    expect(kept()).toMatchObject({ looks: { Luis: "kiri" } });
  });

  it("the ones of names that are forgotten are forgotten too", () => {
    for (let i = 0; i < 30; i++) {
      st().setName(0, `Persona ${i}`);
      st().setCharacter(0, "amate");
      st().remember();
    }
    expect(Object.keys(st().looks).sort()).toEqual([...st().known].sort());
  });

  it("a name can be like something that every object has", () => {
    st().setName(0, "constructor");
    expect(looks()[0] ?? null).toBeNull();
    st().remember();
    expect(st().looks).toEqual({});
  });
});

it("there is a stage unless somebody says no", () => {
  expect(st().stage).toBe(true);
  st().choose({ stage: false });
  expect(kept()).toMatchObject({ stage: false });
  resetSingingStore();
  expect(st().stage).toBe(false);
});

describe("which stage", () => {
  const stored = (kept: object) => {
    localStorage.setItem(KEY, JSON.stringify(kept));
    resetSingingStore();
    return [st().stage, st().venue];
  };

  it("is remembered", () => {
    expect(st().venue).toBeNull();
    st().choose({ venue: "patio" });
    resetSingingStore();
    expect(st().venue).toBe("patio");
  });

  it("who sang without one before there were several still does", () => {
    expect(stored({ stage: false })).toEqual([false, null]);
  });

  it("is a name, or nothing", () => {
    expect(stored({ venue: { id: "patio" } })).toEqual([true, null]);
    expect(stored({ venue: "x".repeat(500) })).toEqual([true, null]);
  });
});

describe("the delay", () => {
  it("belongs to the devices", async () => {
    const be = installMockBackend({ karaoke: "songs" });
    await st().loadDevices();
    st().setLag(150);
    // By ear, a voice is as late as the sound; until it is measured.
    expect(delayOf(st())).toBe(150);
    st().setDelay(212);
    expect([lagOf(st()), delayOf(st())]).toEqual([150, 212]);
    st().choose({ microphone: "mic:laptop" });
    expect(delayOf(st())).toBe(150);
    be.karaoke.setDevices({ outputs: [{ id: "out:laptop", name: "Parlantes", default: true }] });
    await st().loadDevices();
    expect([lagOf(st()), delayOf(st())]).toEqual([0, 0]);
    expect(kept()).toMatchObject({
      lags: { "out:headset": 150 },
      delays: { "mic:headset|out:headset": 212 },
    });
    st().setLag(-LAG_MAX);
    expect(delayOf(st())).toBe(-500);
  });

  it("set before there was a microphone is for everything", async () => {
    localStorage.setItem("ymd.karaokeLag", "250");
    resetSingingStore();
    installMockBackend({ karaoke: "songs" });
    await st().loadDevices();
    expect(lagOf(st())).toBe(250);
    st().setLag(100);
    expect(lagOf(st())).toBe(100);
  });
});

describe("the noise", () => {
  const plugs = async (be: MockBackend, ids: string[]) => {
    const microphones = ids.map((id, i) => ({ id, name: id, default: i === 0 }));
    be.karaoke.setDevices({ microphones });
    await st().loadDevices();
  };

  it("is taken out of each microphone, unless somebody said no for that one", async () => {
    installMockBackend({ karaoke: "songs" });
    await st().loadDevices();
    st().choose({ microphone: "mic:laptop" });
    expect(isClean(st())).toBe(true);
    st().setClean(false);
    expect(turnOf(st(), "Ana")).toMatchObject({ microphone: "mic:laptop", clean: false });
    st().choose({ microphone: "mic:headset" });
    expect(turnOf(st(), "Ana")).toMatchObject({ clean: true });
    st().choose({ microphone: "mic:laptop" });
    resetSingingStore();
    expect(isClean(st())).toBe(false);
    expect(kept()).toMatchObject({ noisy: ["mic:laptop"] });
    st().setClean(true);
    expect(isClean(st())).toBe(true);
    expect(kept()).toMatchObject({ noisy: [] });
  });

  it("is of the device that the system uses now, and not of «the one of the system»", async () => {
    const be = installMockBackend({ karaoke: "songs" });
    await plugs(be, ["mic:headset", "mic:laptop"]);
    st().setClean(false);
    expect(kept()).toMatchObject({ microphone: null, noisy: ["mic:headset"] });
    // It is the same one when it is chosen by its name.
    st().choose({ microphone: "mic:headset" });
    expect(isClean(st())).toBe(false);
    st().choose({ microphone: null });
    await plugs(be, ["mic:laptop", "mic:headset"]);
    expect(isClean(st())).toBe(true);
    await plugs(be, ["mic:headset", "mic:laptop"]);
    expect(isClean(st())).toBe(false);
    // One that was unplugged gives way to the one of the system in this too.
    st().choose({ microphone: "mic:gone" });
    expect(isClean(st())).toBe(false);
  });

  it("is taken out while ymd does not know which one it is, and there is nothing to choose", async () => {
    localStorage.setItem(KEY, JSON.stringify({ noisy: ["mic:headset", ""] }));
    resetSingingStore();
    expect([isEarKnown(st()), isClean(st())]).toEqual([false, true]);
    st().setClean(false);
    expect(isClean(st())).toBe(true);
    expect(st().noisy).toEqual(["mic:headset"]);
    installMockBackend({ karaoke: "songs" });
    await st().loadDevices();
    expect([isEarKnown(st()), isClean(st())]).toEqual([true, false]);
  });

  it("is remembered of 24 microphones, and the first one of them is forgotten", () => {
    const all = Array.from({ length: 25 }, (_, i) => `mic:${i}`);
    const say = (microphone: string, clean: boolean) => {
      st().choose({ microphone });
      st().setClean(clean);
    };
    for (const id of all.slice(0, 24)) say(id, false);
    expect(st().noisy).toEqual(all.slice(0, 24));
    // To say it again makes it the last one.
    say("mic:0", false);
    say("mic:24", false);
    expect(st().noisy).toEqual([...all.slice(2, 24), "mic:0", "mic:24"]);
    st().choose({ microphone: "mic:1" });
    expect(isClean(st())).toBe(true);
    resetSingingStore();
    expect(st().noisy).toHaveLength(24);
  });

  it("what is kept and makes no sense does not break the rest", () => {
    const stored = (noisy: unknown) => {
      localStorage.setItem(KEY, JSON.stringify({ cast: ["Ana"], noisy }));
      resetSingingStore();
      expect(st().cast).toEqual(["Ana"]);
      return st().noisy;
    };
    expect(stored(undefined)).toEqual([]);
    for (const wrong of [null, "mic:a", 7, { 0: "mic:a" }]) expect(stored(wrong)).toEqual([]);
    expect(stored(["mic:a", 7, null, "", ["mic:b"], "mic:c", "mic:a"])).toEqual(["mic:a", "mic:c"]);
    const many = Array.from({ length: 60 }, (_, i) => `mic:${i}`);
    expect(stored(many)).toEqual(many.slice(-24));
  });
});

it("being heard in a room is told only once", () => {
  expect(st().warned).toBe(false);
  st().choose({ warned: true });
  resetSingingStore();
  expect(st().warned).toBe(true);
});

it("what is kept and makes no sense is left aside", () => {
  localStorage.setItem(
    KEY,
    JSON.stringify({
      cast: ["Ana", 7, "x".repeat(99)],
      known: "Ana",
      difficulty: "god",
      microphone: 3,
      characters: "kiri",
      looks: { Ana: 7, Luis: "kiri" },
      stage: "maybe",
      lags: { a: "1", b: 90_000, c: 50 },
      delays: null,
    }),
  );
  resetSingingStore();
  expect(st()).toMatchObject({
    cast: ["Ana"],
    known: [],
    difficulty: "normal",
    scored: true,
    microphone: null,
    characters: [],
    looks: { Luis: "kiri" },
    stage: true,
    lags: { c: 50 },
    delays: {},
  });
  localStorage.setItem(KEY, "{");
  resetSingingStore();
  expect(st().cast).toEqual([""]);
});
