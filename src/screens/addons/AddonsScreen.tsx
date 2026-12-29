import { useEffect, useRef, useState } from "react";
import { CircleDashed, Download, RefreshCw, Trash2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import cover from "../../assets/addons/transcriber.webp";
import offline from "../../assets/addons/transcriber-private.webp";
import subtitles from "../../assets/addons/transcriber-subtitles.webp";
import karaoke from "../../assets/addons/karaoke.webp";
import karaokeLyrics from "../../assets/addons/karaoke-lyrics.webp";
import karaokeOffline from "../../assets/addons/karaoke-private.webp";
import separator from "../../assets/addons/separator.webp";
import separatorOutputs from "../../assets/addons/separator-outputs.webp";
import separatorOffline from "../../assets/addons/separator-private.webp";
import translator from "../../assets/addons/translator.webp";
import translatorOffline from "../../assets/addons/translator-private.webp";
import languages from "../../assets/addons/translator-languages.webp";
import { currentLocale } from "../../i18n";
import type { DepStatus } from "../../ipc/types";
import {
  Button,
  Dialog,
  ErrorNotice,
  Figure,
  Notice,
  ProgressDeterminate,
  Skeleton,
  StatusChip,
  formatBytes,
} from "../../ui";
import { type AddonId, isAddon, isInstalling, isPresent, useDeps } from "../../store/deps";
import { isPreparing, useKaraoke } from "../../store/karaoke";
import { useNav } from "../../store/nav";
import { needsSeparator, useSeparations } from "../../store/separations";
import { useTelegram } from "../../store/telegram";
import { needsTranscriber, needsTranslator, useTranscripts } from "../../store/transcripts";
import { languageName } from "../catalog/languages";
import { depName } from "../shared/labels";
import { ScreenHeader } from "../shared/ScreenHeader";
import screen from "../shared/screen.module.css";
import { TelegramCard, TelegramDialog } from "./Telegram";
import s from "./addons.module.css";

type Addon = DepStatus & { id: AddonId };

const COVERS: Record<AddonId, string> = { transcriber: cover, translator, separator, karaoke };
const FEATURES: Record<AddonId, { key: "captions" | "offline"; image: string }[]> = {
  transcriber: [
    { key: "captions", image: subtitles },
    { key: "offline", image: offline },
  ],
  translator: [
    { key: "captions", image: languages },
    { key: "offline", image: translatorOffline },
  ],
  separator: [
    { key: "captions", image: separatorOutputs },
    { key: "offline", image: separatorOffline },
  ],
  karaoke: [
    { key: "captions", image: karaokeLyrics },
    { key: "offline", image: karaokeOffline },
  ],
};

/** Whether something uses it or may still need it, so its files can't be changed. */
function useInUse(id: AddonId): boolean {
  const separating = useSeparations((st) => needsSeparator(st.byItem));
  const transcribing = useTranscripts((st) => needsTranscriber(st.byItem));
  const translating = useTranscripts((st) => needsTranslator(st.byItem));
  const preparing = useKaraoke((st) => isPreparing(st.byItem));
  return {
    transcriber: transcribing || preparing,
    translator: translating,
    separator: separating || preparing,
    karaoke: preparing,
  }[id];
}

/** Features ymd can do without: a shelf of cards, and what each one is for when it is opened. */
export function AddonsScreen() {
  const { t } = useTranslation();
  const report = useDeps((st) => st.report);
  const loadError = useDeps((st) => st.loadError);
  const telegram = useTelegram((st) => st.status);
  const [open, setOpen] = useState<AddonId | "telegram" | null>(null);
  const addons = report?.deps.filter((d): d is Addon => isAddon(d.id)) ?? [];

  return (
    <div className={screen.screen}>
      <ScreenHeader title={t("nav.addons")} description={t("addons.description")} />
      {loadError && (
        <ErrorNotice
          code={loadError.code}
          detail={loadError.detail}
          actions={[
            {
              label: t("common.retry"),
              primary: true,
              onClick: () => void useDeps.getState().load(),
            },
          ]}
        />
      )}
      {report ? (
        <ul className={s.shelf}>
          {addons.map((addon) => (
            <li key={addon.id}>
              <AddonCard addon={addon} onOpen={() => setOpen(addon.id)} />
            </li>
          ))}
          {telegram && (
            <li>
              <TelegramCard status={telegram} onOpen={() => setOpen("telegram")} />
            </li>
          )}
        </ul>
      ) : (
        <Skeleton variant="text" count={4} />
      )}
      {addons.map((addon) => (
        <AddonDialog
          key={addon.id}
          addon={addon}
          open={open === addon.id}
          onClose={() => setOpen(null)}
        />
      ))}
      {telegram && (
        <TelegramDialog
          status={telegram}
          open={open === "telegram"}
          onClose={() => setOpen(null)}
        />
      )}
    </div>
  );
}

/** Its state for the chip, and the progress of an install under way. */
function useAddon({ id, state, canInstall, updateAvailable }: Addon) {
  const { t } = useTranslation();
  const progress = useDeps((st) => st.progress[id]);
  const busy = useDeps((st) => st.busy[id]);
  const live = isInstalling(progress) ? progress : null;
  const installing = !!live || busy === "install" || state === "installing";
  const present = !installing && isPresent({ state });
  const update = updateAvailable;
  return { live, installing, present, chip: chip(t, { installing, present, canInstall, update }) };
}

function chip(
  t: TFunction,
  {
    installing,
    present,
    canInstall,
    update,
  }: Record<"installing" | "present" | "canInstall" | "update", boolean>,
) {
  if (installing) return { stage: "downloading" as const, label: t("deps.state.installing") };
  // the dot of the rail leads here: this is the one it talks about
  if (present && update) {
    return { stage: "downloading" as const, label: t("addons.newVersion"), icon: RefreshCw };
  }
  if (present) return { stage: "done" as const, label: t("deps.state.installed") };
  const label = canInstall ? t("addons.notInstalled") : t("addons.unavailable");
  return { stage: "queued" as const, label, icon: CircleDashed };
}

function AddonCard({ addon, onOpen }: { addon: Addon; onOpen: () => void }) {
  const { t } = useTranslation();
  const { live, chip: state } = useAddon(addon);
  const name = depName(t, addon.id);
  return (
    <button
      type="button"
      className={`card ${s.card}`}
      data-testid={`addon-${addon.id}`}
      aria-haspopup="dialog"
      onClick={onOpen}
    >
      <img className={s.cover} src={COVERS[addon.id]} alt="" width={1120} height={747} />
      <span className={s.cardBody}>
        <span className={s.name}>{name}</span>
        <span className={s.tagline}>{t(`addons.${addon.id}.tagline`)}</span>
        <StatusChip {...state} className={s.state} />
        {live && (
          <ProgressDeterminate
            label={t(`deps.phase.${live.phase}`, { name })}
            value={live.received}
            max={live.total}
          />
        )}
      </span>
    </button>
  );
}

function AddonDialog({
  addon,
  open,
  onClose,
}: {
  addon: Addon;
  open: boolean;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const { live, installing, present, chip: state } = useAddon(addon);
  const error = useDeps((st) => st.errors[addon.id]);
  const removingNow = useDeps((st) => st.busy[addon.id] === "remove");
  const inUse = useInUse(addon.id);
  const [removing, setRemoving] = useState(false);
  const { install, cancel, remove } = useDeps.getState();
  const name = depName(t, addon.id);
  const locale = currentLocale();
  const size = addon.size === null ? null : formatBytes(addon.size, locale);
  const about = `addon-${addon.id}-about`;
  const removal = `addon-${addon.id}-removal`;
  const locked = present && inUse;

  // the button that was pressed goes away when an install ends: the next one takes the focus
  const main = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (open && !removing && document.activeElement === document.body) main.current?.focus();
  }, [open, removing, installing, present]);

  return (
    <>
      <Dialog
        wide
        open={open}
        onClose={onClose}
        title={name}
        describedBy={open ? about : undefined}
        footer={
          <>
            {present && (
              <Button
                variant="ghost"
                leadingIcon={Trash2}
                loading={removingNow}
                disabled={locked}
                data-testid={`addon-remove-${addon.id}`}
                onClick={() => setRemoving(true)}
              >
                {t("common.remove")}
              </Button>
            )}
            {live && (
              <Button
                variant="ghost"
                data-testid={`addon-cancel-${addon.id}`}
                onClick={() => void cancel(addon.id)}
              >
                {t("common.cancel")}
              </Button>
            )}
            {!present && addon.canInstall && (
              <Button
                ref={main}
                data-autofocus
                variant="primary"
                leadingIcon={Download}
                loading={installing}
                data-testid={`addon-install-${addon.id}`}
                onClick={() => void install(addon.id)}
              >
                {t("deps.install")}
              </Button>
            )}
            {present && addon.updateAvailable && (
              <Button
                ref={main}
                data-autofocus
                variant="primary"
                leadingIcon={RefreshCw}
                disabled={locked}
                data-testid={`addon-update-${addon.id}`}
                onClick={() => void install(addon.id)}
              >
                {t("deps.update")}
              </Button>
            )}
            {present && !addon.updateAvailable && (
              <Button
                ref={main}
                data-autofocus
                variant="primary"
                onClick={() => {
                  onClose();
                  useNav.getState().navigate(addon.id === "karaoke" ? "karaoke" : "catalog");
                }}
              >
                {t(`addons.${addon.id}.use`)}
              </Button>
            )}
          </>
        }
      >
        <div className={s.intro}>
          <img className={s.hero} src={COVERS[addon.id]} alt="" width={1120} height={747} />
          <div className={s.introText}>
            <StatusChip {...state} className={s.state} />
            <p id={about}>{t(`addons.${addon.id}.about`)}</p>
            <p className={screen.muted}>{t(`addons.${addon.id}.how`)}</p>
          </div>
        </div>

        {live && (
          <ProgressDeterminate
            label={t(`deps.phase.${live.phase}`, { name })}
            value={live.received}
            max={live.total}
          />
        )}
        {error && !installing && (
          <Notice tone="error" title={t("deps.failed", { name })} detail={error.detail}>
            {t("transcript.install.failed")}
          </Notice>
        )}
        {locked && <p className={s.note}>{t(`deps.${addon.id}.locked`)}</p>}
        {!present && !installing && !addon.canInstall && (
          <p className={s.note}>{t("deps.unavailable")}</p>
        )}

        <ul className={s.features}>
          {FEATURES[addon.id].map(({ key, image }) => (
            <li key={key} className={s.feature}>
              <img src={image} alt="" width={720} height={480} />
              <h3>{t(`addons.${addon.id}.features.${key}.title`)}</h3>
              <p>{t(`addons.${addon.id}.features.${key}.body`)}</p>
            </li>
          ))}
        </ul>

        <dl className={s.facts}>
          {size && (
            <div>
              <dt>{present ? t("addons.facts.size") : t("addons.facts.download")}</dt>
              <dd>
                <Figure value={size} />
              </dd>
            </div>
          )}
          {present && addon.version && (
            <div>
              <dt>{t("addons.facts.version")}</dt>
              <dd>
                <Figure value={addon.version} />
              </dd>
            </div>
          )}
          {(addon.id === "transcriber" || addon.id === "translator") && (
            <div>
              <dt>{t("addons.facts.languages")}</dt>
              <dd>{t(`addons.${addon.id}.languages`)}</dd>
            </div>
          )}
          {addon.id === "karaoke" && (
            <div>
              <dt>{t("addons.facts.needs")}</dt>
              <dd>{t("addons.karaoke.needs")}</dd>
            </div>
          )}
          {present && addon.id === "translator" && (
            <div>
              <dt>{t("addons.facts.downloaded")}</dt>
              <dd>
                {addon.languages.length > 0
                  ? addon.languages
                      .map((pair) =>
                        pair
                          .split("-")
                          .map((code) => languageName(code, locale))
                          .join(" → "),
                      )
                      .join(", ")
                  : t("addons.facts.none")}
              </dd>
            </div>
          )}
          {addon.id !== "karaoke" && (
            <div>
              <dt>{t("addons.facts.madeWith")}</dt>
              <dd>{t(`addons.${addon.id}.madeWith`)}</dd>
            </div>
          )}
        </dl>
      </Dialog>

      <Dialog
        open={open && removing}
        onClose={() => setRemoving(false)}
        title={t("deps.confirmRemove.title", { name })}
        describedBy={removing ? removal : undefined}
        footer={
          <>
            <Button variant="ghost" onClick={() => setRemoving(false)}>
              {t("common.cancel")}
            </Button>
            <Button
              variant="danger"
              onClick={() => {
                setRemoving(false);
                void remove(addon.id);
              }}
            >
              {t("common.remove")}
            </Button>
          </>
        }
      >
        <p id={removal}>{t("deps.confirmRemove.body", { size })}</p>
      </Dialog>
    </>
  );
}
