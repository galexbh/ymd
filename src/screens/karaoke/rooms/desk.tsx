// What the card under the wings is made of, for whoever opened the room and for whoever came.
import { useId, useState, type ReactNode } from "react";
import { Download, LoaderCircle, Music, Ticket, VenetianMask } from "lucide-react";
import { useTranslation } from "react-i18next";
import { toCommandError } from "../../../ipc/commands";
import type { CommandError, RoomPerson, SingDifficulty } from "../../../ipc/types";
import { useCharacters } from "../../../store/characters";
import { Button, ErrorNotice, Icon, SegmentedControl, Thumb } from "../../../ui";
import { listed } from "./words";
import s from "./room.module.css";

const LEVELS: SingDifficulty[] = ["easy", "normal", "hard"];

/** What is sung, and at its right what can be done about it. */
export function SongRow({
  title,
  fact,
  cover = null,
  children,
}: {
  title: string;
  fact: string;
  cover?: string | null;
  children?: ReactNode;
}) {
  return (
    <div className={s.song}>
      <Thumb src={cover} width="3.25rem" fallback={Music} className={s.cover} />
      <div className={s.songText}>
        <h2 title={title}>{title}</h2>
        <p>{fact}</p>
      </div>
      {children}
    </div>
  );
}

/** How hard it is, and what that changes. Only whoever opened the room chooses it. */
export function Difficulty({
  value,
  onChange,
}: {
  value: SingDifficulty;
  onChange?: (value: SingDifficulty) => void;
}) {
  const { t } = useTranslation();
  const label = t("karaoke.before.difficulty");
  return (
    <div className={s.level}>
      {onChange ? (
        <SegmentedControl
          className={s.levels}
          label={label}
          value={value}
          onChange={onChange}
          options={LEVELS.map((one) => ({ value: one, label: t(`karaoke.before.${one}`) }))}
        />
      ) : (
        <p className={s.chosen}>
          {label}: <b>{t(`karaoke.before.${value}`)}</b>
        </p>
      )}
      <p className={s.levelHint}>{t(`karaoke.before.${value}Hint`)}</p>
    </div>
  );
}

/** One sentence that says how things are, and what else can be done. With a number that does not stop
 * changing, `aloud` is what a screen reader says of it, once. */
export function Says({
  children,
  aloud = null,
  action,
}: {
  children: string;
  aloud?: string | null;
  action?: ReactNode;
}) {
  return (
    <div className={s.says}>
      <p className={aloud === null ? undefined : "visually-hidden"} role="status">
        {aloud ?? children}
      </p>
      {aloud !== null && <p>{children}</p>}
      {action}
    </div>
  );
}

/** Somebody does not stop calling at the door: the way of leaving them out for good. */
export function ChangeInvitation({ onChange }: { onChange: () => void }) {
  const { t } = useTranslation();
  const about = useId();
  return (
    <div className={s.says}>
      <p id={about}>
        <Icon icon={Ticket} size={18} className={s.rowIcon} />
        {t("karaoke.room.door.changeHint")}
      </p>
      <Button size="sm" aria-describedby={about} onClick={onChange}>
        {t("karaoke.room.door.change")}
      </Button>
    </div>
  );
}

/** Some of them have characters that are not in this computer. */
export function Strangers({ people }: { people: RoomPerson[] }) {
  const { t } = useTranslation();
  const getting = useCharacters((st) => st.getting);
  const [error, setError] = useState<CommandError | null>(null);
  const ids = [...new Set(people.flatMap(({ character }) => (character ? [character.id] : [])))];
  const get = async () => {
    setError(null);
    // One that left the gallery does not stop the others.
    const got = await Promise.allSettled(ids.map((id) => useCharacters.getState().get(id)));
    const failed = got.find((one) => one.status === "rejected");
    if (failed) setError(toCommandError(failed.reason));
  };
  if (ids.length === 0) return null;
  if (error) {
    return (
      <ErrorNotice
        code={error.code}
        detail={error.detail || undefined}
        actions={[{ label: t("common.retry"), primary: true, onClick: () => void get() }]}
        onDismiss={() => setError(null)}
      />
    );
  }
  const names = listed(people.map((one) => one.name));
  return (
    <div className={s.says}>
      <p>
        <Icon icon={VenetianMask} size={18} className={s.rowIcon} />
        {t(`karaoke.room.strangers.${people.length === 1 ? "one" : "many"}`, { names })}
      </p>
      <Button
        size="sm"
        leadingIcon={Download}
        loading={ids.some((id) => getting.includes(id))}
        onClick={() => void get()}
      >
        {t("karaoke.room.strangers.get", { count: ids.length })}
      </Button>
    </div>
  );
}

/** This computer lost the connection: ymd looks for it by itself. */
export function Lost() {
  const { t } = useTranslation();
  return (
    <div className={s.lost} role="status">
      <Icon icon={LoaderCircle} size={20} className={s.turning} />
      <div>
        <h2>{t("karaoke.room.lost.title")}</h2>
        <p>{t("karaoke.room.lost.body")}</p>
      </div>
    </div>
  );
}
