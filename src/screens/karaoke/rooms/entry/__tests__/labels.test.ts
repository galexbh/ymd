// The page that the server of a room shows sends whoever opens an invitation to these two places.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import en from "../../../../../i18n/en.json";
import es from "../../../../../i18n/es.json";

const page = readFileSync("rooms/server.js", "utf8");
const places = [...page.matchAll(/<b>([^<]+)<\/b>/g)].map(([, place]) => place);

describe("the page of the server", () => {
  it("names the way in as the app does, in both languages", () => {
    expect(places).toEqual(
      [es, en].map(({ nav, karaoke: { online } }) =>
        [nav.karaoke, online.menu, online.enter].join(" → "),
      ),
    );
    expect(places).toEqual([
      "Karaoke → Cantar en línea → Entrar a una sala",
      "Karaoke → Sing online → Join a room",
    ]);
  });
});
