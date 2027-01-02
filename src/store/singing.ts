// What is chosen before singing: who sings and as whom, how hard, with which microphone, and how late
// the sound of each device arrives. It is remembered in this window; names and voices go nowhere
// else, but for the online rooms that somebody opens or comes into.
import { create } from "zustand";
import { api } from "../ipc/commands";
import type { SingDifficulty, SingTurn, SoundDevice, SoundDevices } from "../ipc/types";

export const SINGERS_MAX = 4;
export const NAME_MAX = 40;
/** Milliseconds that the lyrics move each time, and the most they can. */
export const LAG_STEP = 50;
export const LAG_MAX = 1000;
/** The program takes no less, and no more than `LAG_MAX`. */
const DELAY_MIN = -500;
/** Names, and devices, that are remembered. */
const KNOWN_MAX = 12;
const DEVICES_MAX = 24;
const KEY = "ymd.karaokeSinging";
/** One lag for everything: it was so until there was a microphone. */
const OLD_LAG_KEY = "ymd.karaokeLag";
/** The devices whose name is not known. */
const ANY = "";

const DIFFICULTIES: SingDifficulty[] = ["easy", "normal", "hard"];

interface Choices {
  /** from one to four, in the order in which they sing; an empty name is one nobody wrote */
  cast: string[];
  /** names that sang before, the last one first */
  known: string[];
  /** The character of each one of `cast`; null if nobody chose it. Which ones there are is a matter
   * of the stage. */
  characters: (string | null)[];
  /** the one that each name had the last time */
  looks: Record<string, string>;
  /** false: only the lyrics, the notes and the points */
  stage: boolean;
  /** the stage where they sing; null if nobody chose it. Which ones there are is not known here. */
  venue: string | null;
  difficulty: SingDifficulty;
  /** false: without a microphone, and without points */
  scored: boolean;
  /** `SoundDevice.id`; null for the one that the system uses */
  microphone: string | null;
  /** How much later than ymd believes the sound arrives, set by ear, by where it sounds: some
   * headphones don't say it. */
  lags: Record<string, number>;
  /** what was measured with a microphone and somewhere to sound, together */
  delays: Record<string, number>;
  /** `SoundDevice.id` of the microphones that are heard with their noise, the last one that was
   * chosen at the end. From all the others it is taken out. */
  noisy: string[];
  /** They know that in an online room the others hear them, and could record them. */
  warned: boolean;
}

interface SingingState extends Choices {
  /** null until they are read */
  devices: SoundDevices | null;
  loadDevices: () => Promise<void>;
  setName: (at: number, name: string) => void;
  setCharacter: (at: number, character: string) => void;
  /** one more, if there is room */
  invite: (name?: string) => void;
  dismiss: (at: number) => void;
  /** they are going to sing: their names are remembered */
  remember: () => void;
  choose: (
    choice: Partial<
      Pick<Choices, "difficulty" | "scored" | "microphone" | "stage" | "venue" | "warned">
    >,
  ) => void;
  setLag: (lag: number) => void;
  setDelay: (delay: number) => void;
  /** Whether the noise is taken out of the microphone that is going to be used. Until ymd knows
   * which one that is, there is nothing to remember. */
  setClean: (clean: boolean) => void;
}

const DEFAULTS: Choices = {
  cast: [""],
  known: [],
  characters: [],
  looks: {},
  stage: true,
  venue: null,
  difficulty: "normal",
  scored: true,
  microphone: null,
  lags: {},
  delays: {},
  noisy: [],
  warned: false,
};

const isText = (value: unknown): value is string =>
  typeof value === "string" && value.length <= NAME_MAX;

/** What is kept by name, but for what makes no sense. */
function texts(value: unknown): Record<string, string> {
  if (typeof value !== "object" || value === null) return {};
  const all = Object.entries(value).filter(([name, text]) => isText(name) && isText(text));
  return Object.fromEntries(all.slice(-KNOWN_MAX)) as Record<string, string>;
}

/** Somebody can be called like something that every object has. */
const lookOf = (looks: Record<string, string>, name: string): string | undefined =>
  Object.entries(looks).find(([known]) => known === name)?.[1];

function numbers(value: unknown): Record<string, number> {
  if (typeof value !== "object" || value === null) return {};
  const all = Object.entries(value).filter(
    ([, ms]) => typeof ms === "number" && Math.abs(ms) <= LAG_MAX,
  );
  return Object.fromEntries(all.slice(-DEVICES_MAX));
}

/** The devices of a list, each one once. */
function devicesIn(value: unknown): string[] {
  if (!Array.isArray(value)) return [];
  const all = value.filter((id): id is string => typeof id === "string" && id !== ANY);
  return [...new Set(all)].slice(-DEVICES_MAX);
}

/** What was kept, as far as it makes sense. */
function stored(): Choices {
  try {
    const text = localStorage.getItem(KEY);
    if (text === null) {
      const lag = Number(localStorage.getItem(OLD_LAG_KEY));
      return lag && Math.abs(lag) <= LAG_MAX ? { ...DEFAULTS, lags: { [ANY]: lag } } : DEFAULTS;
    }
    const kept = JSON.parse(text) as Partial<Record<keyof Choices, unknown>>;
    const names = (list: unknown, max: number) =>
      Array.isArray(list) ? list.filter(isText).slice(0, max) : [];
    const cast = names(kept.cast, SINGERS_MAX);
    return {
      cast: cast.length > 0 ? cast : DEFAULTS.cast,
      known: names(kept.known, KNOWN_MAX),
      characters: Array.isArray(kept.characters)
        ? kept.characters.slice(0, SINGERS_MAX).map((one) => (isText(one) ? one : null))
        : [],
      looks: texts(kept.looks),
      stage: kept.stage !== false,
      venue: isText(kept.venue) ? kept.venue : null,
      difficulty:
        DIFFICULTIES.find((difficulty) => difficulty === kept.difficulty) ?? DEFAULTS.difficulty,
      scored: kept.scored !== false,
      microphone: typeof kept.microphone === "string" ? kept.microphone : null,
      lags: numbers(kept.lags),
      delays: numbers(kept.delays),
      noisy: devicesIn(kept.noisy),
      warned: kept.warned === true,
    };
  } catch {
    return DEFAULTS;
  }
}

function keep(state: Choices) {
  const kept = Object.keys(DEFAULTS).map((name) => [name, state[name as keyof Choices]]);
  try {
    localStorage.setItem(KEY, JSON.stringify(Object.fromEntries(kept)));
  } catch {
    // It lasts as long as the window.
  }
}

const systems = (list: SoundDevice[] | undefined) => list?.find((device) => device.default)?.id;

/** Where it sounds: ymd always uses the output of the system. */
const outputOf = ({ devices }: Pick<SingingState, "devices">) => systems(devices?.outputs) ?? ANY;

/** The microphone that is going to be used. One that was unplugged gives way to the one of the
 * system. */
export function microphoneOf({
  devices,
  microphone,
}: Pick<SingingState, "devices" | "microphone">) {
  const there = !devices || devices.microphones.some((device) => device.id === microphone);
  return there ? microphone : null;
}

/** The device that it is: with the one of the system, the one that the system has now. Undefined
 * until ymd knows. */
const earOf = (st: SingingState) => microphoneOf(st) ?? systems(st.devices?.microphones);

const pairOf = (st: SingingState) => `${earOf(st) ?? ANY}|${outputOf(st)}`;

export const isEarKnown = (st: SingingState) => earOf(st) !== undefined;

/** Whether the noise that never stops is taken out of what the microphone hears. It is, unless
 * somebody said no for that one. */
export function isClean(st: SingingState) {
  const ear = earOf(st);
  return ear === undefined || !st.noisy.includes(ear);
}

/** How much later than ymd believes the sound arrives where it sounds now. */
export const lagOf = (st: SingingState) => st.lags[outputOf(st)] ?? st.lags[ANY] ?? 0;

/** How late a voice comes: what was measured or, if it can't be, as late as the sound. */
export const delayOf = (st: SingingState) =>
  Math.max(DELAY_MIN, st.delays[pairOf(st)] ?? lagOf(st));

/** Whether there is no microphone at all. Until ymd knows, there may be one. */
export const isDeaf = ({ devices }: Pick<SingingState, "devices">) =>
  devices?.microphones.length === 0;

/** What the program needs to know of who sings; null without a microphone. */
export function turnOf(st: SingingState, name: string): SingTurn | null {
  if (!st.scored || isDeaf(st)) return null;
  const { difficulty } = st;
  return {
    name,
    difficulty,
    microphone: microphoneOf(st),
    delay: delayOf(st),
    clean: isClean(st),
  };
}

export const useSinging = create<SingingState>((set, get) => {
  const change = (choices: Partial<Choices>) => {
    set(choices);
    keep(get());
  };
  return {
    ...stored(),
    devices: null,

    loadDevices: async () => set({ devices: await api.karaokeDevices() }),

    setName: (at, name) => {
      const { cast, looks } = get();
      const written = name.slice(0, NAME_MAX);
      change({ cast: cast.map((one, i) => (i === at ? written : one)) });
      // Who sang before comes back as they were.
      const look = lookOf(looks, written.trim());
      if (look) get().setCharacter(at, look);
    },

    setCharacter: (at, character) => {
      const { cast, characters } = get();
      change({ characters: cast.map((_, i) => (i === at ? character : (characters[i] ?? null))) });
    },

    invite: (name = "") => {
      const { cast } = get();
      if (cast.length === SINGERS_MAX) return;
      change({ cast: [...cast, ""] });
      get().setName(cast.length, name);
    },

    dismiss: (at) => {
      const { cast, characters } = get();
      if (cast.length === 1) return;
      const stays = (_: unknown, i: number) => i !== at;
      change({ cast: cast.filter(stays), characters: characters.filter(stays) });
    },

    remember: () => {
      const { characters, looks, ...before } = get();
      const cast = before.cast.map((name) => name.trim());
      const names = [...cast.filter(Boolean), ...before.known];
      const known = [...new Set(names)].slice(0, KNOWN_MAX);
      const chosen = { ...looks };
      cast.forEach((name, i) => {
        const character = characters[i];
        if (name && character) chosen[name] = character;
      });
      const kept = known.flatMap((name) => {
        const look = lookOf(chosen, name);
        return look ? [[name, look] as const] : [];
      });
      change({ cast, known, looks: Object.fromEntries(kept) });
    },

    choose: change,

    setLag: (lag) => change({ lags: numbers({ ...get().lags, [outputOf(get())]: lag }) }),

    setDelay: (delay) => change({ delays: numbers({ ...get().delays, [pairOf(get())]: delay }) }),

    setClean: (clean) => {
      const ear = earOf(get());
      if (ear === undefined) return;
      const others = get().noisy.filter((id) => id !== ear);
      change({ noisy: clean ? others : devicesIn([...others, ear]) });
    },
  };
});

export function resetSingingStore() {
  useSinging.setState({ ...stored(), devices: null });
}
