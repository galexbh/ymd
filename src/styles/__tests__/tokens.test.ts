import { readdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const read = (rel: string) => readFileSync(fileURLToPath(new URL(rel, import.meta.url)), "utf8");
const tokensCss = read("../tokens.css");
import {
  AA_TEXT,
  CURATED_ACCENTS,
  DEFAULT_ACCENT,
  THEME_SURFACES,
  accentCssVars,
  contrastRatio,
  deriveAccent,
  parseHex,
  toHex,
  type ResolvedTheme,
} from "../../theme/accent";

function block(theme: ResolvedTheme): Record<string, string> {
  const m = new RegExp(`\\[data-theme="${theme}"\\]\\s*\\{([^}]*)\\}`).exec(tokensCss);
  if (!m) throw new Error(`no ${theme} block`);
  const out: Record<string, string> = {};
  for (const d of m[1].matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)) out[d[1]] = d[2].trim();
  return out;
}

const light = block("light");
const dark = block("dark");
const themes = { light, dark };

describe("tokens.css", () => {
  it("defines the same tokens in light and dark", () => {
    expect(Object.keys(light).sort()).toEqual(Object.keys(dark).sort());
    expect(Object.keys(light).length).toBeGreaterThan(20);
  });

  it("defines the required semantic tokens", () => {
    for (const k of [
      "--surface",
      "--surface-2",
      "--surface-sunken",
      "--text",
      "--text-muted",
      "--rule",
      "--rule-strong",
      "--accent",
      "--accent-hover",
      "--accent-active",
      "--accent-soft",
      "--on-accent",
      "--focus",
      "--danger",
      "--danger-soft",
      "--warning",
    ]) {
      expect(light, k).toHaveProperty([k]);
    }
  });

  it("mirrors the surfaces declared in accent.ts", () => {
    for (const t of ["light", "dark"] as const) {
      const s = THEME_SURFACES[t];
      expect(themes[t]["--surface"]).toBe(s.surface);
      expect(themes[t]["--surface-2"]).toBe(s.surface2);
      expect(themes[t]["--surface-sunken"]).toBe(s.sunken);
      expect(themes[t]["--surface-raised"]).toBe(s.raised);
      expect(themes[t]["--text"]).toBe(s.text);
    }
  });

  it("ships the derived default accent", () => {
    for (const t of ["light", "dark"] as const) {
      const vars = accentCssVars(deriveAccent(DEFAULT_ACCENT, t));
      for (const [k, v] of Object.entries(vars)) expect(themes[t][k], `${t} ${k}`).toBe(v);
    }
  });

  it("meets AA for text roles on every surface", () => {
    for (const t of ["light", "dark"] as const) {
      const v = themes[t];
      const surfaces = [
        "--surface",
        "--surface-2",
        "--surface-sunken",
        "--surface-raised",
        "--surface-hover",
      ].map((k) => v[k]);
      for (const bg of surfaces) {
        expect(contrastRatio(v["--text"], bg)).toBeGreaterThanOrEqual(AA_TEXT);
        expect(contrastRatio(v["--text-muted"], bg), `${t} muted on ${bg}`).toBeGreaterThanOrEqual(
          AA_TEXT,
        );
        expect(contrastRatio(v["--danger"], bg), `${t} danger on ${bg}`).toBeGreaterThanOrEqual(
          AA_TEXT,
        );
        expect(contrastRatio(v["--text-faint"], bg), `${t} faint on ${bg}`).toBeGreaterThanOrEqual(
          3,
        );
      }
      expect(contrastRatio(v["--warning"], v["--surface"])).toBeGreaterThanOrEqual(AA_TEXT);
      expect(contrastRatio(v["--on-danger"], v["--danger"])).toBeGreaterThanOrEqual(AA_TEXT);
      expect(contrastRatio(v["--on-danger"], v["--danger-hover"])).toBeGreaterThanOrEqual(AA_TEXT);
      expect(contrastRatio(v["--text"], v["--danger-soft"])).toBeGreaterThanOrEqual(AA_TEXT);
      expect(
        contrastRatio(v["--danger"], v["--danger-soft"]),
        `${t} danger on danger-soft`,
      ).toBeGreaterThanOrEqual(AA_TEXT);
      expect(contrastRatio(v["--text"], v["--warning-soft"])).toBeGreaterThanOrEqual(AA_TEXT);
      expect(
        contrastRatio(v["--warning"], v["--warning-soft"]),
        `${t} warning on warning-soft`,
      ).toBeGreaterThanOrEqual(AA_TEXT);
      expect(
        contrastRatio(v["--rule-strong"], v["--surface"]),
        `${t} control border`,
      ).toBeGreaterThanOrEqual(2);
    }
  });
});

/** `top` painted over an opaque colour; `top` is a hex with an alpha, or a `rgb(r g b / a)`. */
function over(top: string, bottom: string, alpha = 1): string {
  const m = /^rgb\((\d+) (\d+) (\d+)(?: \/ ([\d.]+))?\)$/.exec(top);
  const t = m ? { r: +m[1] / 255, g: +m[2] / 255, b: +m[3] / 255 } : parseHex(top)!;
  const a = m ? Number(m[4] ?? 1) : alpha;
  const b = parseHex(bottom)!;
  const mix = (x: number, y: number) => x * a + y * (1 - a);
  return toHex({ r: mix(t.r, b.r), g: mix(t.g, b.g), b: mix(t.b, b.b) });
}

describe("glass", () => {
  const percent = (name: string, css = tokensCss) => {
    const m = new RegExp(`${name}:\\s*(\\d+)%`).exec(css);
    if (!m) throw new Error(`no ${name}`);
    return Number(m[1]) / 100;
  };
  const rail = percent("--glow-rail");
  const page = percent("--glow-page");
  // the eight inks, plus custom colours that sit at the edge of what deriveAccent allows
  const accents = [...CURATED_ACCENTS.map((a) => a.hex), "#ff0000", "#ffe000", "#00ff88"];

  it.each(["light", "dark"] as const)("keeps text at AA in %s with any accent", (theme) => {
    const v = themes[theme];
    for (const hex of accents) {
      const { accent, accentSoft } = deriveAccent(hex, theme);
      const ground = over(accent, v["--ground-base"], page);
      const card = over(v["--card"], ground);
      const panel = over(v["--glass"], ground);
      const railPanel = over(v["--glass"], over(accent, v["--ground-base"], rail));
      const at = (role: string, on: string) => `${theme} ${hex}: ${role} on ${on}`;

      for (const [name, bg] of Object.entries({ ground, card, panel, railPanel })) {
        for (const role of ["--text", "--text-muted", "--danger", "--warning"]) {
          expect(contrastRatio(v[role], bg), at(role, name)).toBeGreaterThanOrEqual(AA_TEXT);
        }
        expect(
          contrastRatio(v["--text-faint"], bg),
          at("--text-faint", name),
        ).toBeGreaterThanOrEqual(3);
      }
      // accent text belongs on glass, a card or its own tint, never on the bare ground
      for (const [name, bg] of Object.entries({ card, panel, railPanel, accentSoft })) {
        expect(contrastRatio(accent, bg), at("--accent", name)).toBeGreaterThanOrEqual(AA_TEXT);
      }
      for (const bg of [card, panel]) {
        expect(
          contrastRatio(v["--text"], over(v["--control"], bg)),
          at("--text", "--control"),
        ).toBeGreaterThanOrEqual(AA_TEXT);
        const well = over(v["--well"], bg);
        expect(
          contrastRatio(v["--text-muted"], well),
          at("--text-muted", "--well"),
        ).toBeGreaterThanOrEqual(AA_TEXT);
        // the chosen segment: its label follows the accent in light, the text colour in dark
        const ink = v["--well-ink"] === "var(--accent)" ? accent : v["--text"];
        expect(
          contrastRatio(ink, over(v["--well-on"], well)),
          at("--well-ink", "--well-on"),
        ).toBeGreaterThanOrEqual(AA_TEXT);
      }
    }
  });

  it.each(["light", "dark"] as const)("keeps bar text at AA over any content in %s", (theme) => {
    const v = themes[theme];
    // thumbnails of any colour scroll under the bars; the blur only ever softens these extremes
    for (const behind of ["#000000", "#ffffff"]) {
      for (const role of ["--text", "--text-muted"]) {
        expect(
          contrastRatio(v[role], over(v["--glass-bar"], behind)),
          `${theme}: ${role} on --glass-bar over ${behind}`,
        ).toBeGreaterThanOrEqual(AA_TEXT);
      }
    }
  });

  it("softens the rail glow when the rail folds and page text sits near it", () => {
    const narrow = /@media \(max-width: 1000px\) \{([\s\S]*?)\n\}/.exec(tokensCss);
    expect(percent("--glow-rail", narrow![1])).toBeLessThanOrEqual(page);
  });

  it("turns solid when the system asks for less transparency or forces its colours", () => {
    const m =
      /@media \(prefers-reduced-transparency: reduce\), \(forced-colors: active\) \{([\s\S]*?)\n\}/.exec(
        tokensCss,
      );
    const solid: Record<string, string> = {};
    for (const d of m![1].matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)) solid[d[1]] = d[2].trim();
    expect(solid["--ground"]).toBe("none");
    expect(solid["--glass-blur"]).toBe("none");
    // every translucent fill gets an opaque counterpart
    for (const theme of [light, dark]) {
      for (const [name, value] of Object.entries(theme)) {
        if (/^--(shadow|scrim|glow|glass-shadow|card-shadow)/.test(name)) continue;
        if (value.includes("/")) expect(solid, name).toHaveProperty([name]);
      }
    }
    for (const value of Object.values(solid)) expect(value).toMatch(/^(none|var\(--[\w-]+\))$/);
  });
});

describe("a song that is being sung", () => {
  it.each(["light", "dark"] as const)("reads well in %s", (theme) => {
    const v = themes[theme];
    const pairs = {
      "--sing-ground": ["--sing-ink", "--sing-muted", "--sing-focus"],
      "--sing-control": ["--sing-ink", "--sing-muted"],
      "--sing-control-hover": ["--sing-ink", "--sing-muted"],
      "--sing-band": ["--sing-text", "--sing-next", "--sing-sung"],
      "--sing-sheet": ["--sing-text", "--sing-next", "--sing-sung", "--accent"],
      // how a line went, on each colour of the tag
      "--sing-focus": ["--sing-tag"],
      "--sing-right": ["--sing-tag"],
      "--sing-off": ["--sing-tag"],
      "--sing-muted": ["--sing-tag"],
      "--sing-ink": ["--sing-tag"],
    };
    for (const [bg, inks] of Object.entries(pairs)) {
      for (const ink of inks) {
        const reads = contrastRatio(v[ink], v[bg]);
        expect(reads, `${theme}: ${ink} on ${bg}`).toBeGreaterThanOrEqual(AA_TEXT);
      }
    }
    // The bars are no text.
    for (const bar of ["--sing-progress", "--sing-focus"]) {
      expect(contrastRatio(v[bar], v["--sing-track"]), bar).toBeGreaterThanOrEqual(3);
    }
    // Nor are the notes and the voice.
    for (const ink of ["ink", "missed", "right", "focus", "off", "progress"]) {
      const seen = contrastRatio(v[`--sing-${ink}`], v["--sing-board"]);
      expect(seen, `${theme}: ${ink} on the board`).toBeGreaterThanOrEqual(3);
    }
  });

  it("is night in both themes", () => {
    expect(light["--sing-ground"]).toBe(dark["--sing-ground"]);
  });
});

describe("stylesheets", () => {
  // an unknown variable fails silently in the browser: the declaration is just dropped
  it("only use variables that exist", () => {
    const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..");
    const files = ["src", "extension/src"].flatMap((dir) =>
      (readdirSync(join(root, dir), { recursive: true }) as string[])
        .filter((f) => f.endsWith(".css"))
        .map((f) => join(root, dir, f)),
    );
    expect(files.length).toBeGreaterThan(15);
    const global = new Set([...tokensCss.matchAll(/(--[\w-]+)\s*:/g)].map((m) => m[1]));
    const unknown = files.flatMap((file) => {
      const css = readFileSync(file, "utf8");
      const own = new Set([...css.matchAll(/(--[\w-]+)\s*:/g)].map((m) => m[1]));
      // `var(--x, fallback)` is set from a component on purpose
      return [...css.matchAll(/var\((--[\w-]+)\s*\)/g)]
        .filter(([, name]) => !global.has(name) && !own.has(name))
        .map(([, name]) => `${name} in ${file}`);
    });
    expect(unknown).toEqual([]);
  });
});

describe("component styles", () => {
  const uiDir = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "ui");
  const modules = Object.fromEntries(
    readdirSync(uiDir)
      .filter((f) => f.endsWith(".module.css"))
      .map((f) => [f, read(`../../ui/${f}`)]),
  );

  it("never use raw hex colors", () => {
    expect(Object.keys(modules).length).toBeGreaterThan(5);
    for (const [file, css] of Object.entries(modules)) {
      const withoutDataUris = css.replace(/url\("data:[^"]*"\)/g, "");
      expect(withoutDataUris.match(/#[0-9a-fA-F]{3,8}\b/g), file).toBeNull();
    }
  });
});
