import { useState } from "react";
import { ImageOff, type LucideIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import s from "./Thumb.module.css";
import { cx } from "./cx";
import { Icon } from "./Icon";

export interface ThumbProps {
  src: string | null | undefined;
  /** CSS width; height follows 16:9 */
  width?: string;
  /** drawn when there is no image yet */
  fallback?: LucideIcon;
  className?: string;
}

/** Lazy 16:9 thumbnail; an icon on a plain tile replaces missing or broken images. */
export function Thumb({ src, width = "4rem", fallback = ImageOff, className }: ThumbProps) {
  const { t } = useTranslation();
  const [broken, setBroken] = useState<string | null>(null);
  const ok = !!src && broken !== src;
  return (
    <span className={cx(s.thumb, className)} style={{ width }} data-broken={!ok || undefined}>
      {ok ? (
        <img src={src} alt="" loading="lazy" decoding="async" onError={() => setBroken(src)} />
      ) : (
        <span className={s.placeholder} title={t("ui.thumb.noImage")}>
          <Icon icon={fallback} size={16} />
          <span className="visually-hidden">{t("ui.thumb.noImage")}</span>
        </span>
      )}
    </span>
  );
}
