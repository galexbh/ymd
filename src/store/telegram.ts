// Telegram: whether there is a bot, and the files on their way to it, by catalog entry. A file
// that arrived, or was canceled, leaves the list.
import { create } from "zustand";
import { api, toCommandError } from "../ipc/commands";
import { events } from "../ipc/events";
import type { TelegramSend, TelegramStatus } from "../ipc/types";
import { settleListeners } from "./listen";

type SendListener = (send: TelegramSend, prev: TelegramSend | undefined) => void;
const listeners = new Set<SendListener>();

/** Called on every update of a file, after the store has it. Returns the cleanup. */
export function onTelegramSend(fn: SendListener): () => void {
  listeners.add(fn);
  return () => listeners.delete(fn);
}

/** How the person wants to use it. Telegram's API is only for files a bot can't send by itself. */
export type TelegramWay = "bot" | "api";

interface TelegramState {
  /** null until it is known. The commands that change it announce it: nobody else sets it. */
  status: TelegramStatus | null;
  byItem: Record<number, TelegramSend>;
  /** What was chosen when turning it on, for whoever leaves it half way and comes back. */
  way: TelegramWay;
  send: (itemId: number) => Promise<void>;
  /** stops a file, or dismisses one that failed */
  cancel: (runId: string) => Promise<void>;
  apply: (send: TelegramSend) => void;
  load: () => Promise<void>;
}

export const useTelegram = create<TelegramState>((set, get) => ({
  status: null,
  byItem: {},
  way: "bot",

  send: async (itemId) => {
    await api.telegramSend(itemId);
  },

  cancel: (runId) => api.telegramCancelSend(runId),

  apply: (send) => {
    const { byItem } = get();
    const prev = byItem[send.itemId];
    const same = prev?.runId === send.runId ? prev : undefined;
    if (send.stage !== "done" && send.stage !== "canceled") {
      set({ byItem: { ...byItem, [send.itemId]: send } });
    } else if (same) {
      const { [send.itemId]: _gone, ...rest } = byItem;
      set({ byItem: rest });
    }
    listeners.forEach((fn) => fn(send, same));
  },

  load: async () => {
    try {
      const [status, sends] = await Promise.all([api.telegramStatus(), api.telegramSends()]);
      set({ status, byItem: Object.fromEntries(sends.map((send) => [send.itemId, send])) });
    } catch (e) {
      console.error("ymd: could not read the state of Telegram", toCommandError(e).detail);
    }
  },
}));

export async function connectTelegram(): Promise<() => void> {
  const offs = await settleListeners([
    events.onTelegramStatus((status) => useTelegram.setState({ status })),
    events.onTelegramSend((send) => useTelegram.getState().apply(send)),
  ]);
  await useTelegram.getState().load();
  return () => offs.forEach((off) => off());
}

export function resetTelegramStore() {
  listeners.clear();
  useTelegram.setState({ status: null, byItem: {}, way: "bot" });
}

/** Bytes of the largest file its bot takes with the API. */
export const API_LIMIT = 2_000_000_000;

/** The chat with the bot. */
export const chatAddress = (bot: string) => `https://t.me/${bot}`;
