import { memo, useCallback, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { PlaylistEntry, ProbeResult } from "../../ipc/types";
import { Button, DurationFigure, Figure, ThumbCell } from "../../ui";
import { ownedByVideo, selectedDuration, useReceive } from "../../store/receive";
import s from "./receive.module.css";

/** Grid of playlist entries as small thumbnails with a check. Memoized: only the
 * probe or the selection re-render it, and then only the cells whose selection changed. */
export const PlaylistPicker = memo(function PlaylistPicker({ probe }: { probe: ProbeResult }) {
  const { t } = useTranslation();
  const selected = useReceive((st) => st.selected);
  const kind = useReceive((st) => st.kind);
  const owned = useReceive((st) => st.owned);
  const { toggle, selectAll, selectNone, selectMissing, selectRange } = useReceive.getState();
  const shift = useRef(false);
  const count = probe.entries.length;
  const [from, setFrom] = useState("1");
  const [to, setTo] = useState(String(count));
  const sel = useMemo(() => new Set(selected), [selected]);
  const have = useMemo(() => ownedByVideo(owned, kind), [owned, kind]);
  const isOwned = (e: PlaylistEntry) => e.id !== null && have.has(e.id);
  const ownedCount = probe.entries.filter(isOwned).length;
  const onToggle = useCallback(
    (index: number, on: boolean) => {
      toggle(index, on, shift.current);
      shift.current = false;
    },
    [toggle],
  );

  const applyRange = () => {
    const a = Number.parseInt(from, 10);
    const b = Number.parseInt(to, 10);
    if (Number.isFinite(a) && Number.isFinite(b)) selectRange(a, b);
  };

  return (
    <section className={s.picker} aria-label={t("receive.picker.label")}>
      <div className={s.pickerBar}>
        <p className={s.pickerCount} aria-live="polite" data-testid="picker-count">
          {t("receive.picker.selected")} <Figure value={`${selected.length}/${count}`} />
          <span className={s.dot} aria-hidden="true">
            ·
          </span>
          <DurationFigure seconds={selectedDuration(probe, selected)} />
        </p>
        <div className={s.pickerTools}>
          <Button size="sm" variant="ghost" onClick={selectAll}>
            {t("receive.picker.all")}
          </Button>
          <Button size="sm" variant="ghost" onClick={selectNone}>
            {t("receive.picker.none")}
          </Button>
          {ownedCount > 0 && ownedCount < count && (
            <Button size="sm" variant="ghost" onClick={selectMissing}>
              {t("receive.picker.missing")}
            </Button>
          )}
          <span className={s.range}>
            <label>
              <span className={s.rangeLabel}>{t("receive.picker.from")}</span>
              <input
                className={s.rangeInput}
                inputMode="numeric"
                value={from}
                onChange={(e) => setFrom(e.target.value)}
                aria-label={t("receive.picker.fromLabel")}
              />
            </label>
            <label>
              <span className={s.rangeLabel}>{t("receive.picker.to")}</span>
              <input
                className={s.rangeInput}
                inputMode="numeric"
                value={to}
                onChange={(e) => setTo(e.target.value)}
                aria-label={t("receive.picker.toLabel")}
              />
            </label>
            <Button size="sm" variant="secondary" onClick={applyRange}>
              {t("receive.picker.applyRange")}
            </Button>
          </span>
        </div>
      </div>
      {ownedCount > 0 && (
        <p className={s.pickerOwned} data-testid="picker-owned">
          {ownedCount === count
            ? t("receive.owned.all")
            : t("receive.owned.some", { count: ownedCount })}
        </p>
      )}
      <p className={s.pickerHint}>{t("receive.picker.shiftHint")}</p>
      <div
        className={s.grid}
        onClickCapture={(e) => {
          shift.current = e.shiftKey;
        }}
        onKeyDownCapture={(e) => {
          shift.current = e.shiftKey;
        }}
      >
        {probe.entries.map((e) => (
          <PickerCell
            key={e.index}
            entry={e}
            selected={sel.has(e.index)}
            owned={isOwned(e)}
            onToggle={onToggle}
          />
        ))}
      </div>
      {selected.length === 0 && ownedCount < count && (
        <p className={s.pickerWarn}>{t("receive.picker.noneWarn")}</p>
      )}
    </section>
  );
});

const PickerCell = memo(function PickerCell({
  entry,
  selected,
  owned,
  onToggle,
}: {
  entry: PlaylistEntry;
  selected: boolean;
  owned: boolean;
  onToggle: (index: number, on: boolean) => void;
}) {
  const { t } = useTranslation();
  return (
    <ThumbCell
      seq={entry.index}
      title={entry.title}
      thumbnail={entry.thumbnail}
      duration={entry.duration}
      mark={owned ? t("receive.owned.mark") : undefined}
      selected={selected}
      onSelectedChange={(on) => onToggle(entry.index, on)}
    />
  );
});
