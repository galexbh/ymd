import { beforeEach, describe, expect, it } from "vitest";
import i18n, { setupI18n } from "../../../../i18n";
import type { RoomCopy, RoomPerson } from "../../../../ipc/types";
import { leftText, listed, missingAloud, missingText, siteName } from "../words";

beforeEach(() => void setupI18n("es"));
const person = (name: string, copy: RoomCopy, awayUntil: number | null = null): RoomPerson => ({
  ...{ id: 1, name, character: null, awayUntil, listens: false, muted: false, copy },
});

describe("what a room says", () => {
  it("names them as people do", () => {
    expect(listed(["Ana", "Luis", "Sam"])).toBe("Ana, Luis y Sam");
    expect(siteName("Youtube")).toBe("YouTube");
    expect(siteName("Vimeo")).toBe("Vimeo");
  });

  it("tells the time that is left without seconds", () => {
    const { t } = i18n;
    expect(leftText(t, 240)).toBe("Quedan 4 h");
    expect(leftText(t, 192)).toBe("Quedan 3 h 12 min");
    expect(leftText(t, 60)).toBe("Queda 1 h");
    expect(leftText(t, 1)).toBe("Queda 1 min");
  });

  it("tells who is missing and why, and with more than one only who", () => {
    const { t } = i18n;
    const says = (...people: RoomPerson[]) => missingText(t, people, 62);
    const missing = person("Luis", { kind: "missing" });
    expect(says(missing)).toBe("Solo falta Luis, que aún no descarga la canción.");
    expect(says(person("Sam", { kind: "preparing", progress: 0.4 }))).toMatch(
      /^Solo falta Sam: va por el 40\s?%\.$/,
    );
    expect(says(person("Sam", { kind: "preparing", progress: null }))).toBe(
      "Solo falta Sam, que está preparando la canción.",
    );
    // Whoever is away is told so, whatever they had.
    expect(says(person("Noa", { kind: "ready" }, 1))).toBe(
      "Noa perdió la conexión. Se le guarda el lugar 1:02.",
    );
    expect(says(missing, person("Sam", { kind: "checking" }))).toBe("Faltan Luis y Sam.");
  });

  it("says aloud only what does not change at every moment", () => {
    const aloud = (...people: RoomPerson[]) => missingAloud(i18n.t, people);
    const missing = person("Luis", { kind: "missing" });
    expect(aloud(person("Sam", { kind: "preparing", progress: 0.4 }))).toBe(
      "Solo falta Sam, que está preparando la canción.",
    );
    expect(aloud(person("Noa", { kind: "ready" }, 1))).toBe("Noa perdió la conexión");
    // What is written says it already.
    expect(aloud(missing)).toBeNull();
    expect(aloud(missing, person("Noa", { kind: "ready" }, 1))).toBeNull();
    expect(aloud()).toBeNull();
  });
});
