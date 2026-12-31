import type { ComponentProps } from "react";
import { cx } from "../../ui/cx";
import s from "./floatingBar.module.css";

/** Floats over the end of a list, the last thing in its screen. It is glass: one for each screen. */
export function FloatingBar({ className, ...rest }: ComponentProps<"div">) {
  return <div className={cx("glass", s.bar, className)} {...rest} />;
}
