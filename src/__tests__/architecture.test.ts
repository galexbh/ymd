// The shape of the window: which folder may use which. It reads the sources, so that breaking the
// order fails here, with the line to look at, and not a year later. The layers are explained in
// `docs/specs/ventana.md`, and those of the core in `src-tauri/core/tests/architecture.rs`.
import { readdirSync, readFileSync } from "node:fs";
import { join, posix, sep } from "node:path";
import { describe, expect, it } from "vitest";

/** From the base up. A folder uses itself and the ones of the layers below it, and not the other of
 * its own layer: `store` knows nothing of how it looks, and `ui` nothing of what ymd does. */
const LAYERS = [
  ["assets", "data", "shared", "styles"],
  ["ipc"],
  ["i18n"],
  ["theme"],
  ["store", "ui"],
  ["screens"],
  ["app"],
];
/** What puts everything together: it may use any of them. */
const TOP = ["App.tsx", "main.tsx", "dev"];
/** They are not published: the tests, and the fake backend of `pnpm dev:mock`. */
const isOutside = (path: string) =>
  path.startsWith("test/") || path.startsWith("ipc/mock/") || /(^|\/)__tests__\//.test(path);

interface Use {
  file: string;
  line: number;
  /** a path from `src`, or the name of a package */
  of: string;
  isOurs: boolean;
}

/** What a file imports: also only its types, and also what it waits for until it is needed. */
function usesOf(file: string, text: string): Use[] {
  const code = text.replace(/\/\*[\s\S]*?\*\/|^\s*\/\/.*$/gm, (note) =>
    note.replace(/[^\n]/g, " "),
  );
  const names = /\b(?:from|import)\s*(?:\(\s*)?"([^"]+)"/g;
  return [...code.matchAll(names)].map(({ 1: name, index }) => {
    const isOurs = name.startsWith(".");
    return {
      file,
      line: code.slice(0, index).split("\n").length,
      of: isOurs ? posix.join(posix.dirname(file), name) : name,
      isOurs,
    };
  });
}

const folderOf = (path: string) => path.split("/")[0];
/** From 0. The top is over all of them, and -1 is in none. */
function layerOf(folder: string): number {
  if (TOP.some((one) => one.replace(".tsx", "") === folder.replace(".tsx", "")))
    return LAYERS.length;
  return LAYERS.findIndex((layer) => layer.includes(folder));
}

/** Why a use is not allowed, or null. */
function wrong({ file, of, isOurs }: Use): string | null {
  const from = folderOf(file);
  if (!isOurs) {
    return of.startsWith("@tauri-apps/") && from !== "ipc" ? "only `ipc` talks with Tauri" : null;
  }
  const to = folderOf(of);
  const isBelow = layerOf(to) < layerOf(from) || from === to || layerOf(from) === LAYERS.length;
  return isBelow ? null : `\`${from}\` can't use \`${to}\``;
}

const ROOT = join(process.cwd(), "src");
const SOURCES = readdirSync(ROOT, { recursive: true, withFileTypes: true })
  .filter((entry) => entry.isFile() && /\.tsx?$/.test(entry.name) && !entry.name.endsWith(".d.ts"))
  .map((entry) =>
    join(entry.parentPath, entry.name)
      .slice(ROOT.length + 1)
      .split(sep)
      .join("/"),
  )
  .filter((path) => !isOutside(path));
const textOf = (path: string) => readFileSync(join(ROOT, path), "utf8");
const USES = SOURCES.flatMap((path) => usesOf(path, textOf(path)));
const tell = ({ file, line, of }: Use, why: string) => `src/${file}:${line} ${why} (${of})`;

describe("the shape of the window", () => {
  it("has every folder in a layer", () => {
    const folders = new Set(SOURCES.map(folderOf));
    const lost = [...folders].filter((name) => layerOf(name) < 0);
    expect(lost, "add it to LAYERS, and to docs/specs/ventana.md").toEqual([]);
    expect(SOURCES.length).toBeGreaterThan(150);
    expect(USES.length).toBeGreaterThan(SOURCES.length);
  });

  it("only lets a folder use the ones below it, and only `ipc` use Tauri", () => {
    const found = USES.flatMap((use) => {
      const why = wrong(use);
      return why ? [tell(use, why)] : [];
    });
    expect(found).toEqual([]);
  });

  it("knows nothing of what Tauri leaves in the page outside `ipc`", () => {
    const found = SOURCES.filter(
      (path) => folderOf(path) !== "ipc" && /__TAURI/.test(textOf(path)),
    );
    expect(found).toEqual([]);
  });

  it("publishes nothing of the tests, and the fake backend only through `main.tsx`", () => {
    const found = USES.filter(({ file, of }) => isOutside(`${of}/`) && file !== "main.tsx");
    expect(found.map((use) => tell(use, "is not published"))).toEqual([]);
    expect(USES.filter(({ of }) => of.startsWith("ipc/mock/")).map(({ of }) => of)).toEqual([
      "ipc/mock/boot",
    ]);
  });
});

describe("the one who watches", () => {
  const why = (file: string, text: string) => usesOf(file, text).map(wrong);

  it("sees what goes up, however it is written", () => {
    expect(why("store/a.ts", 'import { b } from "../app/b";')).toEqual(["`store` can't use `app`"]);
    expect(why("ui/A.tsx", 'import type {\n  B,\n} from "../store/b";')).toEqual([
      "`ui` can't use `store`",
    ]);
    expect(why("ipc/a.ts", 'export * from "../screens/queue/b";')).toEqual([
      "`ipc` can't use `screens`",
    ]);
    expect(why("i18n/a.ts", 'const b = () => import("../theme/b");')).toEqual([
      "`i18n` can't use `theme`",
    ]);
    expect(why("ui/A.tsx", 'import App from "../App";')).toEqual(["`ui` can't use `App`"]);
    expect(why("store/a.ts", 'import { B } from "../ui";')).toEqual(["`store` can't use `ui`"]);
    expect(why("theme/a.ts", 'await import(\n  "@tauri-apps/api/window"\n);')).toEqual([
      "only `ipc` talks with Tauri",
    ]);
  });

  it("lets the rest be", () => {
    const text = [
      'import { create } from "zustand";',
      'import { check } from "../ipc/updates";',
      'import { b } from "./b";',
      'import parts from "../assets/stage/theater.json";',
      '// it was: import { c } from "../app/c";',
      '/* import { d } from "../app/d"; */',
    ].join("\n");
    expect(why("store/a.ts", text)).toEqual([null, null, null, null]);
    expect(why("ipc/a.ts", 'import { listen } from "@tauri-apps/api/event";')).toEqual([null]);
    expect(why("App.tsx", 'import { Shell } from "./app/Shell";')).toEqual([null]);
    expect(why("screens/deps/A.tsx", 'import { B } from "../../ui";')).toEqual([null]);
  });

  it("says the line", () => {
    const [use] = usesOf("store/a.ts", '/* two\nlines */\nimport "../app/b";');
    expect(tell(use, "no")).toBe("src/store/a.ts:3 no (app/b)");
  });
});
