import { useState } from "react";
import { Check, Download, Paintbrush, RefreshCw } from "lucide-react";
import { useTranslation } from "react-i18next";
import { currentLocale } from "../../../i18n";
import type { CommandError, GalleryCharacter, KaraokeCharacter } from "../../../ipc/types";
import { useCharacters } from "../../../store/characters";
import { Button, EmptyState, ErrorNotice, cx, formatBytes } from "../../../ui";
import { useDrawing, useLooked, useWhere } from "./looks";
import { Blanks, CardButton, Doing, InSight, Stage } from "./parts";
import s from "./characters.module.css";

interface Choosing {
  /** the one that acts now for who is choosing */
  chosen: string;
  onChoose: (id: string) => void;
  /** says it to whoever can't see it */
  onSay: (text: string) => void;
}

/** The characters that others drew. They were asked for when somebody pressed to see them. */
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
  const { gallery, galleryError, looking } = useCharacters();
  const [failed, setFailed] = useState<{ name: string; error: CommandError } | null>(null);
  return (
    <>
      <p className={s.about}>{t("karaoke.characters.gallery.about")}</p>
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
                void useCharacters.getState().look();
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
        looking && <Blanks label={t("karaoke.characters.gallery.looking")} />
      ) : gallery.length > 0 ? (
        <ul className={s.grid}>
          {gallery.map((one) => (
            <Offer
              key={one.character.id}
              one={one}
              onCard={() => onCard(one.character.id)}
              onFail={(error) => setFailed(error && { name: one.character.data.name, error })}
              {...choosing}
            />
          ))}
        </ul>
      ) : (
        <EmptyState
          icon={Paintbrush}
          title={t("karaoke.characters.gallery.empty.title")}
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
  one,
  onCard,
  onFail,
  ...choosing
}: Choosing & {
  one: GalleryCharacter;
  onCard: () => void;
  onFail: (error: CommandError | null) => void;
}) {
  const { t } = useTranslation();
  const { character, bytes } = one;
  const { id, author, data } = character;
  const state = useWhere(id);
  const of = useDrawing(id, "gallery");
  const [looked, watch] = useLooked();
  const note = [
    t("karaoke.characters.by", { author }),
    state === "here" ? t("karaoke.characters.gallery.here") : formatBytes(bytes, currentLocale()),
  ].join(" · ");
  return (
    <li className={cx("card", s.card)} data-testid={`character-${id}`} {...watch}>
      <Stage of={of} chosen={state !== "new" && id === choosing.chosen} looked={looked} />
      <span className={s.name} title={data.name}>
        {data.name}
      </span>
      <span className={s.note} title={note}>
        {note}
      </span>
      <Get character={character} onFail={onFail} className={s.action} size="sm" {...choosing} />
      <CardButton id={id} name={data.name} onOpen={onCard} />
    </li>
  );
}

/** What there is to do next with a character of the gallery: get it, update it or choose it. */
export function Get({
  character,
  chosen,
  onChoose,
  onSay,
  onFail,
  className,
  size,
  main = false,
}: Choosing & {
  character: KaraokeCharacter;
  onFail: (error: CommandError | null) => void;
  className?: string;
  size?: "sm";
  /** it is what the view is for */
  main?: boolean;
}) {
  const { t } = useTranslation();
  const getting = useCharacters((st) => st.getting.includes(character.id));
  const {
    id,
    data: { name },
  } = character;
  const state = useWhere(id);
  const [does, icon] = {
    new: ["get", Download] as const,
    newer: ["update", RefreshCw] as const,
    here: id === chosen ? (["chosen", Check] as const) : (["choose", undefined] as const),
  }[state];
  const get = async () => {
    await useCharacters.getState().get(id);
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
      aria-label={t(`karaoke.characters.gallery.${does}Named`, { name })}
    >
      {t(`karaoke.characters.gallery.${does}`)}
    </Doing>
  );
}
