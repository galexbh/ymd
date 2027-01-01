import { useState, type ReactNode } from "react";
import { FolderDown, FolderSearch, RefreshCw, RotateCcw, Send } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { CommandError } from "../../../ipc/types";
import { Button, ErrorNotice, Notice } from "../../../ui";
import type { Kind } from "./kind";
import { Doing, InSight } from "./parts";
import s from "./shelf.module.css";

type Part = "save" | "try" | "send";

/** To draw one: the steps, and a small stage where it is seen as soon as it is read. */
export function Own({ kind }: { kind: Kind }) {
  const { t } = useTranslation();
  const trial = kind.use((st) => st.trial);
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
    if (await kind.use.getState().tryOut(again)) setRound((n) => n + 1);
  };
  const send = async () => {
    try {
      await kind.send();
      setSent(true);
    } catch (e) {
      // Somebody went on painting: what is wrong now says more than the failure.
      await tryOut(true);
      if (!kind.use.getState().trial?.fault) throw e;
    }
  };
  const one = trial?.one ?? null;
  // For who asked for less motion it does not sing: it is only seen.
  const [still] = useState(() => matchMedia("(prefers-reduced-motion: reduce)").matches);
  return (
    <div className={s.own}>
      <div className={s.trial}>
        {one ? (
          <kind.Trying key={round} still={still} />
        ) : (
          <div className={kind.look.empty}>
            <p className={s.waits}>{t(`karaoke.${kind.name}.own.${trial ? "fix" : "waits"}`)}</p>
          </div>
        )}
        {one && (
          <div className={s.credit}>
            <p className={s.name}>
              {t("karaoke.characters.own.sings", {
                name: one.data.name,
                author: one.author,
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
        <Step kind={kind} part="save">
          <Doing
            leadingIcon={FolderDown}
            run={async () => setFolder((await kind.template()) ?? folder)}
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
        <Step kind={kind} part="paint" />
        <Step kind={kind} part="try">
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
                <Notice tone="warning" live={false} title={kind.fault(t, trial).title}>
                  {kind.fault(t, trial).body}
                </Notice>
              </InSight>
            )}
            {one && (
              <span className="visually-hidden">
                {t(`karaoke.${kind.name}.own.works`, { name: one.data.name })}
              </span>
            )}
          </div>
          {errorOf("try")}
        </Step>
        <Step kind={kind} part="send">
          <Doing leadingIcon={Send} disabled={!one} run={send} onFail={failing("send")}>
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

function Step({
  kind,
  part,
  children,
}: {
  kind: Kind;
  part: Part | "paint";
  children?: ReactNode;
}) {
  const { t } = useTranslation();
  return (
    <li>
      <h3 className={s.step}>{t(`karaoke.${kind.name}.own.${part}.title`)}</h3>
      <p className={s.note}>{t(`karaoke.${kind.name}.own.${part}.body`)}</p>
      {children}
    </li>
  );
}
