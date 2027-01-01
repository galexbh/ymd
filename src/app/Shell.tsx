import { useCallback, useLayoutEffect, useRef, type ReactNode } from "react";
import {
  Blocks,
  ExternalLink,
  Inbox,
  Keyboard,
  Library,
  MicVocal,
  Package,
  ScrollText,
  Settings2,
  type LucideIcon,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import { Isotype, Logotype } from "../assets/brand/Logo";
import { Dialog, Figure, Icon, Kbd, ToastRegion } from "../ui";
import { cx } from "../ui/cx";
import { addonsNeedAttention, depsNeedAttention, hasKaraoke, useDeps } from "../store/deps";
import { useFullScreen } from "../store/fullScreen";
import { jobTotals, useJobs } from "../store/jobs";
import { useKaraoke } from "../store/karaoke";
import { sections, useNav, type Route } from "../store/nav";
import { useRoomStage } from "../store/roomStage";
import { ClosingWithRoom } from "./ClosingWithRoom";
import { DropFiles } from "./DropFiles";
import { openExternal, osPlatform } from "../ipc/native";
import { SHORTCUTS, keysOf, useShortcutHelp } from "./shortcuts";
import { WindowControls } from "./WindowControls";
import s from "./shell.module.css";

const AUTHOR_URL = "https://galexbh.dev/";
const AUTHOR_HOST = "galexbh.dev";

const ICONS: Record<Route, LucideIcon> = {
  receive: Inbox,
  queue: ScrollText,
  catalog: Library,
  karaoke: MicVocal,
  deps: Package,
  addons: Blocks,
  settings: Settings2,
};

const useSections = () => sections(useDeps((st) => hasKaraoke(st.report)));

function RailFooter() {
  const { t } = useTranslation();
  const openHelp = useShortcutHelp((st) => st.set);
  return (
    <div className={s.footer}>
      <button type="button" className={s.helpButton} onClick={() => openHelp(true)}>
        <Icon icon={Keyboard} size={17} />
        <span className={s.label}>{t("shortcuts.title")}</span>
      </button>
      <button
        type="button"
        className={s.helpButton}
        aria-label={t("rail.author")}
        title={t("rail.author")}
        data-testid="rail-author"
        onClick={() => void openExternal(AUTHOR_URL).catch(() => undefined)}
      >
        <Icon icon={ExternalLink} size={17} />
        <span className={s.label}>{AUTHOR_HOST}</span>
      </button>
    </div>
  );
}

function Rail() {
  const { t } = useTranslation();
  const shown = useSections();
  const route = useNav((n) => n.route);
  const navigate = useNav((n) => n.navigate);
  const pending = useJobs((st) => {
    const x = jobTotals(st.jobs);
    return x.active + x.queued;
  });
  const depsFlag = useDeps((st) => depsNeedAttention(st.report));
  const addonsFlag = useDeps((st) => addonsNeedAttention(st.report));

  return (
    <nav className={`glass ${s.rail}`} aria-label={t("rail.label")}>
      <div className={s.brand} data-tauri-drag-region="deep">
        <Logotype height={24} className={s.logotype} title="ymd" />
        <Isotype size={24} className={s.isotype} title="ymd" />
      </div>
      <ul className={s.items}>
        {shown.map((r, i) => {
          const waits =
            r === "deps" && depsFlag
              ? t("rail.attention")
              : r === "addons" && addonsFlag
                ? t("rail.addonUpdate")
                : null;
          const badge: ReactNode =
            r === "queue" && pending > 0 ? (
              <Figure
                value={pending}
                className={s.count}
                aria-label={t("rail.pending", { n: pending })}
              />
            ) : waits ? (
              <span
                className={cx(s.flag, r === "addons" && s.news)}
                role="img"
                aria-label={waits}
              />
            ) : null;
          return (
            <li key={r}>
              <button
                type="button"
                className={s.item}
                aria-current={route === r ? "page" : undefined}
                data-testid={`nav-${r}`}
                title={[`${t(`nav.${r}`)} (Ctrl+${i + 1})`, waits].filter(Boolean).join("\n")}
                onClick={() => navigate(r)}
              >
                <Icon icon={ICONS[r]} size={18} />
                <span className={s.label}>{t(`nav.${r}`)}</span>
                {badge}
              </button>
            </li>
          );
        })}
      </ul>
      <RailFooter />
    </nav>
  );
}

function ShortcutHelp() {
  const { t } = useTranslation();
  const open = useShortcutHelp((st) => st.open);
  const set = useShortcutHelp((st) => st.set);
  const sectionCount = useSections().length;
  return (
    <Dialog open={open} onClose={() => set(false)} title={t("shortcuts.title")}>
      <dl className={s.shortcuts}>
        {SHORTCUTS.map((k) => (
          <div key={k.id}>
            <dt>
              {keysOf(k, sectionCount).map((key, i) => (
                <span key={key}>
                  {i > 0 && " "}
                  <Kbd>{key}</Kbd>
                </span>
              ))}
            </dt>
            <dd>{t(`shortcuts.${k.id}`)}</dd>
          </div>
        ))}
      </dl>
    </Dialog>
  );
}

/** Somebody is singing, here or in an online room: the song takes the whole window. */
const useSinging = () => {
  const staged = useRoomStage((st) => st.staged);
  const id = useNav((n) =>
    n.route === "karaoke" && n.karaoke.kind === "sing" ? n.karaoke.itemId : null,
  );
  const present = useDeps((st) => hasKaraoke(st.report));
  // It can leave the catalog while it is sung, and then what is there is the list.
  const there = useKaraoke((st) => !!st.songs?.some((song) => song.itemId === id));
  return present && (there || staged);
};

export function Shell({ children }: { children: ReactNode }) {
  const { t } = useTranslation();
  const singing = useSinging();
  const whole = useFullScreen((st) => st.on);
  // What there is to press in a room is below, and above there is a picture.
  const inRoom = useNav((n) => n.route === "karaoke" && n.karaoke.kind === "room");
  const main = useRef<HTMLElement>(null);
  const seq = useNav((n) => n.seq);
  // Every screen scrolls in the same place: each one opens at its top. Before the effects of the
  // screen, which may go to a part of it.
  useLayoutEffect(() => {
    if (main.current) main.current.scrollTop = 0;
  }, [seq]);
  // the title strip gets a soft edge once content is under it; an attribute, not state, so
  // scrolling never re-renders the screen
  const onScroll = useCallback(() => {
    const el = main.current;
    if (el) el.toggleAttribute("data-scrolled", el.scrollTop > 2);
  }, []);
  return (
    <div className={s.shell} data-os={osPlatform()} data-singing={singing || undefined}>
      <a
        href="#main"
        className={s.skip}
        onClick={(e) => {
          e.preventDefault();
          document.getElementById("main")?.focus();
        }}
      >
        {t("rail.skip")}
      </a>
      {!singing && <Rail />}
      <main id="main" ref={main} className={s.main} tabIndex={-1} onScroll={onScroll}>
        {children}
      </main>
      {/* A song that takes the whole screen has its own way out of it. */}
      {!(singing && whole) && <WindowControls />}
      <ShortcutHelp />
      <ClosingWithRoom />
      <DropFiles singing={singing} />
      <ToastRegion high={inRoom || singing} />
    </div>
  );
}
