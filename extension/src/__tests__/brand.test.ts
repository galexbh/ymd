import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { MARK, type MarkGrid } from "../../../src/assets/brand/geometry";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");

describe("the ymd mark in the extension pages", () => {
  it.each([
    ["popup.html", 1],
    ["welcome.html", 2],
  ])("%s inlines the app's drawing", (page, count) => {
    const doc = new DOMParser().parseFromString(
      readFileSync(resolve(root, page), "utf8"),
      "text/html",
    );
    const marks = [...doc.querySelectorAll<SVGPathElement>("path[data-mark]")];
    expect(marks).toHaveLength(count);
    for (const mark of marks) {
      expect(mark.getAttribute("d")).toBe(MARK[Number(mark.dataset.mark) as MarkGrid]);
    }
  });
});
