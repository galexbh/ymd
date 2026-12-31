import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { MicVocal, Search, Undo2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { currentLocale } from "../../i18n";
import { api, toCommandError } from "../../ipc/commands";
import type { CommandError, KaraokeLyricsFrom, KaraokeOptions } from "../../ipc/types";
import { depById, isPresent, useDeps } from "../../store/deps";
import { useKaraoke } from "../../store/karaoke";
import { Button, Dialog, ErrorNotice, formatBytes } from "../../ui";
import { languageWord } from "../catalog/languages";
import { FindLyrics } from "./FindLyrics";
import { LyricsField } from "./LyricsField";
import { isUsable } from "./lines";
import { useFinder } from "./useFinder";
import s from "./karaoke.module.css";

interface Song {
  id: number;
  title: string;
  /** its page, if whoever asks knows: null when there is none */
  url?: string | null;
}
/** What a person wrote is on the site of the song or in LRCLIB. */
type Way = "search" | "pasted" | "draft";

/** Asks where the lyrics come from, and prepares a song of the catalog. */
export function PrepareDialog({ item, onClose }: { item: Song | null; onClose: () => void }) {
  return item ? <Asking key={item.id} item={item} onClose={onClose} /> : null;
}

function Asking({ item, onClose }: { item: Song; onClose: () => void }) {
  const { t } = useTranslation();
  const about = useId();
  const from = useId();
  const close = useRef<HTMLButtonElement>(null);
  const [options, setOptions] = useState<KaraokeOptions | null>(null);
  const [unknown, setUnknown] = useState<CommandError | null>(null);
  const [failed, setFailed] = useState<CommandError | null>(null);
  const [chosen, setChosen] = useState<Way | null>(null);
  // Somebody looks in LRCLIB, whatever the site has.
  const [elsewhere, setElsewhere] = useState(false);
  const finder = useFinder(item);
  const [starting, setStarting] = useState(false);
  // What was pasted for it and could not be used comes back, to be corrected.
  const [text, setText] = useState(() => {
    const before = useKaraoke.getState().asked[item.id]?.lyrics;
    return before?.kind === "pasted" ? before.text : "";
  });
  // It is the only thing asked for; how large it is, was said when the add-on was installed.
  const separator = useDeps((st) => depById(st.report, "separator"));
  const missing = !!separator && !isPresent(separator);
  // With it there is a draft whatever the site says, so there is nothing to wait for.
  const hears = useDeps((st) => {
    const transcriber = depById(st.report, "transcriber");
    return !!transcriber && isPresent(transcriber);
  });

  useEffect(() => {
    let gone = false;
    api.karaokeOptions(item.id).then(
      (found) => !gone && setOptions(found),
      (e: unknown) => !gone && setUnknown(toCommandError(e)),
    );
    return () => {
      gone = true;
    };
  }, [item.id]);

  // Of a file without a link nothing is said about a site.
  const own = item.url === null || options?.site === false;
  // There is nothing to choose for a song that can't be prepared.
  const tooLong = unknown?.code === "song_too_long";
  // What had the focus is gone by then.
  useEffect(() => {
    if (tooLong) close.current?.focus();
  }, [tooLong]);
  const looking = !options && !unknown;
  const canDraft = hears || !!options?.draft;
  const written = options?.written;
  // What opens by itself would move the rest while somebody reads it.
  const kind = chosen ?? (text ? "pasted" : written ? "search" : null);
  const lyrics = ((): KaraokeLyricsFrom | null => {
    if (kind === "search" && written && !elsewhere) return { kind: "written" };
    if (kind === "search") {
      return finder.chosen === null ? null : { kind: "found", id: finder.chosen };
    }
    if (kind === "pasted") return isUsable(text) ? { kind, text } : null;
    return kind && { kind };
  })();

  const start = async () => {
    if (!lyrics) return;
    setStarting(true);
    setFailed(null);
    try {
      await useKaraoke.getState().prepare({ itemId: item.id, lyrics }, missing);
      onClose();
    } catch (e) {
      setFailed(toCommandError(e));
      setStarting(false);
    }
  };

  const choose = (way: Way) => {
    setChosen(way);
    // Not to change under who is writing when the site answers.
    if (way === "search" && looking) setElsewhere(true);
  };
  const way = (of: Way, hint: ReactNode, disabled = false, children?: ReactNode) => (
    <div className={s.way} data-disabled={disabled || undefined}>
      <label className={s.wayHead}>
        <input
          type="radio"
          name={from}
          value={of}
          checked={kind === of}
          disabled={disabled}
          onChange={() => choose(of)}
        />
        <span className={s.wayName}>{t(`karaoke.prepare.${of}.name`)}</span>
        <span className={s.wayHint}>{hint}</span>
      </label>
      {children}
    </div>
  );
  const problem = failed ?? unknown;

  return (
    <Dialog
      open
      onClose={onClose}
      title={t("karaoke.prepare.title")}
      describedBy={about}
      footer={
        tooLong ? (
          <Button ref={close} variant="secondary" onClick={onClose}>
            {t("karaoke.prepare.close")}
          </Button>
        ) : (
          <>
            <Button variant="ghost" onClick={onClose}>
              {t("common.cancel")}
            </Button>
            <Button
              variant="primary"
              leadingIcon={MicVocal}
              loading={starting}
              disabled={!lyrics}
              onClick={() => void start()}
            >
              {t(missing ? "karaoke.prepare.startMissing" : "karaoke.prepare.start")}
            </Button>
          </>
        )
      }
    >
      <div id={about} className={s.about}>
        <p className={s.dialogTitle}>{item.title}</p>
        {!tooLong && <p>{t("karaoke.prepare.about")}</p>}
        {!tooLong && missing && (
          <p>
            {t("karaoke.prepare.missing", { size: formatBytes(separator.size, currentLocale()) })}
          </p>
        )}
      </div>
      {!tooLong && (
        <fieldset className={s.ways} aria-busy={looking}>
          <legend className={s.waysTitle}>{t("karaoke.prepare.from")}</legend>
          {way(
            "search",
            <span role="status">
              {looking && !own
                ? t("karaoke.prepare.looking")
                : written && !elsewhere
                  ? t("karaoke.prepare.search.site", {
                      language: languageWord(written, currentLocale()),
                    })
                  : t(`karaoke.prepare.search.${written || own ? "elsewhere" : "hint"}`)}
            </span>,
            false,
            kind === "search" && (
              <>
                {written && (
                  <Button
                    variant="ghost"
                    size="sm"
                    className={s.elsewhere}
                    leadingIcon={elsewhere ? Undo2 : Search}
                    onClick={() => setElsewhere(!elsewhere)}
                  >
                    {t(`karaoke.prepare.search.${elsewhere ? "back" : "other"}`)}
                  </Button>
                )}
                {(!written || elsewhere) && <FindLyrics finder={finder} />}
              </>
            ),
          )}
          {way(
            "pasted",
            t("karaoke.prepare.pasted.hint"),
            false,
            kind === "pasted" && <LyricsField rows={5} value={text} onChange={setText} />,
          )}
          {way(
            "draft",
            t(`karaoke.prepare.draft.${looking || canDraft ? "hint" : "unavailable"}`),
            !canDraft,
          )}
        </fieldset>
      )}
      {problem && <ErrorNotice code={problem.code} detail={problem.detail} />}
    </Dialog>
  );
}
