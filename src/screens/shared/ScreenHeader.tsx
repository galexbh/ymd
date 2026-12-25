import { useEffect, useRef, type ReactNode } from "react";
import { useNav } from "../../store/nav";
import s from "./screen.module.css";

/** Top strip of every screen: it stays in place while the content scrolls and moves the window. */
export function TitleStrip({ children }: { children?: ReactNode }) {
  return (
    <div className={s.strip} data-tauri-drag-region="deep">
      {children}
    </div>
  );
}

export interface ScreenHeaderProps {
  title: ReactNode;
  /** short live note beside the title, e.g. the save state */
  status?: ReactNode;
  description?: ReactNode;
  actions?: ReactNode;
}

/** Page heading; receives focus after in-app navigation so screen readers land on it. */
export function ScreenHeader({ title, status, description, actions }: ScreenHeaderProps) {
  const ref = useRef<HTMLHeadingElement>(null);
  const seq = useNav((n) => n.seq);
  useEffect(() => {
    if (seq > 0 && !document.activeElement?.closest("[data-keep-focus]")) {
      ref.current?.focus({ preventScroll: true });
    }
  }, [seq]);
  return (
    <>
      <TitleStrip>
        <h1 ref={ref} tabIndex={-1} className={s.title}>
          {title}
        </h1>
        {status}
      </TitleStrip>
      {(description || actions) && (
        <div className={s.lead}>
          {description && <p className={s.desc}>{description}</p>}
          {actions && <div className={s.leadActions}>{actions}</div>}
        </div>
      )}
    </>
  );
}
