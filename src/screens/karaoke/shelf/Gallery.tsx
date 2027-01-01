import { useState } from "react";
import { Check, Download, Paintbrush, RefreshCw } from "lucide-react";
import { useTranslation } from "react-i18next";
import { currentLocale } from "../../../i18n";
import type { CommandError } from "../../../ipc/types";
import type { Drawn, Offered } from "../../../store/shelf";
import { Button, EmptyState, ErrorNotice, cx, formatBytes } from "../../../ui";
import { useWhere, type Kind } from "./kind";
import { useLooked } from "./looked";
import { Blanks, CardButton, Doing, InSight } from "./parts";
import s from "./shelf.module.css";

interface Choosing {
  kind: Kind;
  /** the one that is chosen now */
  chosen: string;
  onChoose: (id: string) => void;
  /** says it to whoever can't see it */
  onSay: (text: string) => void;
}

/** The ones that others drew. They were asked for when somebody pressed to see them. */
export function Gallery({
  onCard,
  onDraw,
  onRetry,
  ...choosing
}: Choosing & {
  onCard: (id: string) => void;
  onDraw: () => void;
  /** what was pressed goes away */
  onRetry: () => void;
}) {
  const { t } = useTranslation();
  const { kind } = choosing;
  const gallery = kind.use((st) => st.gallery);
  const galleryError = kind.use((st) => st.galleryError);
  const looking = kind.use((st) => st.looking);
  const [failed, setFailed] = useState<{ name: string; error: CommandError } | null>(null);
  return (
    <>
      <p className={s.about}>{t(`karaoke.${kind.name}.gallery.about`)}</p>
      {galleryError && (
        <ErrorNotice
          code={galleryError.code}
          detail={galleryError.detail}
          actions={[
            {
              label: t("common.retry"),
              primary: true,
              onClick: () => {
                onRetry();
                void kind.use.getState().look();
              },
            },
          ]}
        />
      )}
      {failed && (
        <InSight of={failed}>
          <ErrorNotice
            about={failed.name}
            code={failed.error.code}
            detail={failed.error.detail}
            onDismiss={() => setFailed(null)}
          />
        </InSight>
      )}
      {!gallery ? (
        looking && (
          <Blanks label={t(`karaoke.${kind.name}.gallery.looking`)} grid={kind.look.grid} />
        )
      ) : gallery.length > 0 ? (
        <ul className={kind.look.grid}>
          {gallery.map((offer) => (
            <Offer
              key={offer.one.id}
              offer={offer}
              onCard={() => onCard(offer.one.id)}
              onFail={(error) => setFailed(error && { name: offer.one.data.name, error })}
              {...choosing}
            />
          ))}
        </ul>
      ) : (
        <EmptyState
          icon={Paintbrush}
          title={t(`karaoke.${kind.name}.gallery.empty.title`)}
          actions={
            <Button data-key="own" onClick={onDraw}>
              {t("karaoke.characters.draw")}
            </Button>
          }
        >
          <p>{t("karaoke.characters.gallery.empty.body")}</p>
        </EmptyState>
      )}
    </>
  );
}

function Offer({
  offer: { one, bytes },
  onCard,
  onFail,
  ...choosing
}: Choosing & {
  offer: Offered;
  onCard: () => void;
  onFail: (error: CommandError | null) => void;
}) {
  const { t } = useTranslation();
  const { kind, chosen } = choosing;
  const { id, author, data } = one;
  const state = useWhere(kind, id);
  const [looked, watch] = useLooked();
  const note = [
    t("karaoke.characters.by", { author }),
    state === "here" ? t("karaoke.characters.gallery.here") : formatBytes(bytes, currentLocale()),
  ].join(" · ");
  return (
    <li className={cx("card", s.card)} data-testid={`offer-${id}`} {...watch}>
      <kind.Picture
        id={id}
        from="gallery"
        chosen={state !== "new" && id === chosen}
        looked={looked}
      />
      <span className={s.name} title={data.name}>
        {data.name}
      </span>
      <span className={s.note} title={note}>
        {note}
      </span>
      <Get one={one} onFail={onFail} className={s.action} size="sm" {...choosing} />
      <CardButton id={id} name={data.name} onOpen={onCard} />
    </li>
  );
}

/** What there is to do next with one of the gallery: get it, update it or choose it. */
export function Get({
  kind,
  one,
  chosen,
  onChoose,
  onSay,
  onFail,
  className,
  size,
  main = false,
}: Choosing & {
  one: Drawn;
  onFail: (error: CommandError | null) => void;
  className?: string;
  size?: "sm";
  /** it is what the view is for */
  main?: boolean;
}) {
  const { t } = useTranslation();
  const {
    id,
    data: { name },
  } = one;
  const getting = kind.use((st) => st.getting.includes(id));
  const state = useWhere(kind, id);
  const [does, icon] = {
    new: ["get", Download] as const,
    newer: ["update", RefreshCw] as const,
    here: id === chosen ? (["chosen", Check] as const) : (["choose", undefined] as const),
  }[state];
  const get = async () => {
    await kind.use.getState().get(id);
    onSay(t("karaoke.characters.gallery.got", { name }));
  };
  return (
    <Doing
      run={state === "here" ? () => onChoose(id) : get}
      onFail={onFail}
      loading={getting}
      leadingIcon={icon}
      className={className}
      size={size}
      variant={main && does !== "chosen" ? "primary" : "secondary"}
      aria-label={t(`karaoke.${kind.name}.gallery.${does}Named`, { name })}
    >
      {t(`karaoke.characters.gallery.${does}`)}
    </Doing>
  );
}
