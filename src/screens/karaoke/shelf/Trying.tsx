import { useMemo, useState, useSyncExternalStore } from "react";
import { Theater } from "../stage/Theater";
import { PRETEND_NOTES, PRETEND_PULSE, Pretender, linesAt, streakOf } from "./pretend";
import s from "./shelf.module.css";

/** Somebody sings some lines on a small stage, and says goodbye. */
export function Trying({
  still,
  cast,
  venue,
}: {
  still: boolean;
  /** who sings */
  cast: (string | null)[];
  /** on another stage than the one that is chosen */
  venue?: string;
}) {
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
        cast={cast}
        venue={venue}
        scene={over ? { at: "results", first: [0], record: false } : { at: "song", who: 0 }}
        streak={streak}
        cover={null}
        decor={decor}
        onSlow={() => setDecor(false)}
      />
    </div>
  );
}
