import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { api } from "../../ipc/commands";
import { installMockBackend } from "../../ipc/mock";

/** What was made an address of. */
let files: Blob[];

beforeEach(() => {
  vi.resetModules();
  files = [];
  vi.spyOn(URL, "createObjectURL").mockImplementation((file) => `blob:${files.push(file as Blob)}`);
});
afterEach(() => {
  vi.restoreAllMocks();
});

it("the drawings come with Karaoke, and each one is asked for once", async () => {
  installMockBackend({ scenario: "complete", clock: "manual" });
  const { includedArt } = await import("../included");
  const first = includedArt("kiri");
  expect(includedArt("kiri")).toBe(first);
  await expect(first).resolves.toBe("blob:1");
  await expect(includedArt("theater-sky")).resolves.toBe("blob:2");
  expect(files.map((file) => [file.type, file.size])).toEqual([
    ["image/webp", 32_190],
    ["image/webp", 10_514],
  ]);
});

it("without Karaoke there are none, and with it they are asked for again", async () => {
  installMockBackend({ scenario: "ready", clock: "manual" });
  const { includedArt } = await import("../included");
  await expect(includedArt("amate")).rejects.toMatchObject({ code: "karaoke_missing" });
  installMockBackend({ scenario: "complete", clock: "manual" });
  await expect(includedArt("amate")).resolves.toBe("blob:1");
});

it("what the window asks for is what the backend has", async () => {
  installMockBackend({ scenario: "complete", clock: "manual" });
  const stages = (["theater", "patio", "terrace"] as const).flatMap((id) =>
    (["sky", "drape", "props"] as const).map((part) => `${id}-${part}` as const),
  );
  for (const art of [...stages, "kiri", "amate"] as const) {
    const head = new Uint8Array(await api.karaokeIncluded(art)).slice(0, 12);
    const text = String.fromCharCode(...head);
    expect([text.slice(0, 4), text.slice(8)]).toEqual(["RIFF", "WEBP"]);
  }
});
