// The texts of the Windows installer. `src-tauri/windows/{Spanish,English}.nsh` replace the files of
// Tauri, so a text that is new there, or that changes, has to be copied here.
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { describe, expect, it } from "vitest";

const require = createRequire(join(process.cwd(), "package.json"));
const inWindows = (file) => readFileSync(join(process.cwd(), "src-tauri/windows", file), "utf8");

const textsIn = (source, language) =>
  Object.fromEntries(
    [...source.matchAll(new RegExp(`LangString (\\w+) \\$\\{${language}\\} "(.*)"`, "g"))].map(
      ([, name, text]) => [name, text],
    ),
  );

/** The ones tauri-cli has inside its program. */
function textsOfTauri(language) {
  const cli = require.resolve("@tauri-apps/cli/package.json");
  const names = Object.keys(JSON.parse(readFileSync(cli, "utf8")).optionalDependencies);
  for (const name of names) {
    let manifest;
    try {
      manifest = createRequire(cli).resolve(`${name}/package.json`);
    } catch {
      continue; // for another system
    }
    const { main } = JSON.parse(readFileSync(manifest, "utf8"));
    return textsIn(readFileSync(join(dirname(manifest), main), "utf8"), language);
  }
  throw new Error("tauri-cli has no program for this system");
}

const ours = (file, language) => textsIn(inWindows(file), language);

describe.each([
  ["Spanish.nsh", "LANG_SPANISH"],
  ["English.nsh", "LANG_ENGLISH"],
])("%s", (file, language) => {
  it("has the texts of Tauri, except the checkbox of the data", () => {
    const { deleteAppData: _tauri, ...theirs } = textsOfTauri(language);
    const { deleteAppData, ...mine } = ours(file, language);
    expect(Object.keys(theirs).length).toBeGreaterThan(20);
    expect(mine).toMatchObject(theirs);
    expect(Object.keys(mine).filter((name) => !(name in theirs))).toEqual(
      Object.keys(mine).filter((name) => name.startsWith("ymd")),
    );
    expect(deleteAppData).toBeTruthy();
  });

  it("has every text that the hooks use", () => {
    const hooks = inWindows("hooks.nsh");
    const used = new Set([...hooks.matchAll(/\$\((\w+)\)/g)].map(([, name]) => name));
    const own = Object.keys(ours(file, language)).filter((name) => name.startsWith("ymd"));
    expect(own.toSorted()).toEqual([...used].toSorted());
  });
});
