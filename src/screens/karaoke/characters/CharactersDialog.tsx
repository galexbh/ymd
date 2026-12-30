// The window where each one chooses who acts for them: the characters that there are, the gallery of
// the ones that others drew, what there is to know of one, and what it takes to draw another.
import { useEffect, useMemo, useRef, useState } from "react";
import { ArrowLeft, Images, Paintbrush } from "lucide-react";
import { useTranslation } from "react-i18next";
import { TRIED } from "../../../ipc/types";
import { useCharacters } from "../../../store/characters";
import { useSinging } from "../../../store/singing";
import { Button, Dialog } from "../../../ui";
import { useCast } from "../stage/characters";
import { Card } from "./Card";
import { Gallery } from "./Gallery";
import { Own } from "./Own";
import { Yours } from "./Yours";
import s from "./characters.module.css";

type View = { at: "yours" | "gallery" | "own" } | { at: "card"; id: string };

export function CharactersDialog({
  seat,
  name,
  onClose,
}: {
  /** the place of who is choosing among those who sing */
  seat: number;
  name: string;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [view, setView] = useState<View>({ at: "yours" });
  /** the views that led here, and what was pressed in each one */
  const [trail, setTrail] = useState<{ view: View; key: string }[]>([]);
  const [said, setSaid] = useState("");
  const heading = useRef<HTMLSpanElement>(null);
  /** what gets the focus in the next view, if it is still there */
  const back = useRef<string | null>(null);

  const { cast, characters, setCharacter } = useSinging();
  const ids = useMemo(() => cast.map((_, i) => characters[i]), [cast, characters]);
  const chosen = useCast(ids)[seat].id;

  const settle = () => heading.current?.focus();
  const go = (next: View, key: string) => {
    back.current = null;
    setTrail([...trail, { view, key }]);
    setView(next);
  };
  const leave = () => {
    const last = trail[trail.length - 1];
    if (!last) return;
    back.current = last.key;
    setTrail(trail.slice(0, -1));
    setView(last.view);
  };
  const shown = useRef(view);
  useEffect(() => {
    if (shown.current === view) return;
    shown.current = view;
    const all = heading.current?.closest("dialog");
    all?.querySelector(".dialog-body")?.scrollTo?.(0, 0);
    const keys = [...(all?.querySelectorAll<HTMLElement>("[data-key]") ?? [])];
    (keys.find((one) => one.dataset.key === back.current) ?? heading.current)?.focus();
  }, [view]);

  const more = () => {
    void useCharacters.getState().look();
    go({ at: "gallery" }, "gallery");
  };
  const draw = () => go({ at: "own" }, "own");
  /** The one that is being drawn has no other. */
  const card = (id: string) => go(id === TRIED ? { at: "own" } : { at: "card", id }, id);
  const choosing = { chosen, onChoose: (id: string) => setCharacter(seat, id) };

  const { mine, gallery } = useCharacters();
  const title = {
    yours: () => t("karaoke.characters.title"),
    gallery: () => t("karaoke.characters.gallery.title"),
    own: () => t("karaoke.characters.draw"),
    card: () => {
      const id = view.at === "card" ? view.id : "";
      const one =
        mine?.find((it) => it.id === id) ??
        gallery?.find(({ character }) => character.id === id)?.character;
      return one?.data.name ?? t("karaoke.characters.title");
    },
  }[view.at]();

  return (
    <Dialog
      open
      onClose={onClose}
      className={s.window}
      title={
        <span ref={heading} tabIndex={-1} className={s.heading}>
          {title}
        </span>
      }
      footer={
        <>
          {view.at === "yours" ? (
            <>
              <Button
                variant="ghost"
                leadingIcon={Paintbrush}
                className={s.aside}
                data-key="own"
                onClick={draw}
              >
                {t("karaoke.characters.draw")}
              </Button>
              <Button leadingIcon={Images} data-key="gallery" onClick={more}>
                {t("karaoke.characters.more")}
              </Button>
            </>
          ) : (
            <Button variant="ghost" leadingIcon={ArrowLeft} className={s.aside} onClick={leave}>
              {t("karaoke.characters.back")}
            </Button>
          )}
          <Button variant={view.at === "yours" ? "primary" : "secondary"} onClick={onClose}>
            {t("karaoke.characters.done")}
          </Button>
        </>
      }
    >
      <p className="visually-hidden" role="status">
        {said}
      </p>
      {view.at === "yours" && <Yours name={name} onCard={card} onRetry={settle} {...choosing} />}
      {view.at === "gallery" && (
        <Gallery onCard={card} onDraw={draw} onRetry={settle} onSay={setSaid} {...choosing} />
      )}
      {view.at === "card" && <Card id={view.id} onSay={setSaid} onGone={leave} {...choosing} />}
      {view.at === "own" && <Own />}
    </Dialog>
  );
}
