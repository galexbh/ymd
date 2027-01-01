import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { installMockBackend } from "../../ipc/mock";
import { VENUES } from "../venues";

beforeEach(() => {
  installMockBackend({ scenario: "complete", clock: "manual" });
});

afterEach(() => {
  delete (HTMLImageElement.prototype as Partial<HTMLImageElement>).decode;
});

const PIECES = "sky curtain side valance floor bloom branch lampA lampB petalA petalB"
  .split(" ")
  .sort();

it("each stage has all of its pieces, and they are read once", async () => {
  const read = vi.fn(() => Promise.resolve());
  HTMLImageElement.prototype.decode = read;
  for (const venue of VENUES) {
    const art = await venue.art();
    expect(Object.keys(art).sort()).toEqual(PIECES);
    expect(await venue.art()).toBe(art);
  }
  expect(read).toHaveBeenCalledTimes(3 * VENUES.length);
});

it("what could not be read is read again the next time", async () => {
  vi.resetModules();
  const { THEATER } = await import("../venues");
  HTMLImageElement.prototype.decode = () => Promise.reject(new Error("no"));
  await expect(THEATER.art()).rejects.toThrow("no");
  HTMLImageElement.prototype.decode = () => Promise.resolve();
  await expect(THEATER.art()).resolves.toHaveProperty("sky");
});
