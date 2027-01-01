// Shared harness for screen tests: real App, real stores, the stateful mock backend.
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import App from "../../App";
import { setupI18n } from "../../i18n";
import { installMockBackend, type MockBackend, type MockBackendOptions } from "../../ipc/mock";
import { useToasts } from "../../ui";
import { resetCharactersStore } from "../../store/characters";
import { resetDepsStore } from "../../store/deps";
import { resetFullScreenStore } from "../../store/fullScreen";
import { resetAlbumsStore } from "../../store/albums";
import { resetHistoryStore } from "../../store/history";
import { resetJobsStore } from "../../store/jobs";
import { resetKaraokeStore } from "../../store/karaoke";
import { resetNav, useNav, type Route, type SettingsSection } from "../../store/nav";
import { resetPendingStore } from "../../store/pending";
import { resetClipboardStore } from "../../store/clipboard";
import { resetReceiveStore } from "../../store/receive";
import { resetRoomsStore } from "../../store/rooms";
import { resetRoomStageStore } from "../../store/roomStage";
import { resetSelectionStore } from "../../store/selection";
import { resetSeparationsStore } from "../../store/separations";
import { resetSingingStore } from "../../store/singing";
import { resetTelegramStore } from "../../store/telegram";
import { resetSettingsStore } from "../../store/settings";
import { resetTranscriptsStore } from "../../store/transcripts";
import { resetVenuesStore } from "../../store/venues";
import { useShortcutHelp } from "../shortcuts";

export function resetStores() {
  resetSettingsStore();
  resetJobsStore();
  resetDepsStore();
  resetReceiveStore();
  resetClipboardStore();
  resetAlbumsStore();
  resetSelectionStore();
  resetHistoryStore();
  resetTranscriptsStore();
  resetSeparationsStore();
  resetKaraokeStore();
  resetSingingStore();
  resetCharactersStore();
  resetVenuesStore();
  resetRoomsStore();
  resetRoomStageStore();
  resetFullScreenStore();
  resetTelegramStore();
  resetPendingStore();
  resetNav();
  useToasts.setState({ toasts: [] });
  useShortcutHelp.setState({ open: false });
}

export interface Harness {
  be: MockBackend;
  user: ReturnType<typeof userEvent.setup>;
  /** advance simulated backend time inside act() */
  tick: (ms?: number) => Promise<void>;
}

export async function renderApp(
  opts: MockBackendOptions & { route?: Route; section?: SettingsSection } = {},
): Promise<Harness> {
  const { route, section, ...backend } = opts;
  setupI18n("es");
  resetStores();
  window.history.replaceState(null, "", "#receive");
  const be = installMockBackend({ clock: "manual", settings: { language: "es" }, ...backend });
  const user = userEvent.setup();
  const tick = async (ms = 0) => {
    await act(async () => {
      // With the real clock, time goes on by itself.
      if (backend.clock !== "real") await be.manualClock.advanceAsync(ms);
    });
  };
  render(<App />);
  // settings, jobs and deps load through resolved promises
  await screen.findByRole("navigation", { name: "Secciones" });
  await tick(0);
  if (route) {
    act(() => useNav.getState().navigate(route, section));
    await tick(0);
  }
  return { be, user, tick };
}

/** Paste a link into the counter the way a user does (fires the paste handler). */
export function pasteLink(url: string) {
  const input = screen.getByRole("textbox", { name: "Enlace" });
  fireEvent.paste(input, { clipboardData: { getData: () => url } });
}

/** The «⋯» of a catalog entry. */
export const more = (title: string) =>
  screen.getByRole("button", { name: `Más acciones de ${title}` });

/** Opens it, to look at what it has. */
export async function openMore({ user }: Pick<Harness, "user">, title: string) {
  await user.click(more(title));
  return screen.findByRole("menu", { name: `Más acciones de ${title}` });
}

/** Chooses one of its actions. */
export async function choose({ user }: Pick<Harness, "user">, title: string, action: string) {
  const menu = await openMore({ user }, title);
  await user.click(within(menu).getByRole("menuitem", { name: action }));
}

export function calls(be: MockBackend, cmd: string) {
  return be.calls.filter((c) => c.cmd === cmd);
}
