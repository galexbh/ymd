// Whether the window takes the whole screen. It says so itself: the system can do it too.
import { create } from "zustand";
import { api } from "../ipc/commands";
import { events } from "../ipc/events";

interface FullScreenState {
  /** how the window is */
  on: boolean;
  /** how it is going to be: it takes a moment since it is asked */
  asked: boolean;
}
const FRESH: FullScreenState = { on: false, asked: false };

export const useFullScreen = create<FullScreenState>(() => FRESH);

export function setFullScreen(on: boolean): void {
  useFullScreen.setState({ asked: on });
  void api.fullScreen(on).catch(() => useFullScreen.setState((st) => ({ asked: st.on })));
}

/** Listens to the window. Returns the cleanup. */
export const connectFullScreen = () =>
  events.onFullScreen((on) => useFullScreen.setState({ on, asked: on }));

export const resetFullScreenStore = () => useFullScreen.setState(FRESH);
