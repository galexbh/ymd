import { useEffect, useRef, type ReactNode } from "react";
import s from "./sing.module.css";

/** Over the song, when it is not going on. */
export function Sheet({
  title,
  about,
  above,
  children,
}: {
  title: string;
  /** the id of what says it all: the focus goes to a button, and it would not be read */
  about?: string;
  /** the line under it is still of use */
  above?: boolean;
  children: ReactNode;
}) {
  const sheet = useRef<HTMLDivElement>(null);
  useEffect(() => {
    sheet.current?.querySelector<HTMLElement>("[data-autofocus]")?.focus();
  }, []);
  return (
    <div className={s.scrim} data-above={above}>
      <div ref={sheet} className={s.sheet} role="group" aria-label={title} aria-describedby={about}>
        <h2>{title}</h2>
        {children}
      </div>
    </div>
  );
}
