import { describe, expect, it } from "vitest";
import { formatFiledDate } from "../format";

const NBSP = "\u00a0";

describe("formatFiledDate", () => {
  it("prints a two-digit day, the month without dots and the year", () => {
    const d = new Date(2026, 9, 9, 12);
    expect(formatFiledDate(d, "en")).toBe(`09${NBSP}Oct${NBSP}2026`);
    expect(formatFiledDate(d, "es")).toBe(`09${NBSP}oct${NBSP}2026`);
    expect(formatFiledDate(new Date(2026, 0, 5, 12), "es")).toBe(`05${NBSP}ene${NBSP}2026`);
    expect(formatFiledDate("nope", "es")).toBe("—");
  });
});
