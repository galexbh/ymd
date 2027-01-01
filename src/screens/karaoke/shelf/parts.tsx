// What the views of the window have in common.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { Check, Info } from "lucide-react";
import { useTranslation } from "react-i18next";
import { toCommandError } from "../../../ipc/commands";
import type { CommandError } from "../../../ipc/types";
import { Button, Icon, IconButton, type ButtonProps } from "../../../ui";
import s from "./shelf.module.css";

/** The place of a picture, with a mark if it is the one that is chosen. */
export function Frame({
  className,
  chosen,
  children,
}: {
  className: string;
  chosen: boolean;
  children: ReactNode;
}) {
  return (
    <span className={className} data-chosen={chosen || undefined}>
      {children}
      {chosen && (
        <span className={s.check}>
          <Icon icon={Check} size={14} />
        </span>
      )}
    </span>
  );
}

/** Opens what there is to know of one. */
export function CardButton({ id, name, onOpen }: { id: string; name: string; onOpen: () => void }) {
  const { t } = useTranslation();
  return (
    <IconButton
      icon={Info}
      size="sm"
      className={s.info}
      aria-label={t("karaoke.characters.card", { name })}
      data-key={id}
      onClick={onOpen}
    />
  );
}

/** A button whose work takes a while. It says what failed, and the focus is still there after. */
export function Doing({
  run,
  onFail,
  loading = false,
  ...rest
}: {
  run: () => Promise<unknown> | void;
  /** null when it begins again */
  onFail: (error: CommandError | null) => void;
} & Omit<ButtonProps, "onClick">) {
  const button = useRef<HTMLButtonElement>(null);
  const [busy, setBusy] = useState(false);
  const pressed = useRef(false);
  const working = busy || loading;
  useEffect(() => {
    if (working || !pressed.current) return;
    pressed.current = false;
    // A button that can't be pressed loses the focus. Nobody takes it from somewhere else.
    const { activeElement } = document;
    if (!activeElement || activeElement.contains(button.current)) button.current?.focus();
  }, [working]);
  const press = async () => {
    onFail(null);
    const work = run();
    if (!work) return;
    pressed.current = true;
    setBusy(true);
    try {
      await work;
    } catch (e) {
      onFail(toCommandError(e));
    } finally {
      setBusy(false);
    }
  };
  return <Button ref={button} loading={working} onClick={() => void press()} {...rest} />;
}

/** What has just been said, brought to where it can be read. */
export function InSight({ of, children }: { of: unknown; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (of) box.current?.scrollIntoView?.({ block: "nearest" });
  }, [of]);
  return <div ref={box}>{children}</div>;
}

/** Cards that are on their way. */
export function Blanks({ label, grid }: { label: string; grid: string }) {
  return (
    <div className={grid} role="status">
      <span className="visually-hidden">{label}</span>
      {[0, 1, 2, 3].map((i) => (
        <span key={i} className={s.blank} aria-hidden="true" />
      ))}
    </div>
  );
}

export const Fact = ({ name, children }: { name: string; children: ReactNode }) => (
  <div>
    <dt>{name}</dt>
    <dd>{children}</dd>
  </div>
);
