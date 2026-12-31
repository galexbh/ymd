import { useEffect, useImperativeHandle, useRef, type ReactNode, type Ref } from "react";
import { ArrowLeft } from "lucide-react";
import { useNav } from "../../store/nav";
import { IconButton } from "../../ui";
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
  /** the way out of a screen that opened over another */
  back?: { label: string; onClick: () => void };
  /** short live note beside the title, e.g. the save state */
  status?: ReactNode;
  /** at the other end of the strip */
  end?: ReactNode;
  description?: ReactNode;
  actions?: ReactNode;
  /** the title, to give it the focus when what had it goes */
  headingRef?: Ref<HTMLHeadingElement>;
}

/** Page heading; receives focus after in-app navigation so screen readers land on it. */
export function ScreenHeader({
  title,
  back,
  status,
  end,
  description,
  actions,
  headingRef,
}: ScreenHeaderProps) {
  const ref = useRef<HTMLHeadingElement>(null);
  useImperativeHandle(headingRef, () => ref.current!, []);
  const seq = useNav((n) => n.seq);
  useEffect(() => {
    if (seq > 0 && !document.activeElement?.closest("[data-keep-focus]")) {
      ref.current?.focus({ preventScroll: true });
    }
  }, [seq]);
  return (
    <>
      <TitleStrip>
        {back && (
          <IconButton
            className={s.back}
            icon={ArrowLeft}
            aria-label={back.label}
            title={back.label}
            onClick={back.onClick}
          />
        )}
        <h1 ref={ref} tabIndex={-1} className={s.title}>
          {title}
        </h1>
        {status}
        {end && <div className={s.end}>{end}</div>}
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
