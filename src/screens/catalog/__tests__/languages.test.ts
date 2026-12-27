import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { isUnderstood, languageOptions } from "../languages";

describe("spoken languages", () => {
  it("the ones of the transcriber are those the backend knows", () => {
    const rust = readFileSync("src-tauri/src/deps/transcriber.rs", "utf8");
    const list = /const LANGUAGES: \[&str; (\d+)\] = \[([^\]]+)\]/.exec(rust)!;
    const codes = list[2].match(/[a-z]{2}/g)!;
    expect(codes).toHaveLength(Number(list[1]));
    const offered = languageOptions("es").map((o) => o.value);
    expect(offered.filter(isUnderstood).sort()).toEqual(codes.sort());
  });
});
