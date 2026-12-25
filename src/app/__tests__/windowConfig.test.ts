// Tauri merges tauri.<platform>.conf.json over tauri.conf.json, but an array replaces the whole
// array: each platform file repeats the window. These tests keep the copies in step.
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const tauri = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..", "src-tauri");
const read = (name: string) => JSON.parse(readFileSync(join(tauri, name), "utf8"));
const base = read("tauri.conf.json").app.windows;

describe("window configuration", () => {
  it.each([
    ["windows", { decorations: false }],
    [
      "macos",
      { titleBarStyle: "Overlay", hiddenTitle: true, trafficLightPosition: { x: 22, y: 24 } },
    ],
  ])("%s only changes its title bar", (platform, extra) => {
    const { app, ...rest } = read(`tauri.${platform}.conf.json`);
    expect(app).toEqual({ windows: [{ ...base[0], ...extra }] });
    expect(Object.keys(rest)).toEqual(["$schema"]);
  });

  it("allows just the window commands the title bar uses", () => {
    const { permissions } = read("capabilities/default.json") as { permissions: unknown[] };
    const own = permissions.filter((p) => typeof p === "string" && p.startsWith("core:window:"));
    expect(own).toEqual([
      "core:window:allow-set-theme",
      "core:window:allow-start-dragging",
      "core:window:allow-minimize",
      "core:window:allow-toggle-maximize",
      "core:window:allow-close",
    ]);
  });
});
