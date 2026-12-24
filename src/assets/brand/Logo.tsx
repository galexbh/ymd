import type { SVGProps } from "react";
import { gridFor, MARK, WORD } from "./geometry";

type IsotypeProps = Omit<SVGProps<SVGSVGElement>, "viewBox"> & {
  /** Rendered size in CSS px. 16 and 24 use their own drawings; larger sizes use the 64 master. */
  size?: number;
  title?: string;
};

/** The ymd mark. Inherits currentColor. */
export function Isotype({ size = 24, title = "ymd", ...rest }: IsotypeProps) {
  const grid = gridFor(size);
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox={`0 0 ${grid} ${grid}`}
      width={size}
      height={size}
      role="img"
      aria-label={title}
      fill="currentColor"
      {...rest}
    >
      <path fillRule="evenodd" d={MARK[grid]} />
    </svg>
  );
}

type LogotypeProps = Omit<SVGProps<SVGSVGElement>, "viewBox"> & {
  /** Rendered height in CSS px; width follows the 176:64 ratio. */
  height?: number;
  title?: string;
};

/** The mark in var(--accent) + the "ymd" wordmark in currentColor. */
export function Logotype({ height = 32, title = "ymd", ...rest }: LogotypeProps) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 176 64"
      height={height}
      width={(height * 176) / 64}
      role="img"
      aria-label={title}
      {...rest}
    >
      <path fillRule="evenodd" style={{ fill: "var(--accent)" }} d={MARK[64]} />
      <path transform="translate(84 0)" fill="currentColor" d={WORD} />
    </svg>
  );
}
