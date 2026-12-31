// Files of the person that are dropped on the window: the same as «Agregar archivos», from any
// screen. Which ones they are only ymd knows.
import { useEffect, useEffectEvent, useState } from "react";
import { FilePlus } from "lucide-react";
import { useTranslation } from "react-i18next";
import { api } from "../ipc/commands";
import { events } from "../ipc/events";
import { useAddFiles } from "../screens/catalog/added";
import { settleListeners } from "../store/listen";
import { useNav } from "../store/nav";
import { useSettings } from "../store/settings";
import { Icon } from "../ui";
import { cx } from "../ui/cx";
import s from "./shell.module.css";

/** Not while a question waits for its answer, nor in the first steps with ymd. */
function isFree(): boolean {
  const { settings } = useSettings.getState();
  if (!settings || document.querySelector("dialog[open]")) return false;
  return settings.onboarded || useNav.getState().route !== "receive";
}

export function DropFiles({ singing }: { singing: boolean }) {
  const { t } = useTranslation();
  const add = useAddFiles();
  const [over, setOver] = useState(false);

  const drag = useEffectEvent((some: boolean) => setOver(some && isFree()));
  const drop = useEffectEvent(() => {
    if (singing || !isFree()) {
      // If this fails, what is dropped next takes its place.
      void api.filesForgetDropped().catch(() => {});
      return;
    }
    useNav.getState().navigate("catalog");
    void add(api.filesAddDropped);
  });
  useEffect(() => {
    let alive = true;
    let offs: (() => void)[] = [];
    const stop = () => offs.forEach((off) => off());
    settleListeners([
      events.onFilesOver((some) => drag(some)),
      events.onFilesDropped(() => drop()),
    ]).then(
      (listening) => {
        offs = listening;
        if (!alive) stop();
      },
      (e) => console.error("ymd: files can't be dropped on the window", e),
    );
    return () => {
      alive = false;
      stop();
    };
  }, []);

  if (!over || singing) return null;
  return (
    <div className={s.drop} data-testid="drop-files">
      <p className={cx("glass", s.dropNote)}>
        <Icon icon={FilePlus} size={18} />
        {t("catalog.add.drop")}
      </p>
    </div>
  );
}
