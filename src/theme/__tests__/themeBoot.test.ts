import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { beforeEach, describe, expect, it } from "vitest";
import { applyTheme, DEFAULT_THEME, THEME_CACHE_KEY } from "../applyTheme";

const script = readFileSync("public/theme-boot.js", "utf8");
const root = document.documentElement;

/** Runs the script the way index.html does, on a system in dark or in light. */
function boot(systemDark: boolean, storage: Pick<Storage, "getItem"> = localStorage) {
  root.removeAttribute("data-theme");
  const window = { matchMedia: () => ({ matches: systemDark }) };
  runInNewContext(script, { document, window, localStorage: storage });
  return root.dataset.theme;
}

describe("theme-boot.js, before the first paint", () => {
  beforeEach(() => localStorage.clear());

  it("follows the system until a theme is chosen", () => {
    expect(boot(true)).toBe("dark");
    expect(boot(false)).toBe("light");
    applyTheme({ ...DEFAULT_THEME, mode: "light" }, root, true);
    expect(boot(true)).toBe("light");
  });

  it("follows the system when the browser blocks storage", () => {
    const blocked = {
      getItem: () => {
        throw new Error("SecurityError");
      },
    };
    expect(boot(true, blocked)).toBe("dark");
    expect(boot(false, blocked)).toBe("light");
  });

  it("follows the system when the cache is damaged", () => {
    localStorage.setItem(THEME_CACHE_KEY, "{not json");
    expect(boot(true)).toBe("dark");
  });
});
