// What the screens of the way into a room have in common.
import { useRef, type ReactNode } from "react";
import { Disc3, Ear, KeyRound, LoaderCircle, type LucideIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Icon, cx } from "../../../../ui";
import { ScreenHeader } from "../../../shared/ScreenHeader";
import { Wings, type Scene } from "../Wings";
import { useArrival } from "./useArrival";
import s from "./entry.module.css";

/** The theater of paper, and under it what there is to read and to press. */
export function Page({
  title,
  onBack,
  scene,
  children,
}: {
  title: string;
  onBack: () => void;
  scene: Scene;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  return (
    <div className={s.page}>
      <ScreenHeader title={title} back={{ label: t("karaoke.back"), onClick: onBack }} />
      <Wings className={s.picture} scene={scene} />
      {children}
    </div>
  );
}

/** One moment of a page. */
export function Moment({
  title,
  id,
  big,
  waits,
  aside,
  children,
}: {
  title: string;
  id?: string;
  /** it is an answer, and not something to fill in */
  big?: boolean;
  waits?: boolean;
  aside?: ReactNode;
  children: ReactNode;
}) {
  const heading = useRef<HTMLHeadingElement>(null);
  useArrival(heading);
  return (
    <div className={s.columns}>
      <div className={s.main}>
        <h2 ref={heading} id={id} tabIndex={-1} className={cx(s.title, big && s.big)}>
          {waits && <Icon icon={LoaderCircle} size={20} className={s.turning} />}
          {title}
        </h2>
        {children}
      </div>
      {aside && <aside className={s.aside}>{aside}</aside>}
    </div>
  );
}

export const Waiting = ({ children }: { children: ReactNode }) => (
  <p className={s.waiting} role="status">
    <Icon icon={LoaderCircle} size={16} className={s.turning} />
    {children}
  </p>
);

/** What somebody has to know before they go on. */
export function Warnings({ title, children }: { title: string; children: ReactNode }) {
  return (
    <>
      <h2 className={s.title}>{title}</h2>
      <ul className={s.warnings}>{children}</ul>
    </>
  );
}

function Warning({ icon, title, body }: { icon: LucideIcon; title: string; body: string }) {
  return (
    <li>
      <Icon icon={icon} size={18} />
      <div>
        <h3>{title}</h3>
        <p>{body}</p>
      </div>
    </li>
  );
}

/** `byHand`: the person copies it, and has to delete it. */
export function WideWarning({ byHand }: { byHand: boolean }) {
  const { t } = useTranslation();
  const body = t(byHand ? "karaoke.online.wide.byHand" : "karaoke.online.wide.button");
  return <Warning icon={KeyRound} title={t("karaoke.online.wide.title")} body={body} />;
}

export function HeardWarning() {
  const { t } = useTranslation();
  const [title, body] = [t("karaoke.online.heard.title"), t("karaoke.online.heard.body")];
  return <Warning icon={Ear} title={title} body={body} />;
}

export function RecordedWarning() {
  const { t } = useTranslation();
  const [title, body] = [t("karaoke.online.recorded.title"), t("karaoke.online.recorded.body")];
  return <Warning icon={Disc3} title={title} body={body} />;
}
