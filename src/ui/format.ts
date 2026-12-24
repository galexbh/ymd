// Locale-aware formatting for every figure the UI shows.
// All outputs are meant to be rendered in the tabular mono face (<Figure>).

export type FormatLocale = "es" | "en";

export interface FigureParts {
  value: string;
  unit: string;
}

const NBSP = " ";
const BYTE_UNITS = ["B", "KiB", "MiB", "GiB", "TiB"] as const;
const PLACEHOLDER = "—";

/** One formatter per locale: building an `Intl` object costs far more than using it. */
function perLocale<T>(build: (locale: FormatLocale) => T): (locale: FormatLocale) => T {
  const cache: Partial<Record<FormatLocale, T>> = {};
  return (locale) => (cache[locale] ??= build(locale));
}

const decimals = (digits: number) =>
  perLocale(
    (locale) =>
      new Intl.NumberFormat(locale, {
        minimumFractionDigits: digits,
        maximumFractionDigits: digits,
        useGrouping: true,
      }),
  );
const wholeNumber = decimals(0);
const oneDecimal = decimals(1);

const count = perLocale((locale) => {
  // Spanish CLDR skips grouping below 10 000; "always" keeps every count aligned.
  // ("always" is ES2023; the app's lib target still types useGrouping as a boolean)
  const opts = { maximumFractionDigits: 0, useGrouping: "always" } as unknown;
  return new Intl.NumberFormat(locale, opts as Intl.NumberFormatOptions);
});
const percent = perLocale(
  (locale) => new Intl.NumberFormat(locale, { style: "percent", maximumFractionDigits: 0 }),
);
const calendarDate = perLocale(
  (locale) => new Intl.DateTimeFormat(locale, { day: "numeric", month: "short", year: "numeric" }),
);
const filedDate = perLocale(
  (locale) => new Intl.DateTimeFormat(locale, { day: "2-digit", month: "short", year: "numeric" }),
);

const valid = (n: number | null | undefined): n is number =>
  typeof n === "number" && Number.isFinite(n) && n >= 0;

/** Binary byte size split into value and unit: 1536 -> { "1.5", "KiB" }. */
export function bytesParts(bytes: number | null | undefined, locale: FormatLocale): FigureParts {
  if (!valid(bytes)) return { value: PLACEHOLDER, unit: "" };
  let i = 0;
  let v = bytes;
  while (v >= 1024 && i < BYTE_UNITS.length - 1) {
    v /= 1024;
    i++;
  }
  const format = i === 0 ? wholeNumber : oneDecimal;
  return { value: format(locale).format(v), unit: BYTE_UNITS[i] };
}

export function formatBytes(bytes: number | null | undefined, locale: FormatLocale): string {
  const p = bytesParts(bytes, locale);
  return p.unit ? `${p.value}${NBSP}${p.unit}` : p.value;
}

export function speedParts(
  bytesPerSecond: number | null | undefined,
  locale: FormatLocale,
): FigureParts {
  const p = bytesParts(bytesPerSecond, locale);
  return p.unit ? { value: p.value, unit: `${p.unit}/s` } : p;
}

const pad2 = (n: number) => String(n).padStart(2, "0");

/** Clock-style time: m:ss below an hour (mm:ss when padMinutes), h:mm:ss above. */
function clock(totalSeconds: number, padMinutes: boolean): string {
  const s = Math.floor(totalSeconds);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  if (h > 0) return `${h}:${pad2(m)}:${pad2(sec)}`;
  return `${padMinutes ? pad2(m) : m}:${pad2(sec)}`;
}

/** Remaining time, mm:ss or h:mm:ss; unknown renders as --:--. */
export function formatEta(seconds: number | null | undefined): string {
  if (!valid(seconds)) return "--:--";
  return clock(seconds, true);
}

/** Media duration, m:ss or h:mm:ss. */
export function formatDuration(seconds: number | null | undefined): string {
  if (!valid(seconds)) return PLACEHOLDER;
  return clock(seconds, false);
}

export const ACCESSION_DIGITS = 6;

export function accessionPrefix(locale: FormatLocale): string {
  return locale === "es" ? "N.º" : "No.";
}

export function accessionDigits(seq: number): string {
  const n = Number.isFinite(seq) && seq >= 0 ? Math.floor(seq) : 0;
  return String(n).padStart(ACCESSION_DIGITS, "0");
}

/** Whole count with thousands always grouped, as a register prints it: "1.731" / "1,731". */
export function formatCount(n: number, locale: FormatLocale): string {
  if (!Number.isFinite(n)) return PLACEHOLDER;
  return count(locale).format(n);
}

/** Whole-number percentage of a fraction 0..1 ("42 %" in es, "42%" in en). */
export function formatPercent(fraction: number | null | undefined, locale: FormatLocale): string {
  if (!valid(fraction)) return PLACEHOLDER;
  return percent(locale).format(Math.min(1, fraction));
}

/** Calendar date like "9 oct 2026" / "Oct 9, 2026". */
export function formatDate(date: string | Date, locale: FormatLocale): string {
  const d = typeof date === "string" ? new Date(date) : date;
  if (Number.isNaN(d.getTime())) return PLACEHOLDER;
  return calendarDate(locale).format(d);
}

/** Filing date: "09 oct 2026" (es) or "09 Oct 2026" (en), with a fixed-width day. */
export function formatFiledDate(date: string | Date, locale: FormatLocale): string {
  const d = typeof date === "string" ? new Date(date) : date;
  if (Number.isNaN(d.getTime())) return PLACEHOLDER;
  const parts = filedDate(locale).formatToParts(d);
  const get = (t: Intl.DateTimeFormatPartTypes) => parts.find((p) => p.type === t)?.value ?? "";
  const month = get("month").replace(/\./g, "");
  return `${get("day")}${NBSP}${month}${NBSP}${get("year")}`;
}
