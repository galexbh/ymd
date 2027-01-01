import { ChevronLeft, ChevronRight } from "lucide-react";
import { useTranslation } from "react-i18next";
import { PAGE_SIZE, useHistory } from "../../store/history";
import { useSelection } from "../../store/selection";
import { Figure, IconButton, Ledger, LedgerBody, LedgerHead, LedgerHeaderCell } from "../../ui";
import screen from "../shared/screen.module.css";
import { CatalogRow } from "./CatalogRow";
import s from "./catalog.module.css";

/** The files of a page, and the way to the others. */
export function CatalogList({ caption }: { caption: string }) {
  const { t } = useTranslation();
  const h = useHistory();
  const selected = useSelection((st) => st.items);
  const first = h.page * PAGE_SIZE;
  const last = Math.min(h.total, first + h.items.length);
  return (
    <>
      <Ledger caption={caption} data-testid="catalog-ledger">
        <LedgerHead>
          <tr>
            <LedgerHeaderCell>{t("catalog.col.title")}</LedgerHeaderCell>
            <LedgerHeaderCell className={s.cSeq}>{t("ledger.col.seq")}</LedgerHeaderCell>
            <LedgerHeaderCell className={s.cDate}>{t("catalog.col.date")}</LedgerHeaderCell>
            <LedgerHeaderCell className={s.cPreset}>{t("catalog.col.preset")}</LedgerHeaderCell>
            <LedgerHeaderCell numeric className={s.cSize}>
              {t("catalog.col.size")}
            </LedgerHeaderCell>
            <LedgerHeaderCell className={s.cActions}>
              <span className="visually-hidden">{t("ledger.col.actions")}</span>
            </LedgerHeaderCell>
          </tr>
        </LedgerHead>
        <LedgerBody>
          {h.items.map((item) => (
            <CatalogRow key={item.id} item={item} album={h.album} selected={selected} />
          ))}
        </LedgerBody>
      </Ledger>
      <nav className={s.pager} aria-label={t("catalog.pages")}>
        <span className={screen.muted}>
          <Figure value={`${first + 1}–${last}`} /> {t("catalog.of")} <Figure value={h.total} />
        </span>
        <IconButton
          icon={ChevronLeft}
          aria-label={t("catalog.prev")}
          disabled={h.page === 0}
          onClick={() => h.setPage(h.page - 1)}
        />
        <IconButton
          icon={ChevronRight}
          aria-label={t("catalog.next")}
          disabled={last >= h.total}
          onClick={() => h.setPage(h.page + 1)}
        />
      </nav>
    </>
  );
}
