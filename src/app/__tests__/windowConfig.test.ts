// Tauri merges tauri.<platform>.conf.json over tauri.conf.json, but an array replaces the whole
// array: each platform file repeats the window. These tests keep the copies in step.
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const tauri = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..", "src-tauri");
const read = (name: string) => JSON.parse(readFileSync(join(tauri, name), "utf8"));
const base = read("tauri.conf.json").app.windows;
const { permissions } = read("capabilities/default.json") as {
  permissions: (string | { identifier: string; allow: unknown[] })[];
};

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
    const own = permissions.filter((p) => typeof p === "string" && p.startsWith("core:window:"));
    expect(own).toEqual([
      "core:window:allow-set-theme",
      "core:window:allow-start-dragging",
      // a double click on the drag region
      "core:window:allow-internal-toggle-maximize",
      "core:window:allow-is-maximized",
      "core:window:allow-minimize",
      "core:window:allow-toggle-maximize",
      "core:window:allow-close",
    ]);
  });

  it("grants no bundled permission sets and no way to open a path", () => {
    const ids = permissions.map((p) => (typeof p === "string" ? p : p.identifier));
    expect(ids.filter((id) => id.endsWith(":default"))).toEqual([]);
    // files and folders open through `open_item`, which looks the path up itself
    expect(ids).not.toContain("opener:allow-open-path");
    expect(permissions).toContainEqual({
      identifier: "opener:allow-open-url",
      allow: [{ url: "https://*" }, { url: "http://*" }],
    });
  });
});
