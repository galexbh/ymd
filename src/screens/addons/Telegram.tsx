// The Telegram add-on. Unlike the others there is nothing to install: turning it on is creating a
// bot (step 1) and pressing its start button (step 2). ymd finds out about both by itself.
import { useEffect, useId, useRef, useState, type FormEvent, type ReactNode } from "react";
import {
  CircleAlert,
  CircleDashed,
  ClipboardPaste,
  Copy,
  ExternalLink,
  LoaderCircle,
  PowerOff,
  type LucideIcon,
} from "lucide-react";
import { Trans, useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import cover from "../../assets/addons/telegram.webp";
import fromCatalog from "../../assets/addons/telegram-catalog.webp";
import fromPhone from "../../assets/addons/telegram-share.webp";
import { copyText, openExternal, osPlatform } from "../../app/native";
import { api, toCommandError } from "../../ipc/commands";
import type { CommandError, ErrorCode, TelegramStatus } from "../../ipc/types";
import { chatAddress } from "../../store/telegram";
import { Button, Dialog, ErrorNotice, Icon, Notice, StatusChip, TextField } from "../../ui";
import { megabytes } from "../shared/labels";
import screen from "../shared/screen.module.css";
import s from "./addons.module.css";

const BOTFATHER = "https://t.me/botfather?startapp";
const BOT_NAME = "ymd";
/** How often it looks for the key, and the longest it waits when Telegram does not answer well. */
const LOOK_MS = 1000;
const LOOK_MAX_MS = 30_000;
const COPIED_MS = 1500;

const FEATURES = [
  { key: "phone", image: fromPhone },
  { key: "catalog", image: fromCatalog },
] as const;

/** A name for the bot that is probably free: they are unique in all of Telegram. */
function freeName(): string {
  const letters = "abcdefghijkmnpqrstuvwxyz23456789";
  const random = crypto.getRandomValues(new Uint8Array(6));
  return `ymd_${Array.from(random, (n) => letters[n % letters.length]).join("")}_bot`;
}

const open = (address: string) => void openExternal(address).catch(() => {});

function chip(t: TFunction, { stage, chatTrouble }: TelegramStatus) {
  // A moment without a connection solves itself: only what waits for the person is told.
  if (stage === "on" && chatTrouble && chatTrouble !== "telegram_unreachable") {
    return { stage: "error" as const, label: t("telegram.state.stopped") };
  }
  const label = t(`telegram.state.${stage}`);
  if (stage === "on") return { stage: "done" as const, label };
  return {
    stage: "queued" as const,
    label,
    icon: stage === "off" ? CircleDashed : CircleAlert,
  };
}

export function TelegramCard({ status, onOpen }: { status: TelegramStatus; onOpen: () => void }) {
  const { t } = useTranslation();
  return (
    <button
      type="button"
      className={`card ${s.card}`}
      data-testid="addon-telegram"
      aria-haspopup="dialog"
      onClick={onOpen}
    >
      <img className={s.cover} src={cover} alt="" width={1120} height={747} />
      <span className={s.cardBody}>
        <span className={s.name}>Telegram</span>
        <span className={s.tagline}>{t("addons.telegram.tagline")}</span>
        <StatusChip {...chip(t, status)} className={s.state} />
      </span>
    </button>
  );
}

export function TelegramDialog({
  status,
  open: isOpen,
  onClose,
}: {
  status: TelegramStatus;
  open: boolean;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [setup, setSetup] = useState(false);
  const [turningOff, setTurningOff] = useState(false);
  const { stage } = status;
  // The steps follow what there is: a bot, and then an account.
  const view = stage === "on" || !setup ? "about" : stage === "off" ? "create" : "link";
  const about = useId();
  const main = useRef<HTMLButtonElement>(null);

  // The button that was pressed goes away with its step: the main one takes the focus, once it can
  // be used.
  useEffect(() => {
    if (isOpen && !turningOff && document.activeElement === document.body) main.current?.focus();
  }, [isOpen, turningOff, view, stage, status.link, status.chatTrouble]);

  const close = () => {
    setSetup(false);
    onClose();
  };
  const shared = { status, main, onCancel: close };

  return (
    <>
      <Dialog
        wide
        open={isOpen}
        onClose={close}
        title="Telegram"
        describedBy={isOpen && view === "about" ? about : undefined}
        // Each step puts its own buttons.
        footer={
          view === "about" && (
            <>
              {stage !== "off" && (
                <Button
                  variant="ghost"
                  leadingIcon={PowerOff}
                  onClick={() => {
                    // Once off, it starts from the beginning.
                    setSetup(false);
                    setTurningOff(true);
                  }}
                >
                  {t("telegram.turnOff")}
                </Button>
              )}
              {stage === "on" ? (
                <Button
                  key="chat"
                  ref={main}
                  data-autofocus
                  variant="primary"
                  leadingIcon={ExternalLink}
                  onClick={() => open(chatAddress(status.bot!))}
                >
                  {t("telegram.openChat")}
                </Button>
              ) : (
                <Button
                  key="setup"
                  ref={main}
                  data-autofocus
                  variant="primary"
                  onClick={() => setSetup(true)}
                >
                  {t(stage === "off" ? "telegram.activate" : "telegram.link")}
                </Button>
              )}
            </>
          )
        }
      >
        {view === "about" && <About id={about} status={status} />}
        {view === "create" && <CreateStep {...shared} />}
        {view === "link" && <LinkStep {...shared} />}
      </Dialog>
      <OffDialog open={isOpen && turningOff} onClose={() => setTurningOff(false)} />
    </>
  );
}

/** What it is for, or what it is linked to. */
function About({ id, status }: { id: string; status: TelegramStatus }) {
  const { t } = useTranslation();
  const { stage, account, bot, chatTrouble } = status;
  const size = megabytes(status.fileLimit);
  return (
    <>
      <div className={s.intro}>
        <img className={s.hero} src={cover} alt="" width={1120} height={747} />
        <div className={s.introText}>
          <StatusChip {...chip(t, status)} className={s.state} />
          <p id={id}>
            {stage === "off"
              ? t("addons.telegram.about")
              : stage === "on"
                ? t("telegram.on.about")
                : t("telegram.unlinked", { bot: `@${bot}` })}
          </p>
          <p className={screen.muted}>
            {t(stage === "on" ? "telegram.on.how" : "addons.telegram.how")}
          </p>
        </div>
      </div>
      {stage === "off" && (
        <>
          <Notice live={false} title={t("telegram.online.title")}>
            {t("telegram.online.body")}
          </Notice>
          <ul className={s.features}>
            {FEATURES.map(({ key, image }) => (
              <li key={key} className={s.feature}>
                <img src={image} alt="" width={720} height={480} />
                <h3>{t(`addons.telegram.features.${key}.title`)}</h3>
                <p>{t(`addons.telegram.features.${key}.body`)}</p>
              </li>
            ))}
          </ul>
        </>
      )}
      {stage === "on" && chatTrouble && <ChatTrouble key={chatTrouble} code={chatTrouble} />}
      {stage !== "off" && !status.kept && <NotKept />}
      {stage === "on" && status.trouble && (
        <Notice tone="warning" title={t("telegram.on.notKept.title")}>
          {t("telegram.on.notKept.body")}
        </Notice>
      )}
      <dl className={s.facts}>
        {stage === "off" && (
          <Fact name={t("addons.facts.download")}>{t("telegram.facts.download")}</Fact>
        )}
        {account && (
          <Fact name={t("telegram.facts.account")}>
            {account.username ? `${account.name} (@${account.username})` : account.name}
          </Fact>
        )}
        {bot && <Fact name={t("telegram.facts.bot")}>@{bot}</Fact>}
        {stage === "on" && <Fact name={t("telegram.facts.format")}>{t("telegram.on.format")}</Fact>}
        <Fact name={t("telegram.facts.limit")}>
          {t(stage === "on" ? "telegram.on.limit" : "telegram.size", { size })}
        </Fact>
      </dl>
    </>
  );
}

const Fact = ({ name, children }: { name: string; children: ReactNode }) => (
  <div>
    <dt>{name}</dt>
    <dd>{children}</dd>
  </div>
);

/** Why ymd takes no links from the chat. Without a connection it tries again by itself, and a key
 * that is of no use needs a new one: only the rest can be asked for again. */
function ChatTrouble({ code }: { code: ErrorCode }) {
  const { t } = useTranslation();
  const [working, setWorking] = useState(false);
  const [failure, setFailure] = useState<CommandError | null>(null);
  if (code === "telegram_unreachable") {
    return (
      <Notice tone="warning" title={t("telegram.chat.offline.title")}>
        {t("telegram.chat.offline.body")}
      </Notice>
    );
  }
  const listen = async () => {
    setWorking(true);
    setFailure(null);
    try {
      await api.telegramListen();
    } catch (e) {
      setFailure(toCommandError(e));
    }
    setWorking(false);
  };
  const why = code === "telegram_key" ? "key" : code === "telegram_busy" ? "busy" : "stopped";
  const told = failure ? "failed" : why;
  return (
    <Notice
      tone="error"
      title={t(`telegram.chat.${told}.title`)}
      detail={failure?.detail}
      actions={
        why === "key"
          ? undefined
          : [
              {
                label: t("telegram.chat.again"),
                primary: true,
                loading: working,
                onClick: () => void listen(),
              },
            ]
      }
    >
      {t(`telegram.chat.${told}.body`)}
    </Notice>
  );
}

/** There is no keychain in this system. */
function NotKept() {
  const { t } = useTranslation();
  return (
    <Notice tone="warning" title={t("telegram.linking.notKept.title")}>
      {t("telegram.linking.notKept.body")}
    </Notice>
  );
}

interface StepProps {
  status: TelegramStatus;
  main: React.RefObject<HTMLButtonElement | null>;
  onCancel: () => void;
}

function StepHead({ n, title }: { n: number; title: string }) {
  const { t } = useTranslation();
  return (
    <div>
      <p className={s.count}>{t("telegram.step", { n })}</p>
      <h3 className={s.stepTitle}>{title}</h3>
    </div>
  );
}

const Waiting = ({ icon = LoaderCircle, children }: { icon?: LucideIcon; children: ReactNode }) => (
  <p className={s.waiting} role="status">
    <Icon icon={icon} size={16} className={icon === LoaderCircle ? s.turning : undefined} />
    <span>{children}</span>
  </p>
);

const bold = { b: <b /> };

/** Step 1: the person creates the bot and copies its key, that ymd takes from the clipboard. */
function CreateStep({ status, main, onCancel }: StepProps) {
  const { t } = useTranslation();
  const [name] = useState(freeName);
  const [byHand, setByHand] = useState(false);
  const [failure, setFailure] = useState<CommandError | null>(null);
  // Reading the clipboard asks for permission in macOS, so there it is only when coming back.
  const onFocusOnly = osPlatform() === "macos";
  useKeyWatch(!byHand, onFocusOnly, setFailure);

  // It can also be why the bot there was is of no use.
  const code = failure?.code ?? status.trouble;
  return (
    <>
      <StepHead n={1} title={t("telegram.create.title")} />
      {code && <KeyTrouble code={code} detail={failure?.detail} again={!byHand && !onFocusOnly} />}
      <ol className={s.steps}>
        <li>
          <p>
            <Trans i18nKey="telegram.create.open" components={bold} />
          </p>
        </li>
        <li>
          <p>{t("telegram.create.fields")}</p>
          <CopyValue label="Bot Name" value={BOT_NAME} />
          <CopyValue label="t.me/" value={name} />
        </li>
        <li>
          <p>
            <Trans i18nKey="telegram.create.finish" components={bold} />
          </p>
          {byHand ? (
            <KeyForm onFailure={setFailure} />
          ) : (
            <Waiting>
              {t(onFocusOnly ? "telegram.create.waitingFocus" : "telegram.create.waiting")}
            </Waiting>
          )}
        </li>
      </ol>
      {!byHand && <p className={s.small}>{t("telegram.create.clipboard")}</p>}
      <div className={s.stepFoot}>
        <Button
          variant="ghost"
          className={s.aside}
          leadingIcon={ClipboardPaste}
          onClick={() => {
            setFailure(null);
            setByHand(!byHand);
          }}
        >
          {t(byHand ? "telegram.create.detect" : "telegram.create.byHand")}
        </Button>
        <Button variant="ghost" onClick={onCancel}>
          {t("common.cancel")}
        </Button>
        <Button
          ref={main}
          variant="primary"
          leadingIcon={ExternalLink}
          onClick={() => open(BOTFATHER)}
        >
          {t("telegram.create.openBotFather")}
        </Button>
      </div>
    </>
  );
}

/** Asks ymd to look at the clipboard, once and again, until there is a bot. */
function useKeyWatch(
  active: boolean,
  onFocusOnly: boolean,
  onFailure: (update: (last: CommandError | null) => CommandError | null) => void,
) {
  useEffect(() => {
    if (!active) return;
    let alive = true;
    let looking = false;
    let wait = LOOK_MS;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const look = async () => {
      if (looking) return;
      looking = true;
      clearTimeout(timer);
      try {
        await api.telegramLookForKey();
        wait = LOOK_MS;
        // What it says of a key stays until there is another one.
        if (alive) onFailure((last) => (last?.code === "telegram_unreachable" ? null : last));
      } catch (e) {
        const error = toCommandError(e);
        // ymd remembers a key that is of no use. Anything else is asked again, less each time.
        const known = error.code === "telegram_key" || error.code === "telegram_busy";
        wait = known ? LOOK_MS : Math.min(wait * 2, LOOK_MAX_MS);
        if (alive) onFailure((last) => (last?.code === error.code ? last : error));
      }
      looking = false;
      if (alive && !onFocusOnly) timer = setTimeout(() => void look(), wait);
    };
    const now = () => void look();
    window.addEventListener("focus", now);
    if (!onFocusOnly) now();
    return () => {
      alive = false;
      clearTimeout(timer);
      window.removeEventListener("focus", now);
    };
  }, [active, onFocusOnly, onFailure]);
}

/** `again`: ymd tries by itself. */
function KeyTrouble({
  code,
  detail,
  again,
}: {
  code: CommandError["code"];
  detail?: string;
  again: boolean;
}) {
  const { t } = useTranslation();
  const known =
    code === "telegram_key" ? "wrong" : code === "telegram_unreachable" ? "unreachable" : null;
  if (!known) return <ErrorNotice code={code} detail={detail} />;
  return (
    <Notice tone="error" title={t(`telegram.create.${known}.title`)}>
      {t(`telegram.create.${known}.body`)}
      {again && known === "unreachable" && ` ${t("telegram.create.unreachable.again")}`}
    </Notice>
  );
}

function CopyValue({ label, value }: { label: string; value: string }) {
  const { t } = useTranslation();
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    if (!copied) return;
    const id = setTimeout(() => setCopied(false), COPIED_MS);
    return () => clearTimeout(id);
  }, [copied]);
  return (
    <div className={s.value}>
      <span className={s.valueName}>{label}</span>
      <code>{value}</code>
      <Button
        size="sm"
        variant="ghost"
        leadingIcon={Copy}
        aria-label={copied ? undefined : t("telegram.create.copyNamed", { value })}
        onClick={async () => setCopied(await copyText(value))}
      >
        {t(copied ? "common.copied" : "common.copy")}
      </Button>
    </div>
  );
}

function KeyForm({ onFailure }: { onFailure: (error: CommandError | null) => void }) {
  const { t } = useTranslation();
  const [key, setKey] = useState("");
  const [saving, setSaving] = useState(false);
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => field.current?.focus(), []);
  const save = async (e: FormEvent) => {
    e.preventDefault();
    if (!key.trim() || saving) return;
    setSaving(true);
    onFailure(null);
    try {
      await api.telegramSetKey(key);
    } catch (reason) {
      onFailure(toCommandError(reason));
      setSaving(false);
    }
  };
  return (
    <form className={s.byHand} onSubmit={(e) => void save(e)}>
      <TextField
        ref={field}
        mono
        type="password"
        autoComplete="off"
        spellCheck={false}
        label={t("telegram.create.key")}
        value={key}
        onChange={(e) => setKey(e.target.value)}
      />
      <Button type="submit" loading={saving} disabled={!key.trim()}>
        {t("telegram.create.save")}
      </Button>
    </form>
  );
}

/** Step 2: the person presses the start button of the bot, with an address that works once. */
function LinkStep({ status, main, onCancel }: StepProps) {
  const { t } = useTranslation();
  const [asking, setAsking] = useState(true);
  const [failure, setFailure] = useState<CommandError | null>(null);
  const { link, trouble } = status;

  const alive = useRef(false);
  const ask = async () => {
    try {
      await api.telegramLink();
    } catch (e) {
      if (alive.current) setFailure(toCommandError(e));
    }
    if (alive.current) setAsking(false);
    // It was closed before there was an address.
    else void api.telegramStopLinking().catch(() => {});
  };
  useEffect(() => {
    alive.current = true;
    void ask();
    return () => {
      // Nobody is waiting any more, and ymd stops listening to the bot.
      alive.current = false;
      void api.telegramStopLinking().catch(() => {});
    };
  }, []);

  const code = failure?.code ?? (link ? null : trouble);
  return (
    <>
      <StepHead n={2} title={t("telegram.linking.title")} />
      {status.kept ? (
        <Notice tone="success" title={t("telegram.linking.saved.title")}>
          {t("telegram.linking.saved.body")}
        </Notice>
      ) : (
        <NotKept />
      )}
      <p>
        <Trans i18nKey="telegram.linking.open" components={bold} />
      </p>
      {link || asking ? (
        <>
          <Waiting>
            {t(
              trouble === "telegram_unreachable"
                ? "telegram.linking.unreachable"
                : "telegram.linking.waiting",
            )}
          </Waiting>
          <p className={s.small}>{t("telegram.linking.once")}</p>
        </>
      ) : code ? (
        <ErrorNotice code={code} detail={failure?.detail} />
      ) : (
        <Notice tone="warning" title={t("telegram.linking.expired.title")}>
          {t("telegram.linking.expired.body")}
        </Notice>
      )}
      <div className={s.stepFoot}>
        <Button variant="ghost" onClick={onCancel}>
          {t("common.cancel")}
        </Button>
        {link || asking ? (
          <Button
            key="open"
            ref={main}
            variant="primary"
            leadingIcon={ExternalLink}
            disabled={!link}
            onClick={() => open(link!)}
          >
            {t("telegram.linking.openBot")}
          </Button>
        ) : (
          <Button
            key="renew"
            ref={main}
            variant="primary"
            onClick={() => {
              setAsking(true);
              setFailure(null);
              void ask();
            }}
          >
            {t("telegram.linking.renew")}
          </Button>
        )}
      </div>
    </>
  );
}

function OffDialog({ open: isOpen, onClose }: { open: boolean; onClose: () => void }) {
  const { t } = useTranslation();
  const about = useId();
  const [working, setWorking] = useState(false);
  const [failure, setFailure] = useState<CommandError | null>(null);
  const close = () => {
    setFailure(null);
    onClose();
  };
  const turnOff = async () => {
    setWorking(true);
    setFailure(null);
    try {
      await api.telegramOff();
      close();
    } catch (e) {
      setFailure(toCommandError(e));
    }
    setWorking(false);
  };
  return (
    <Dialog
      open={isOpen}
      onClose={close}
      title={t("telegram.off.title")}
      describedBy={isOpen ? about : undefined}
      footer={
        <>
          <Button variant="ghost" onClick={close}>
            {t("common.cancel")}
          </Button>
          <Button variant="danger" loading={working} onClick={() => void turnOff()}>
            {t("telegram.turnOff")}
          </Button>
        </>
      }
    >
      <div id={about} className={s.introText}>
        <p>{t("telegram.off.body")}</p>
        <p>{t("telegram.off.bot")}</p>
      </div>
      {failure && (
        <Notice tone="error" title={t("telegram.off.failed.title")} detail={failure.detail}>
          {t("telegram.off.failed.body")}
        </Notice>
      )}
    </Dialog>
  );
}
