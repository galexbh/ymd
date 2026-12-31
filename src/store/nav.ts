// In-app routing: a tiny store mirrored to the location hash (#receive, #settings/accounts).
import { create } from "zustand";

export const ROUTES = [
  "receive",
  "queue",
  "catalog",
  "karaoke",
  "deps",
  "addons",
  "settings",
] as const;
export type Route = (typeof ROUTES)[number];

/** The sections that show: Karaoke, only with its add-on. */
export const sections = (karaoke: boolean): Route[] =>
  ROUTES.filter((route) => karaoke || route !== "karaoke");

export const SETTINGS_SECTIONS = [
  "downloads",
  "presets",
  "accounts",
  "network",
  "appearance",
  "language",
  "advanced",
] as const;
export type SettingsSection = (typeof SETTINGS_SECTIONS)[number];

type SongView = "lyrics" | "before" | "sing";
/** Opening an online room, coming into one, or the one there is. */
type OnlineView = "create" | "enter" | "room";
/** Where in Karaoke: the songs, the lyrics of one, what is chosen before singing it, or singing; or
 * what is done with others. */
export type KaraokeView =
  | { kind: "songs" }
  | { kind: SongView; itemId: number }
  | { kind: OnlineView };
const SONGS: KaraokeView = { kind: "songs" };

interface NavState {
  route: Route;
  section: SettingsSection;
  karaoke: KaraokeView;
  /** bumps on every navigation so screens can move focus to their heading */
  seq: number;
  navigate: (route: Route, section?: SettingsSection) => void;
  openSong: (kind: SongView, itemId: number) => void;
  openOnline: (kind: OnlineView) => void;
}

export function parseHash(hash: string): { route: Route; section: SettingsSection } {
  const [r, s] = hash.replace(/^#\/?/, "").split("/");
  const route = (ROUTES as readonly string[]).includes(r) ? (r as Route) : "receive";
  const section = (SETTINGS_SECTIONS as readonly string[]).includes(s)
    ? (s as SettingsSection)
    : "downloads";
  return { route, section };
}

export function toHash(route: Route, section: SettingsSection): string {
  return route === "settings" ? `#settings/${section}` : `#${route}`;
}

const initial =
  typeof window !== "undefined"
    ? parseHash(window.location.hash)
    : { route: "receive" as Route, section: "downloads" as SettingsSection };

export const useNav = create<NavState>((set, get) => ({
  ...initial,
  karaoke: SONGS,
  seq: 0,
  openSong: (kind, itemId) => {
    get().navigate("karaoke");
    set({ karaoke: { kind, itemId } });
  },
  openOnline: (kind) => {
    get().navigate("karaoke");
    set({ karaoke: { kind } });
  },
  navigate: (route, section) => {
    // A section always opens at its start.
    const next = { route, section: section ?? get().section, karaoke: SONGS };
    set({ ...next, seq: get().seq + 1 });
    if (typeof window !== "undefined") {
      const h = toHash(next.route, next.section);
      if (window.location.hash !== h) {
        try {
          window.history.replaceState(null, "", h);
        } catch {
          // non-browser environments
        }
      }
    }
  },
}));

export function resetNav() {
  useNav.setState({ route: "receive", section: "downloads", karaoke: SONGS, seq: 0 });
}
