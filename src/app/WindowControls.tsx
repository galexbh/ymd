// Minimize, maximize and close for the window ymd draws itself on Windows. macOS keeps its native
// buttons over the rail and Linux its system title bar (src-tauri/tauri.<platform>.conf.json).
import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Copy, Minus, Square, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Icon } from "../ui";
import { hasTauriBridge, osPlatform } from "../ipc/native";
import s from "./shell.module.css";

/** A resize fires on every frame of a drag; ask once it settles. */
export const RESIZE_SETTLE_MS = 120;

function useMaximized(): boolean {
  const [maximized, setMaximized] = useState(false);
  useEffect(() => {
    let alive = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const read = () =>
      getCurrentWindow()
        .isMaximized()
        .then((v) => {
          if (alive) setMaximized(Boolean(v));
        })
        .catch(() => {});
    const onResize = () => {
      clearTimeout(timer);
      timer = setTimeout(() => void read(), RESIZE_SETTLE_MS);
    };
    void read();
    window.addEventListener("resize", onResize);
    return () => {
      alive = false;
      clearTimeout(timer);
      window.removeEventListener("resize", onResize);
    };
  }, []);
  return maximized;
}

function Controls() {
  const { t } = useTranslation();
  const maximized = useMaximized();
  // like the system's own buttons, these are not tab stops: Alt+F4 and Win+arrows do the same
  return (
    <div
      className={s.windowControls}
      role="group"
      aria-label={t("window.label")}
      data-testid="window-controls"
    >
      <button
        type="button"
        tabIndex={-1}
        aria-label={t("window.minimize")}
        onClick={() => void getCurrentWindow().minimize()}
      >
        <Icon icon={Minus} size={16} />
      </button>
      <button
        type="button"
        tabIndex={-1}
        aria-label={maximized ? t("window.restore") : t("window.maximize")}
        onClick={() => void getCurrentWindow().toggleMaximize()}
      >
        {maximized ? (
          <Icon icon={Copy} size={14} className={s.restoreIcon} />
        ) : (
          <Icon icon={Square} size={13} />
        )}
      </button>
      <button
        type="button"
        tabIndex={-1}
        className={s.windowClose}
        aria-label={t("window.close")}
        onClick={() => void getCurrentWindow().close()}
      >
        <Icon icon={X} size={17} />
      </button>
    </div>
  );
}

export function WindowControls() {
  return osPlatform() === "windows" && hasTauriBridge() ? <Controls /> : null;
}
