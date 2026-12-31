import { useState, useSyncExternalStore, useMemo, type ReactNode } from "react";
import { FolderDown, FolderSearch, RefreshCw, RotateCcw, Send } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { api } from "../../../ipc/commands";
import { TRIED, type CharacterTrial, type CommandError } from "../../../ipc/types";
import { useCharacters } from "../../../store/characters";
import { Button, ErrorNotice, Notice } from "../../../ui";
import { Theater } from "../stage/Theater";
import { Doing, InSight } from "./parts";
import { PRETEND_NOTES, PRETEND_PULSE, Pretender, linesAt, streakOf } from "./pretend";
import s from "./characters.module.css";

type Part = "save" | "try" | "send";

/** To draw a character: the steps, and a small stage where it sings as soon as it is read. */
export function Own() {
  const { t } = useTranslation();
  const trial = useCharacters((st) => st.trial);
  const [folder, setFolder] = useState<string | null>(null);
  const [sent, setSent] = useState(false);
  const [failed, setFailed] = useState<{ part: Part; error: CommandError } | null>(null);
  /** each time that it comes on stage */
  const [round, setRound] = useState(0);
  const failing = (part: Part) => (error: CommandError | null) =>
    setFailed(error && { part, error });
  const errorOf = (part: Part) =>
    failed?.part === part && (
      <InSight of={failed}>
        <ErrorNotice code={failed.error.code} detail={failed.error.detail} />
      </InSight>
    );

  const tryOut = async (again: boolean) => {
    setSent(false);
    if (await useCharacters.getState().tryOut(again)) setRound((n) => n + 1);
  };
  const send = async () => {
    try {
      await api.karaokeCharacterSend();
      setSent(true);
    } catch (e) {
      // Somebody went on painting: what is wrong now says more than the failure.
      await tryOut(true);
      if (!useCharacters.getState().trial?.fault) throw e;
    }
  };
  const character = trial?.character ?? null;
  // For who asked for less motion it does not sing: it is only seen.
  const [still] = useState(() => matchMedia("(prefers-reduced-motion: reduce)").matches);
  return (
    <div className={s.own}>
      <div className={s.trial}>
        {character ? (
          <Trying key={round} still={still} />
        ) : (
          <div className={s.stage}>
            <p className={s.waits}>{t(`karaoke.characters.own.${trial ? "fix" : "waits"}`)}</p>
          </div>
        )}
        {character && (
          <div className={s.credit}>
            <p className={s.name}>
              {t("karaoke.characters.own.sings", {
                name: character.data.name,
                author: character.author,
              })}
            </p>
            {!still && (
              <Button
                variant="ghost"
                size="sm"
                leadingIcon={RotateCcw}
                onClick={() => setRound((n) => n + 1)}
              >
                {t("karaoke.characters.own.encore")}
              </Button>
            )}
          </div>
        )}
      </div>
      <ol className={s.steps}>
        <Step part="save">
          <Doing
            leadingIcon={FolderDown}
            run={async () => setFolder((await api.karaokeCharacterTemplate()) ?? folder)}
            onFail={failing("save")}
          >
            {t("karaoke.characters.own.save.action")}
          </Doing>
          {folder && (
            <p className={s.note} role="status">
              {t("karaoke.characters.own.save.done")} <span className={s.path}>{folder}</span>
            </p>
          )}
          {errorOf("save")}
        </Step>
        <Step part="paint" />
        <Step part="try">
          <div className={s.actions}>
            {trial && (
              <Doing
                variant="primary"
                leadingIcon={RefreshCw}
                run={() => tryOut(true)}
                onFail={failing("try")}
              >
                {t("karaoke.characters.own.try.again")}
              </Doing>
            )}
            <Doing
              variant={trial ? "secondary" : "primary"}
              leadingIcon={FolderSearch}
              run={() => tryOut(false)}
              onFail={failing("try")}
            >
              {t(`karaoke.characters.own.try.${trial ? "other" : "action"}`)}
            </Doing>
          </div>
          {trial && (
            <p className={s.note}>
              {t("karaoke.characters.own.try.folder")}{" "}
              <span className={s.path}>{trial.folder}</span>
            </p>
          )}
          <div role="status">
            {trial?.fault && (
              <InSight of={trial}>
                <Fault {...trial} />
              </InSight>
            )}
            {character && (
              <span className="visually-hidden">
                {t("karaoke.characters.own.works", { name: character.data.name })}
              </span>
            )}
          </div>
          {errorOf("try")}
        </Step>
        <Step part="send">
          <Doing leadingIcon={Send} disabled={!character} run={send} onFail={failing("send")}>
            {t("karaoke.characters.own.send.action")}
          </Doing>
          {sent && (
            <p className={s.note} role="status">
              {t("karaoke.characters.own.send.sent")}
            </p>
          )}
          {errorOf("send")}
        </Step>
      </ol>
    </div>
  );
}

function Step({ part, children }: { part: Part | "paint"; children?: ReactNode }) {
  const { t } = useTranslation();
  return (
    <li>
      <h3 className={s.step}>{t(`karaoke.characters.own.${part}.title`)}</h3>
      <p className={s.note}>{t(`karaoke.characters.own.${part}.body`)}</p>
      {children}
    </li>
  );
}

/** What has to be fixed, and in which piece. */
function Fault({ fault, piece }: Pick<CharacterTrial, "fault" | "piece">) {
  const { t } = useTranslation();
  if (!fault) return null;
  const { title, body } = faultText(t, fault, piece);
  return (
    <Notice tone="warning" live={false} title={title}>
      {body}
    </Notice>
  );
}

function faultText(
  t: TFunction,
  fault: NonNullable<CharacterTrial["fault"]>,
  piece: CharacterTrial["piece"],
) {
  const called = t(`karaoke.characters.piece.${piece ?? "some"}`);
  const first = called.charAt(0).toLocaleUpperCase() + called.slice(1);
  return {
    title: t(`karaoke.characters.fault.${fault}.title`, { piece: called, Piece: first }),
    body: t(`karaoke.characters.fault.${fault}.body`),
  };
}

const CAST = [TRIED];

/** The one of the folder sings some lines on a small stage, and says goodbye. */
function Trying({ still }: { still: boolean }) {
  const [singer] = useState(() => new Pretender(still));
  const over = useSyncExternalStore(singer.onFrame, () => singer.view.state?.phase === "ended");
  const lines = useSyncExternalStore(singer.onFrame, () => linesAt(singer.heard()));
  const streak = useMemo(() => streakOf(lines), [lines]);
  const [decor, setDecor] = useState(true);
  return (
    <div className={s.theater}>
      <Theater
        alone
        singer={singer}
        notes={PRETEND_NOTES}
        pulse={PRETEND_PULSE}
        cast={CAST}
        scene={over ? { at: "results", first: [0], record: false } : { at: "song", who: 0 }}
        streak={streak}
        cover={null}
        decor={decor}
        onSlow={() => setDecor(false)}
      />
    </div>
  );
}
