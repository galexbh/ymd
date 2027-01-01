import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { problemsOf, textsOf } from "../check-dist.mjs";

const png = (what) => `data:image/png;base64,${Buffer.from(what).toString("base64")}`;
const MADE_UP = Array.from({ length: 60 }, (_, i) => `a made up sentence, number ${i}`);

let root;
const put = (path, content) => {
  const to = join(root, path);
  mkdirSync(dirname(to), { recursive: true });
  writeFileSync(to, content);
};
const problems = () => problemsOf(join(root, "dist"), root);

beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), "ymd-check-dist-"));
  put("src/assets/addons/karaoke.webp", "a picture of the add-on");
  put("src/assets/brand/isotype.svg", "the brand");
  put("public/favicon.svg", "the icon");
  put("src/App.tsx", 'export const title = "a sentence that the window says";');
  put("src/ipc/mock/fixtures.ts", `export const said = ${JSON.stringify(MADE_UP)};`);
  put("dist/assets/karaoke-B1ef.webp", "a picture of the add-on");
  put("dist/assets/index-C2aG.js", 'const a="a sentence that the window says";');
});
afterEach(() => rmSync(root, { recursive: true, force: true }));

describe("what the built window has", () => {
  it("is right with its own images and texts", () => {
    put("dist/assets/small-D3bH.js", `const b="${png("a picture of the add-on")}";`);
    expect(problems()).toEqual([]);
  });

  it("is not with a drawing of the karaoke, as a file or inside the code", () => {
    put("dist/assets/patio-E4cI.webp", "a stage");
    put("dist/assets/kiri-F5dJ.js", `const c="${png("a character")}";`);
    expect(problems()).toEqual([
      "an image that is not of the window: patio-E4cI.webp",
      "1 images inside the code that are not of the window",
    ]);
  });

  it("is not with a single text of the mock backend", () => {
    put("dist/assets/rest-G6eK.js", `const d=\`${MADE_UP[7]}\`;`);
    expect(problems()).toEqual([
      '1 texts of the mock backend, such as "a made up sentence, number 7"',
    ]);
  });

  it("is not looked at without a window, or without texts to look for", () => {
    put("src/ipc/mock/fixtures.ts", 'export const said = "only one sentence here";');
    expect(problems).toThrow(/only 1 texts/);
    rmSync(join(root, "dist/assets/index-C2aG.js"));
    expect(problems).toThrow(/there is no window/);
  });

  it("looks for what only the mock says, and not for the names of the commands", () => {
    const mock = `"a made up sentence" 'plugin:clipboard-manager|read_text' "said by both of them"`;
    expect(textsOf(mock, "said by both of them")).toEqual(["a made up sentence"]);
  });

  it("is looked at in CI, where it is built", () => {
    const ci = readFileSync(".github/workflows/ci.yml", "utf8");
    const job = ci.slice(ci.indexOf("\n  build-check:"));
    expect(job.indexOf("vite build")).toBeGreaterThan(0);
    expect(job.indexOf("node scripts/check-dist.mjs")).toBeGreaterThan(job.indexOf("vite build"));
  });
});
