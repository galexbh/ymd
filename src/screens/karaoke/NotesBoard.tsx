import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { KaraokeNote, SingDifficulty, SingScore } from "../../ipc/types";
import { askedFor, scaleOf } from "./notes";
import { inksOf, paint, type Painter } from "./paint";
import type { Singer } from "./singer";
import { usePlace } from "./useSinger";
import s from "./sing.module.css";

/** After this much to sing without hearing anybody, something is wrong with the microphone. */
const DEAF_MS = 6000;

/** The song as bars and the voice as a line, with how each phrase went. It is for the eyes: the
 * points are said at the end. */
export function NotesBoard({
  notes,
  difficulty,
  singer,
  last,
  says = null,
}: {
  notes: KaraokeNote[];
  difficulty: SingDifficulty;
  singer: Singer;
  last: SingScore["last"];
  /** what is said on it while there is nothing to see */
  says?: string | null;
}) {
  const { t } = useTranslation();
  const canvas = useRef<HTMLCanvasElement>(null);
  /** the line that was over before this board was here: how it went was already seen */
  const [seen, setSeen] = useState(last?.line);
  if (seen !== undefined && seen !== last?.line) setSeen(undefined);
  const scale = useMemo(() => scaleOf(notes), [notes]);
  const deaf = usePlace(singer, (ms) => {
    const since = singer.spoke();
    return since !== null && askedFor(notes, since, ms) > DEAF_MS;
  });
  useEffect(() => {
    const el = canvas.current;
    const x = el?.getContext("2d");
    if (!el || !x) return;
    let painter: Painter | null = null;
    const draw = () => painter && paint(painter, singer.heard(), singer.voices);
    const fit = () => {
      const { width, height } = el.getBoundingClientRect();
      const dense = window.devicePixelRatio || 1;
      el.width = Math.round(width * dense);
      el.height = Math.round(height * dense);
      x.setTransform(dense, 0, 0, dense, 0, 0);
      painter = { x, width, height, ink: inksOf(el), scale, notes, difficulty };
      draw();
    };
    fit();
    const sizes = new ResizeObserver(fit);
    sizes.observe(el);
    // The theme can change with the song under way.
    const theme = new MutationObserver(fit);
    theme.observe(document.documentElement, { attributeFilter: ["data-theme"] });
    const unfollow = singer.onFrame(draw);
    return () => {
      sizes.disconnect();
      theme.disconnect();
      unfollow();
    };
  }, [singer, notes, scale, difficulty]);
  return (
    <div className={s.board}>
      <canvas ref={canvas} className={s.notes} aria-hidden="true" data-testid="notes" />
      {deaf ? (
        <p className={s.deaf} role="status">
          {t("karaoke.screen.deaf")}
        </p>
      ) : says ? (
        <p className={s.said} aria-hidden="true">
          {says}
        </p>
      ) : (
        last &&
        last.line !== seen && (
          <p
            key={last.line}
            aria-hidden="true"
            className={s.verdict}
            data-verdict={last.verdict}
            data-testid="verdict"
          >
            {t(`karaoke.screen.verdict.${last.verdict}`)}
          </p>
        )
      )}
    </div>
  );
}
