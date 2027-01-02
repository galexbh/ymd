import { useEffect, useRef, useState, type CSSProperties, type FormEvent } from "react";
import { Clock, MicVocal, Music, NotebookPen, UserRoundPlus, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { toCommandError } from "../../ipc/commands";
import type { CommandError, KaraokeSong, SingDifficulty } from "../../ipc/types";
import { useKaraoke } from "../../store/karaoke";
import { useNav } from "../../store/nav";
import {
  SINGERS_MAX,
  NAME_MAX,
  isClean,
  isDeaf,
  microphoneOf,
  useSinging,
} from "../../store/singing";
import {
  Button,
  ErrorNotice,
  IconButton,
  Notice,
  SegmentedControl,
  Select,
  TextField,
  Thumb,
  formatDuration,
} from "../../ui";
import { ScreenHeader } from "../shared/ScreenHeader";
import screen from "../shared/screen.module.css";
import { CharactersDialog } from "./characters/CharactersDialog";
import { DelayDialog } from "./DelayDialog";
import { KeyStep } from "./KeyStep";
import { MicLevel } from "./MicLevel";
import { NoiseSwitch } from "./NoiseSwitch";
import { formatPoints } from "./points";
import { CharacterPick } from "./stage/CharacterPick";
import { VenuePick } from "./venues/VenuePick";
import { VenuesDialog } from "./venues/VenuesDialog";
import s from "./before.module.css";

const LEVELS: SingDifficulty[] = ["easy", "normal", "hard"];
/** What the list of microphones says for these two; no device has such an id. */
const SYSTEM = "";
const NONE = "-";

export function BeforeScreen({ song }: { song: KaraokeSong }) {
  return song.hasVoice ? <Choosing song={song} /> : <Voiceless song={song} />;
}

/** Without the original voice there is nothing to compare who sings with, so nothing to choose. */
function Voiceless({ song }: { song: KaraokeSong }) {
  const { t } = useTranslation();
  const loadDevices = useSinging((st) => st.loadDevices);
  useEffect(() => {
    // Only to know where it sounds, for how late that is: without it the song sounds the same.
    loadDevices().catch(() => {});
  }, [loadDevices]);
  const start = (e: FormEvent) => {
    e.preventDefault();
    useNav.getState().openSong("sing", song.itemId);
  };
  return (
    <div className={screen.screen}>
      <Header />
      <div className={s.before}>
        <Card song={song} />
        <form className={s.form} onSubmit={start} data-testid="before-singing">
          <Notice live={false} title={t("karaoke.before.voiceless.title")}>
            {t("karaoke.before.voiceless.body")}
          </Notice>
          <Key song={song} />
          <div className={s.actions}>
            <Start />
          </div>
        </form>
      </div>
    </div>
  );
}

function Header() {
  const { t } = useTranslation();
  return (
    <ScreenHeader
      title={t("karaoke.before.title")}
      back={{
        label: t("karaoke.back"),
        onClick: () => useNav.getState().navigate("karaoke"),
      }}
    />
  );
}

function Start() {
  const { t } = useTranslation();
  return (
    <Button type="submit" variant="primary" leadingIcon={MicVocal}>
      {t("karaoke.before.start")}
    </Button>
  );
}

/** Who sings, how hard and with which microphone: it is remembered from one song to the next. */
function Choosing({ song }: { song: KaraokeSong }) {
  const { t } = useTranslation();
  const singing = useSinging();
  const { devices, difficulty, choose, loadDevices } = singing;
  const [error, setError] = useState<CommandError | null>(null);
  const [measuring, setMeasuring] = useState(false);
  /** the place of who is choosing a character */
  const [picking, setPicking] = useState<number | null>(null);
  const [staging, setStaging] = useState(false);
  const microphone = useRef<HTMLSelectElement>(null);
  const deaf = isDeaf(singing);
  const scored = singing.scored && !deaf;

  // What was pressed to try again goes away, and the keyboard needs somewhere to be.
  const settle = () => microphone.current?.focus();
  const look = () => {
    settle();
    return loadDevices().then(
      () => setError(null),
      (e: unknown) => setError(toCommandError(e)),
    );
  };
  // Something may have been plugged in since the last song.
  useEffect(() => {
    let gone = false;
    loadDevices().catch((e: unknown) => gone || setError(toCommandError(e)));
    return () => {
      gone = true;
    };
  }, [loadDevices]);

  const start = (e: FormEvent) => {
    e.preventDefault();
    singing.remember();
    useNav.getState().openSong("sing", song.itemId);
  };

  const microphones = devices?.microphones ?? [];
  const usual = microphones.find((one) => one.default)?.name;
  return (
    <div className={screen.screen}>
      <Header />
      <div className={s.before}>
        <Card song={song} />
        <form className={s.form} onSubmit={start} data-testid="before-singing">
          {scored && (
            <>
              <Cast onPick={setPicking} />
              <div className={s.field}>
                <h2 className={s.label}>{t("karaoke.before.difficulty")}</h2>
                <SegmentedControl
                  className={s.levels}
                  label={t("karaoke.before.difficulty")}
                  value={difficulty}
                  onChange={(value) => choose({ difficulty: value })}
                  options={LEVELS.map((value) => ({ value, label: t(`karaoke.before.${value}`) }))}
                />
                <p className={s.hint}>{t(`karaoke.before.${difficulty}Hint`)}</p>
              </div>
              <VenuePick onPick={() => setStaging(true)} />
            </>
          )}
          {error && (
            <ErrorNotice
              code={error.code}
              detail={error.detail}
              actions={[{ label: t("common.retry"), primary: true, onClick: () => void look() }]}
            />
          )}
          <div className={s.field}>
            <Select
              ref={microphone}
              label={t("karaoke.before.microphone")}
              value={scored ? (microphoneOf(singing) ?? SYSTEM) : NONE}
              onChange={({ target: { value } }) =>
                choose(
                  value === NONE
                    ? { scored: false }
                    : { scored: true, microphone: value === SYSTEM ? null : value },
                )
              }
              options={[
                ...(deaf
                  ? []
                  : [
                      {
                        value: SYSTEM,
                        label: usual
                          ? t("karaoke.before.systemNamed", { name: usual })
                          : t("karaoke.before.system"),
                      },
                    ]),
                ...microphones.map(({ id, name }) => ({ value: id, label: name })),
                { value: NONE, label: t("karaoke.before.none") },
              ]}
            />
            {scored && (
              <>
                <MicLevel
                  microphone={microphoneOf(singing)}
                  clean={isClean(singing)}
                  on={!measuring}
                  onRetry={settle}
                />
                <NoiseSwitch className={s.noise} />
              </>
            )}
            {deaf && (
              <p className={s.hint}>
                {t("karaoke.before.absent")}{" "}
                <button type="button" className={s.link} onClick={() => void look()}>
                  {t("karaoke.before.retry")}
                </button>
              </p>
            )}
          </div>
          <Key song={song} />
          <Voice />
          <div className={s.actions}>
            <Start />
            {scored && (
              <Button leadingIcon={Clock} onClick={() => setMeasuring(true)}>
                {t("karaoke.delay.title")}
              </Button>
            )}
          </div>
          {scored && <p className={s.hint}>{t("karaoke.before.headphones")}</p>}
        </form>
      </div>
      {picking !== null && (
        <CharactersDialog
          seat={picking}
          name={singing.cast[picking] || t("karaoke.before.someone", { n: picking + 1 })}
          onClose={() => setPicking(null)}
        />
      )}
      {staging && <VenuesDialog onClose={() => setStaging(false)} />}
      {measuring && (
        <DelayDialog microphone={microphoneOf(singing)} onClose={() => setMeasuring(false)} />
      )}
    </div>
  );
}

function Card({ song }: { song: KaraokeSong }) {
  const { t } = useTranslation();
  const { itemId, title, best } = song;
  return (
    <section className={s.card} aria-label={title}>
      <Thumb src={song.thumbnail} width="100%" fallback={Music} className={s.cover} />
      <h2 className={s.title}>{title}</h2>
      <p className={s.length}>{formatDuration(Math.round(song.ms / 1000))}</p>
      {song.hasVoice && <Marks best={best} />}
      <Button
        className={s.review}
        variant="ghost"
        leadingIcon={NotebookPen}
        onClick={() => useNav.getState().openSong("lyrics", itemId)}
      >
        {t("karaoke.review")}
      </Button>
    </section>
  );
}

function Marks({ best }: Pick<KaraokeSong, "best">) {
  const { t } = useTranslation();
  return (
    <>
      <h3 className={s.label}>{t("karaoke.before.marks")}</h3>
      {best.length > 0 ? (
        <dl className={s.marks}>
          {best.map((mark) => (
            <div key={mark.difficulty}>
              <dt>{t(`karaoke.before.${mark.difficulty}`)}</dt>
              <dd className={s.points}>{formatPoints(mark.points)}</dd>
              <dd className={s.by}>{mark.name}</dd>
            </div>
          ))}
        </dl>
      ) : (
        <p className={s.hint}>{t("karaoke.before.noMarks")}</p>
      )}
    </>
  );
}

function Cast({ onPick }: { onPick: (seat: number) => void }) {
  const { t } = useTranslation();
  const { cast, known, setName, invite, dismiss } = useSinging();
  const names = useRef<HTMLOListElement>(null);
  /** the name that is next to be written, or read, after a change of who is there */
  const [at, setAt] = useState<{ name: number } | null>(null);
  useEffect(() => {
    if (at) names.current?.querySelectorAll("input")[at.name]?.focus();
  }, [at]);
  const free = known.filter((name) => !cast.includes(name)).slice(0, SINGERS_MAX);
  const add = (name?: string) => {
    invite(name);
    setAt({ name: cast.length });
  };
  return (
    <div className={s.field}>
      <h2 className={s.label}>{t("karaoke.before.who")}</h2>
      <ol ref={names} className={s.cast}>
        {cast.map((name, i) => (
          <li key={i}>
            <CharacterPick
              seat={i}
              name={name || t("karaoke.before.someone", { n: i + 1 })}
              onPick={() => onPick(i)}
            />
            <TextField
              label={t("karaoke.before.name", { n: i + 1 })}
              hideLabel
              fieldClassName={s.name}
              value={name}
              placeholder={t("karaoke.before.someone", { n: i + 1 })}
              maxLength={NAME_MAX}
              autoComplete="off"
              onChange={(e) => setName(i, e.target.value)}
            />
            {cast.length > 1 && (
              <IconButton
                icon={X}
                aria-label={t("karaoke.before.dismiss", {
                  name: name || t("karaoke.before.someone", { n: i + 1 }),
                })}
                onClick={() => {
                  dismiss(i);
                  setAt({ name: Math.max(0, i - 1) });
                }}
              />
            )}
          </li>
        ))}
      </ol>
      {cast.length < SINGERS_MAX && (
        <div className={s.invite}>
          <Button variant="ghost" size="sm" leadingIcon={UserRoundPlus} onClick={() => add()}>
            {t("karaoke.before.invite")}
          </Button>
          {free.map((name) => (
            <button
              key={name}
              type="button"
              className={s.known}
              aria-label={t("karaoke.before.inviteNamed", { name })}
              onClick={() => add(name)}
            >
              {name}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

/** For a voice that does not reach that high, or that low. */
function Key({ song }: { song: KaraokeSong }) {
  const { t } = useTranslation();
  return (
    <div className={s.field}>
      <h2 className={s.label}>{t("karaoke.key.label")}</h2>
      <KeyStep song={song} look="form" />
      <p className={s.hint}>{t("karaoke.key.hint")}</p>
    </div>
  );
}

/** How loud the original voice is; the music has its own one while the song plays. */
function Voice() {
  const { t } = useTranslation();
  const volume = useKaraoke((st) => st.volume);
  return (
    <label className={s.field}>
      <span className={s.label}>
        {t("karaoke.before.voice")}{" "}
        <span className={s.percent}>{Math.round(volume.voice * 100)} %</span>
      </span>
      <input
        type="range"
        className={s.range}
        aria-label={t("karaoke.before.voice")}
        min={0}
        max={100}
        step={5}
        value={Math.round(volume.voice * 100)}
        style={{ "--done": volume.voice } as CSSProperties}
        onChange={(e) =>
          useKaraoke.setState({ volume: { ...volume, voice: Number(e.target.value) / 100 } })
        }
      />
    </label>
  );
}
