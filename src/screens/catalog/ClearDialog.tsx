import { useState } from "react";
import { flushSync } from "react-dom";
import { useTranslation } from "react-i18next";
import { useHistory } from "../../store/history";
import { Button, Dialog } from "../../ui";

/** Asks before taking entries out of the catalog: all of them, or those whose file is gone. */
export function ClearDialog({
  of,
  onClose,
  onCleared,
}: {
  /** null while it is not asking */
  of: "all" | "missing" | null;
  onClose: () => void;
  onCleared: () => void;
}) {
  const { t } = useTranslation();
  const missing = useHistory((st) => st.missing);
  const [clearing, setClearing] = useState(false);
  const missingOnly = of === "missing";
  return (
    <Dialog
      open={of !== null}
      onClose={onClose}
      title={t(missingOnly ? "catalog.confirmMissing.title" : "catalog.confirm.title")}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button
            variant="danger"
            loading={clearing}
            onClick={async () => {
              setClearing(true);
              try {
                const store = useHistory.getState();
                await (missingOnly ? store.clearMissing() : store.clearAll());
              } finally {
                setClearing(false);
                flushSync(onClose);
                onCleared();
              }
            }}
          >
            {t(missingOnly ? "catalog.confirmMissing.action" : "catalog.confirm.action")}
          </Button>
        </>
      }
    >
      <p>
        {missingOnly
          ? t("catalog.confirmMissing.body", { count: missing })
          : t("catalog.confirm.body")}
      </p>
    </Dialog>
  );
}
