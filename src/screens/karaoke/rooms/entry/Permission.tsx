// How ymd gets the permission of Cloudflare: with a button there, or one that the person creates and
// copies.
import { useEffect, useRef, useState, type FormEvent } from "react";
import { ClipboardPaste, ExternalLink } from "lucide-react";
import { Trans, useTranslation } from "react-i18next";
import { api, toCommandError } from "../../../../ipc/commands";
import type { CommandError, RoomAccount, RoomServer } from "../../../../ipc/types";
import { useRooms } from "../../../../store/rooms";
import { Button, TextField } from "../../../../ui";
import { RoomError } from "../RoomError";
import { openPage } from "./links";
import { Moment, Waiting, Warnings, WideWarning } from "./parts";
import s from "./entry.module.css";

const bold = { b: <b /> };

export function InBrowser({ page, onCancel }: { page: string | null; onCancel: () => void }) {
  const { t } = useTranslation();
  return (
    <Moment title={t("karaoke.online.browser.title")}>
      <p>{t("karaoke.online.browser.body")}</p>
      <Waiting>{t("karaoke.online.browser.waiting")}</Waiting>
      <div className={s.actions}>
        <Button leadingIcon={ExternalLink} onClick={() => openPage(page)}>
          {t("karaoke.online.again")}
        </Button>
        <Button variant="ghost" onClick={onCancel}>
          {t("common.cancel")}
        </Button>
      </div>
    </Moment>
  );
}

export function ByHand({ page, onCancel }: { page: string | null; onCancel: () => void }) {
  const { t } = useTranslation();
  const [pasting, setPasting] = useState(false);
  return (
    <Moment
      title={t("karaoke.online.byHand.title")}
      aside={
        <Warnings title={t("karaoke.online.byHand.accept")}>
          <WideWarning byHand />
        </Warnings>
      }
    >
      <ol className={s.guide}>
        <li>
          <p>
            <Trans i18nKey="karaoke.online.byHand.open" components={bold} />
          </p>
          <Button variant="primary" trailingIcon={ExternalLink} onClick={() => openPage(page)}>
            {t("karaoke.online.byHand.openIt")}
          </Button>
        </li>
        <li>
          <p>{t("karaoke.online.byHand.copy")}</p>
          {pasting ? <PasteForm /> : <Waiting>{t("karaoke.online.byHand.waiting")}</Waiting>}
        </li>
      </ol>
      <div className={s.actions}>
        <Button variant="ghost" leadingIcon={ClipboardPaste} onClick={() => setPasting(!pasting)}>
          {t(pasting ? "karaoke.online.byHand.detect" : "karaoke.online.byHand.paste")}
        </Button>
        <Button variant="ghost" onClick={onCancel}>
          {t("common.cancel")}
        </Button>
      </div>
    </Moment>
  );
}

/** The permission is only in its field, and leaves it as soon as ymd has it. */
function PasteForm() {
  const { t } = useTranslation();
  const field = useRef<HTMLInputElement>(null);
  const [error, setError] = useState<CommandError | null>(null);
  useEffect(() => field.current?.focus(), []);
  const give = async (e: FormEvent) => {
    e.preventDefault();
    const text = field.current!.value;
    if (!text.trim()) return field.current!.focus();
    field.current!.value = "";
    try {
      await api.roomServerPaste(text);
    } catch (reason) {
      setError(toCommandError(reason));
      field.current?.focus();
    }
  };
  const wrong = error?.code === "cloudflare_permission";
  return (
    <form className={s.give} onSubmit={(e) => void give(e)}>
      <div className={s.paste}>
        <TextField
          ref={field}
          label={t("karaoke.online.byHand.field")}
          hideLabel
          type="password"
          mono
          autoComplete="off"
          spellCheck={false}
          placeholder={t("karaoke.online.byHand.placeholder")}
          fieldClassName={s.grow}
          aria-invalid={wrong || undefined}
          onChange={() => setError(null)}
        />
        <Button type="submit">{t("karaoke.online.byHand.use")}</Button>
      </div>
      {wrong ? (
        <p className={s.wrong} role="alert">
          {t("karaoke.online.byHand.wrong")}
        </p>
      ) : (
        error && <RoomError code={error.code} detail={error.detail} />
      )}
    </form>
  );
}

/** The permission is for several accounts, and the server goes in one. */
export function Accounts({ server, onCancel }: { server: RoomServer; onCancel: () => void }) {
  const { t } = useTranslation();
  const { byHand, makeServer } = useRooms();
  const [chosen, choose] = useState<RoomAccount>(server.accounts[0]);
  return (
    <Moment id="room-accounts" title={t("karaoke.online.accounts.title")}>
      <p>{t("karaoke.online.accounts.body")}</p>
      <div role="radiogroup" aria-labelledby="room-accounts" className={s.accounts}>
        {server.accounts.map((account) => (
          <label key={account.id}>
            <input
              type="radio"
              name="room-account"
              checked={chosen.id === account.id}
              onChange={() => choose(account)}
            />
            <span>{account.name}</span>
          </label>
        ))}
      </div>
      <div className={s.actions}>
        <Button variant="primary" onClick={() => void makeServer(chosen.id, byHand)}>
          {t("karaoke.online.accounts.use")}
        </Button>
        <Button variant="ghost" onClick={onCancel}>
          {t("common.cancel")}
        </Button>
      </div>
    </Moment>
  );
}
