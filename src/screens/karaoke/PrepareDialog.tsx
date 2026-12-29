import { useEffect, useId, useState, type ReactNode } from "react";
import { MicVocal } from "lucide-react";
import { useTranslation } from "react-i18next";
import { currentLocale } from "../../i18n";
import { api, toCommandError } from "../../ipc/commands";
import type { CommandError, KaraokeLyricsFrom, KaraokeOptions } from "../../ipc/types";
import { depById, isPresent, useDeps } from "../../store/deps";
import { useKaraoke } from "../../store/karaoke";
import { Button, Dialog, ErrorNotice, formatBytes } from "../../ui";
import { languageWord } from "../catalog/languages";
import { LyricsField } from "./LyricsField";
import { isUsable } from "./lines";
import s from "./karaoke.module.css";

interface Song {
  id: number;
  title: string;
}
type From = KaraokeLyricsFrom["kind"];

/** Asks where the lyrics come from, and prepares a song of the catalog. */
export function PrepareDialog({ item, onClose }: { item: Song | null; onClose: () => void }) {
  return item ? <Asking key={item.id} item={item} onClose={onClose} /> : null;
}

function Asking({ item, onClose }: { item: Song; onClose: () => void }) {
  const { t } = useTranslation();
  const about = useId();
  const from = useId();
  const [options, setOptions] = useState<KaraokeOptions | null>(null);
  const [unknown, setUnknown] = useState<CommandError | null>(null);
  const [failed, setFailed] = useState<CommandError | null>(null);
  const [chosen, setChosen] = useState<From | null>(null);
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

  const looking = !options && !unknown;
  const canDraft = hears || !!options?.draft;
  // The field for the lyrics takes room and moves the rest, so it only opens by itself when there is
  // nothing else to choose.
  const onlyPasted = !looking && !options?.written && !canDraft;
  const kind = chosen ?? (text || onlyPasted ? "pasted" : options?.written ? "written" : null);
  const ready = kind === "pasted" ? isUsable(text) : kind !== null;

  const start = async () => {
    setStarting(true);
    setFailed(null);
    const lyrics: KaraokeLyricsFrom =
      kind === "pasted" ? { kind, text } : { kind: kind === "written" ? "written" : "draft" };
    try {
      await useKaraoke.getState().prepare({ itemId: item.id, lyrics }, missing);
      onClose();
    } catch (e) {
      setFailed(toCommandError(e));
      setStarting(false);
    }
  };

  const way = (of: From, hint: ReactNode, disabled = false, children?: ReactNode) => (
    <div className={s.way} data-disabled={disabled || undefined}>
      <label className={s.wayHead}>
        <input
          type="radio"
          name={from}
          value={of}
          checked={kind === of}
          disabled={disabled}
          onChange={() => setChosen(of)}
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
        <>
          <Button variant="ghost" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button
            variant="primary"
            leadingIcon={MicVocal}
            loading={starting}
            disabled={!ready}
            onClick={() => void start()}
          >
            {t(missing ? "karaoke.prepare.startMissing" : "karaoke.prepare.start")}
          </Button>
        </>
      }
    >
      <div id={about} className={s.about}>
        <p className={s.dialogTitle}>{item.title}</p>
        <p>{t("karaoke.prepare.about")}</p>
        {missing && (
          <p>
            {t("karaoke.prepare.missing", { size: formatBytes(separator.size, currentLocale()) })}
          </p>
        )}
      </div>
      <fieldset className={s.ways} aria-busy={looking}>
        <legend className={s.waysTitle}>{t("karaoke.prepare.from")}</legend>
        {way(
          "written",
          <span role="status">
            {looking
              ? t("karaoke.prepare.looking")
              : options?.written
                ? t("karaoke.prepare.written.hint", {
                    language: languageWord(options.written, currentLocale()),
                  })
                : t("karaoke.prepare.written.none")}
          </span>,
          !options?.written,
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
      {problem && <ErrorNotice code={problem.code} detail={problem.detail} />}
    </Dialog>
  );
}
