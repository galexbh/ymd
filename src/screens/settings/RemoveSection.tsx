import { Trash2 } from "lucide-react";
import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { Trans, useTranslation } from "react-i18next";
import { currentLocale } from "../../i18n";
import { api, toCommandError } from "../../ipc/commands";
import { osPlatform } from "../../ipc/native";
import type { RemovalPreview } from "../../ipc/types";
import { Button, Dialog, Notice, Section, formatBytes } from "../../ui";
import s from "./RemoveSection.module.css";
import f from "./settings.module.css";

/** What the person does once ymd is closed. */
function nextStep(preview: RemovalPreview) {
  if (preview.uninstaller) return "uninstaller";
  const os = osPlatform();
  return os === "macos" || os === "linux" ? os : "other";
}

function Row({ children, bytes }: { children: ReactNode; bytes?: number }) {
  return (
    <li>
      <span>{children}</span>
      {bytes !== undefined && <span>{formatBytes(bytes, currentLocale())}</span>}
    </li>
  );
}

/** What goes, what stays and what nobody but the person can delete. */
function WhatGoes({ preview }: { preview: RemovalPreview }) {
  const { t } = useTranslation();
  return (
    <>
      <div className={s.lists}>
        <section>
          <h3>{t("settings.advanced.remove.goes")}</h3>
          <ul>
            <Row bytes={preview.toolsBytes}>{t("settings.advanced.remove.tools")}</Row>
            {preview.songsBytes > 0 && (
              <Row bytes={preview.songsBytes}>{t("settings.advanced.remove.songs")}</Row>
            )}
            <Row bytes={preview.dataBytes}>{t("settings.advanced.remove.data")}</Row>
            <Row>{t("settings.advanced.remove.keys")}</Row>
          </ul>
        </section>
        <section>
          <h3>{t("settings.advanced.remove.stays")}</h3>
          <ul>
            <Row>{t("settings.advanced.remove.downloads", { count: preview.downloads })}</Row>
          </ul>
        </section>
      </div>
      {preview.roomServer && (
        <Notice tone="warning" title={t("settings.advanced.remove.roomServer.title")} live={false}>
          {t("settings.advanced.remove.roomServer.body")}
        </Notice>
      )}
      {preview.telegramBot && (
        <Notice tone="info" title={t("settings.advanced.remove.telegramBot.title")} live={false}>
          {t("settings.advanced.remove.telegramBot.body")}
        </Notice>
      )}
      <p className={s.next}>
        <Trans
          i18nKey={`settings.advanced.remove.next.${nextStep(preview)}`}
          components={{ code: <code /> }}
        />
      </p>
    </>
  );
}

/** «Quitar ymd»: it says what goes before anything does. */
export function RemoveSection() {
  const { t } = useTranslation();
  const [preview, setPreview] = useState<RemovalPreview | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const button = useRef<HTMLButtonElement>(null);

  // While it looked, the button could not have the focus: the dialog gives it back to where it was.
  useLayoutEffect(() => {
    if (preview && document.activeElement === document.body) button.current?.focus();
  }, [preview]);

  const run = async (action: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await action();
    } catch (e) {
      setError(toCommandError(e).detail);
    } finally {
      setBusy(false);
    }
  };
  const look = () => run(async () => setPreview(await api.removalPreview()));
  // ymd closes with it: nothing else happens here.
  const remove = () => run(() => api.removeEverything());
  const close = () => {
    setPreview(null);
    setError(null);
  };

  const failure = error !== null && (
    <Notice tone="error" title={t("settings.advanced.remove.failed")} detail={error}>
      {t("settings.advanced.remove.failedHint")}
    </Notice>
  );
  return (
    <Section title={t("settings.advanced.remove.title")}>
      <p className={f.fieldHint}>{t("settings.advanced.remove.hint")}</p>
      <div>
        <Button
          ref={button}
          size="sm"
          variant="secondary"
          leadingIcon={Trash2}
          loading={busy && !preview}
          onClick={() => void look()}
          data-testid="remove-ymd"
        >
          {t("settings.advanced.remove.title")}
        </Button>
      </div>
      {!preview && failure}
      <Dialog
        open={preview !== null}
        onClose={close}
        title={t("settings.advanced.remove.title")}
        footer={
          <>
            <Button variant="ghost" onClick={close} data-autofocus>
              {t("settings.advanced.remove.cancel")}
            </Button>
            <Button
              variant="danger"
              loading={busy}
              disabled={busy}
              onClick={() => void remove()}
              data-testid="remove-confirm"
            >
              {t(
                `settings.advanced.remove.confirm.${preview?.uninstaller ? "uninstaller" : "here"}`,
              )}
            </Button>
          </>
        }
      >
        {preview && <WhatGoes preview={preview} />}
        {failure}
      </Dialog>
    </Section>
  );
}
