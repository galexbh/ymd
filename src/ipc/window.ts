// The window itself: the buttons that ymd draws where the system does not, and its theme.
import { getCurrentWindow, type Theme } from "@tauri-apps/api/window";

export const appWindow = {
  minimize: async (): Promise<void> => getCurrentWindow().minimize(),
  toggleMaximize: async (): Promise<void> => getCurrentWindow().toggleMaximize(),
  close: async (): Promise<void> => getCurrentWindow().close(),
  isMaximized: async (): Promise<boolean> => Boolean(await getCurrentWindow().isMaximized()),
  /** null for the one of the system. It rejects where a window can't have its own. */
  setTheme: async (theme: Theme | null): Promise<void> => getCurrentWindow().setTheme(theme),
};
