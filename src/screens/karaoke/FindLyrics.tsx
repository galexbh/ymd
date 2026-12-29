import { useId, type FormEvent } from "react";
import { Search } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { KaraokeFound } from "../../ipc/types";
import { Button, TextField, formatDuration } from "../../ui";
import type { Finder } from "./useFinder";
import s from "./karaoke.module.css";

/** Two songs that differ in less than this last the same. */
const SAME_MS = 3000;

export function FindLyrics({ finder }: { finder: Finder }) {
  const { t } = useTranslation();
  const name = useId();
  const { words, found, failed, searching, chosen } = finder;
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (words.trim() && !searching) void finder.search();
  };
  const says = () => {
    if (failed === "rate_limited") return t("karaoke.prepare.search.busy");
    if (failed === "network" || failed === "karaoke_failed") {
      return t("karaoke.prepare.search.failed");
    }
    // It is not LRCLIB: the file of the song is gone, for example.
    if (failed) return t(`error.${failed}.title`);
    if (!found) return null;
    if (!found.length) return t("karaoke.prepare.search.none");
    return t("karaoke.prepare.search.results", { count: found.length });
  };

  return (
    <div className={s.find}>
      <form className={s.findForm} role="search" onSubmit={submit}>
        <TextField
          label={t("karaoke.prepare.search.words")}
          hint={t("karaoke.prepare.search.privacy")}
          value={words}
          maxLength={200}
          spellCheck={false}
          autoComplete="off"
          fieldClassName={s.findWords}
          onChange={(e) => finder.setWords(e.target.value)}
        />
        <Button type="submit" leadingIcon={Search} loading={searching} disabled={!words.trim()}>
          {t("karaoke.prepare.search.go")}
        </Button>
      </form>
      <p role="status" className={s.findSays}>
        {says()}
      </p>
      {!!found?.length && (
        <ul className={s.matches}>
          {found.map((one) => (
            <li key={one.id}>
              <label className={s.match}>
                <input
                  type="radio"
                  name={name}
                  checked={chosen === one.id}
                  onChange={() => finder.setChosen(one.id)}
                />
                <span className={s.matchName}>
                  {[one.title, one.artist].filter(Boolean).join(" · ")}
                </span>
                <span className={s.matchLength}>
                  <Length of={one} />
                </span>
                <span className={s.matchLines}>
                  {one.preview.map((line, i) => (
                    <span key={i}>{line}</span>
                  ))}
                </span>
              </label>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** How long it is next to the song: what tells one version from another. */
function Length({ of }: { of: KaraokeFound }) {
  const { t } = useTranslation();
  if (!of.ms) return t("karaoke.prepare.search.unknown");
  if (Math.abs(of.longer) < SAME_MS) return t("karaoke.prepare.search.same");
  const time = formatDuration(Math.abs(of.longer) / 1000);
  return t(`karaoke.prepare.search.${of.longer > 0 ? "longer" : "shorter"}`, { time });
}
