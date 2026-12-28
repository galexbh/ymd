import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { isTranslated, isUnderstood, languageOptions } from "../languages";

describe("spoken languages", () => {
  it("the ones of the transcriber are those the backend knows", () => {
    const rust = readFileSync("src-tauri/core/src/deps/transcriber.rs", "utf8");
    const list = /const LANGUAGES: \[&str; (\d+)\] = \[([^\]]+)\]/.exec(rust)!;
    const codes = list[2].match(/[a-z]{2}/g)!;
    expect(codes).toHaveLength(Number(list[1]));
    const offered = languageOptions("es").map((o) => o.value);
    expect(offered.filter(isUnderstood).sort()).toEqual(codes.sort());
  });

  it("the ones of the translator are those there is a model for", () => {
    const rust = readFileSync("src-tauri/core/src/deps/translator_models.rs", "utf8");
    const pairs = [...rust.matchAll(/"([a-z]{2})-([a-z]{2})"/g)].map((m) => [m[1], m[2]]);
    const offered = languageOptions("es").map((o) => o.value);
    const translated = offered.filter(isTranslated).filter((code) => code !== "en");
    for (const [from, to] of [
      [0, 1],
      [1, 0],
    ]) {
      const known = pairs.filter((p) => p[from] === "en").map((p) => p[to]);
      expect(translated.sort()).toEqual(known.sort());
    }
  });
});
