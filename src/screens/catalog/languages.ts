// Spoken languages offered for a transcript. The names come from the system, in the language of
// the app, so there is nothing to translate.

/** The 14 of Cohere Transcribe, the 25 European ones and a few more YouTube recognizes. */
const CODES = [
  "ar bg ca cs da de el en es et fi fr he hi hr hu id it ja ko lt lv",
  "ms mt nl no pl pt ro ru sk sl sv th tr uk vi zh",
].flatMap((line) => line.split(" "));

/** What the transcriber understands: the list of `speaks`, in `src-tauri/core/src/deps/transcriber.rs`. */
const UNDERSTOOD = new Set(
  "bg cs da de el en es et fi fr hr hu it lt lv mt nl pl pt ro ru sk sl sv uk".split(" "),
);

export const isUnderstood = (code: string) => UNDERSTOOD.has(code);

/** What the translator knows: every one of them but Maltese. */
export const isTranslated = (code: string) => code !== "mt";

/** Name of a language in the language of the app, as it goes in a sentence: "español". */
export function languageWord(code: string, locale: string): string {
  try {
    return new Intl.DisplayNames([locale], { type: "language" }).of(code) ?? code;
  } catch {
    // not a language code
    return code;
  }
}

/** The same, alone in a list: "Español". */
export function languageName(code: string, locale: string): string {
  const name = languageWord(code, locale);
  if (name === code) return code;
  return name.charAt(0).toLocaleUpperCase(locale) + name.slice(1);
}

/** Options for a field, in alphabetical order. */
export function languageOptions(locale: string): { value: string; label: string }[] {
  return CODES.map((code) => ({ value: code, label: languageName(code, locale) })).sort((a, b) =>
    a.label.localeCompare(b.label, locale),
  );
}
