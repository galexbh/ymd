import { readFileSync } from "node:fs";
import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { gridFor, MARK, WORD } from "../geometry";
import { Isotype, Logotype } from "../Logo";

const file = (path: string) => readFileSync(path, "utf8");

describe("brand", () => {
  it("picks the drawing made for each size", () => {
    expect([12, 16, 17, 24, 25, 96].map(gridFor)).toEqual([16, 16, 24, 24, 64, 64]);
  });

  it("draws the mark in the text colour", () => {
    render(<Isotype size={24} title="ymd" />);
    const svg = screen.getByRole("img", { name: "ymd" });
    expect(svg).toHaveAttribute("fill", "currentColor");
    expect(svg).toHaveAttribute("viewBox", "0 0 24 24");
    const path = svg.querySelector("path");
    expect(path).toHaveAttribute("d", MARK[24]);
    // the arrow is a hole in the front card
    expect(path).toHaveAttribute("fill-rule", "evenodd");
  });

  it("draws the lockup with the mark in the accent", () => {
    render(<Logotype height={32} title="ymd" />);
    const svg = screen.getByRole("img", { name: "ymd" });
    expect(svg).toHaveAttribute("width", "88");
    const [mark, word] = svg.querySelectorAll("path");
    expect(mark).toHaveAttribute("d", MARK[64]);
    expect(mark.style.fill).toBe("var(--accent)");
    expect(word).toHaveAttribute("d", WORD);
  });

  // `node scripts/brand.mjs` writes these from the geometry.
  it.each([
    ["src/assets/brand/isotype.svg", 64],
    ["src/assets/brand/isotype-24.svg", 24],
    ["src/assets/brand/isotype-16.svg", 16],
    ["src/assets/brand/logotype.svg", 64],
    ["public/favicon.svg", 16],
    ["website/public/favicon.svg", 16],
    ["docs/assets/ymd-isotype-light.svg", 64],
    ["docs/assets/ymd-isotype-dark.svg", 64],
    ["website/src/assets/ymd-logo-light.svg", 64],
    ["website/src/assets/ymd-logo-dark.svg", 64],
  ] as const)("%s is in step with the geometry", (path, grid) => {
    expect(file(path)).toContain(`d="${MARK[grid]}"`);
  });
});
