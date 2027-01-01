// Telegram: whether there is a bot, and the files on their way to it, by catalog entry. A file
// that arrived, or was canceled, leaves the list.
import { create } from "zustand";
import { api } from "../ipc/commands";
import { events } from "../ipc/events";
import type { TelegramSend, TelegramStatus } from "../ipc/types";
import { settleListeners } from "./listen";
import { makeRuns, type Runs } from "./runs";

/** How the person wants to use it. Telegram's API is only for files a bot can't send by itself. */
export type TelegramWay = "bot" | "api";

interface TelegramState extends Runs<TelegramSend> {
  /** null until it is known. The commands that change it announce it: nobody else sets it. */
  status: TelegramStatus | null;
  /** What was chosen when turning it on, for whoever leaves it half way and comes back. */
  way: TelegramWay;
  send: (itemId: number) => Promise<void>;
  /** stops a file, or dismisses one that failed */
  cancel: (runId: string) => Promise<void>;
}

const runs = makeRuns<TelegramSend>({
  what: "the state of Telegram",
  list: async () => {
    const [status, sends] = await Promise.all([api.telegramStatus(), api.telegramSends()]);
    useTelegram.setState({ status });
    return sends;
  },
});
export const onTelegramSend = runs.onChange;

export const useTelegram = create<TelegramState>((set, get) => ({
  ...runs.slice(set, get),
  status: null,
  way: "bot",

  send: async (itemId) => {
    await api.telegramSend(itemId);
  },

  cancel: (runId) => api.telegramCancelSend(runId),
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
  runs.reset();
  useTelegram.setState({ status: null, byItem: {}, way: "bot" });
}

/** Bytes of the largest file its bot takes with the API. */
export const API_LIMIT = 2_000_000_000;

/** The chat with the bot. */
export const chatAddress = (bot: string) => `https://t.me/${bot}`;
