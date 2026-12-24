import { accessionDigits, accessionPrefix } from "../../ui";
import { currentLocale } from "../../i18n";
import s from "./jobs.module.css";

export interface SeqFigureProps {
  seq: number | null | undefined;
  /** show the "N.º"; without it (under a column that already says so) only screen readers get it */
  prefixed?: boolean;
}

/** Accession number of a row; rows without one show an em dash. */
export function SeqFigure({ seq, prefixed }: SeqFigureProps) {
  if (seq == null) return <span className="figure">—</span>;
  return (
    <span className="figure" data-seq={seq}>
      <span className={prefixed ? s.seqPrefix : "visually-hidden"}>
        {accessionPrefix(currentLocale())}{" "}
      </span>
      {accessionDigits(seq)}
    </span>
  );
}
