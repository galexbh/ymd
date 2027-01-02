// Singing in a room in the running app: the own turn, hearing somebody else, what goes wrong, and
// the results.
import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { calls } from "../../../../app/__tests__/harness";
import { api } from "../../../../ipc/commands";
import { ROOM_PEOPLE } from "../../../../ipc/mock/rooms";
import type { RoomSingRequest, RoomTurn, SingOrder } from "../../../../ipc/types";
import type { Performer } from "../../../../store/characters";
import { useKaraoke } from "../../../../store/karaoke";
import { useNav } from "../../../../store/nav";
import { lagOf, useSinging } from "../../../../store/singing";
import { Show } from "../../stage/show";
import { performerOf } from "../people";
import {
  button,
  enterRoom,
  key,
  none,
  press,
  readyRoom,
  wait,
  withSong,
  type InRoom,
} from "./inRoom";

vi.mock("../../stage/Portrait", () => ({
  Portrait: ({ character }: { character: Performer }) => (
    <i data-testid="face" data-character={character.id} />
  ),
}));

let hidden = false;
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  localStorage.clear();
  hidden = false;
});

const stage = () => screen.getByTestId("room-stage");
const phase = () => stage().dataset.phase;
/** What is said over the song. When the lyrics come is another group, and never under one. */
const sheet = () => within(stage()).getByRole("group");
const noSheet = () =>
  within(stage()).queryByRole("group", { name: (name) => name !== "Momento de la letra" }) === null;
const points = () =>
  Number(screen.getByTestId("sing-points").firstElementChild!.textContent.replace(/\D/g, ""));
const queue = () =>
  within(screen.getByRole("list", { name: "Turnos" }))
    .getAllByRole("listitem")
    .map((one) => one.textContent);
const orders = ({ be }: InRoom) =>
  calls(be, "karaoke_order")
    .filter((one) => (one.args!.runId as string).startsWith("sing-"))
    .map((one) => (one.args!.order as SingOrder).do)
    .filter((what) => what !== "volume" && what !== "alive");
/** A whole song goes by, and its frames are not what is looked at. */
const SONG_TAKES = 20_000;
const slowFrames = () =>
  vi.stubGlobal("requestAnimationFrame", (draw: FrameRequestCallback) =>
    setTimeout(() => draw(performance.now()), 200),
  );
const turns = ({ be }: InRoom) => be.snapshot().rooms.room!.turns;

/** Until the count ends. */
const OPENS = 300 + 3 * 600 + 100;

/** Ana has the turn, with Luis and Sam after. */
async function myTurn(guests = 2) {
  const room = await readyRoom(guests);
  press("Empezar");
  await wait(300);
  return room;
}

/** Luis sings, and Ana hears it. */
async function theirTurn(guests = 2) {
  const room = await myTurn(guests);
  press("Paso esta vez");
  await wait(100);
  return room;
}

describe("the own turn", () => {
  it("is ready before it begins, and says once that the others hear", async () => {
    const room = await myTurn();
    expect(screen.queryByRole("navigation", { name: "Secciones" })).toBeNull();
    expect(phase()).toBe("next");
    expect(sheet()).toHaveAccessibleName("Te toca");
    expect(sheet()).toHaveTextContent(
      "Abres tú. Los demás te oyen cuando cantas, y alguien podría grabarte.",
    );
    expect(screen.getByTestId("mic-level")).toBeVisible();
    // Nobody is heard until it begins.
    expect(room.asked("room_sing")).toEqual([]);
    expect(turns(room)[0].state).toBe("next");
    press("Empezar");
    await wait(OPENS);
    expect(phase()).toBe("playing");
    expect(room.asked("room_sing")).toHaveLength(1);
    expect(orders(room)).toEqual(["play"]);
    expect(screen.queryByTestId("mic-level")).toBeNull();

    // The next time they know.
    key("Escape");
    await wait(100);
    press("Dejar mi turno");
    await wait(100);
    await room.others((rooms) => [rooms.begin(), rooms.finish(), rooms.begin(), rooms.finish()]);
    await wait(100);
    press("Otra vez");
    await wait(300);
    expect(sheet()).toHaveTextContent("Abres tú. Cuando empieces, los demás te oyen.");
  });

  it("is in the key of the song, even if it was given another one", async () => {
    const room = await enterRoom();
    const { itemId } = useKaraoke.getState().songs!.find((one) => one.title.includes("papel"))!;
    const change = api.karaokeSetKey(itemId, -3);
    await wait(100);
    await change;
    await room.others((rooms) => rooms.enter());
    await withSong(room);
    expect(screen.queryByRole("group", { name: "Tono" })).toBeNull();
    press("Empezar");
    await wait(300);
    press("Empezar");
    await wait(OPENS);
    expect(phase()).toBe("playing");
    expect(room.be.snapshot().karaoke.sounds).toBe(0);
    expect(screen.getByRole("group", { name: "Momento de la letra" })).toBeVisible();
    expect(screen.queryByRole("group", { name: "Tono" })).toBeNull();
    // Nor while it is sung.
    const again = api.karaokeSetKey(itemId, 2);
    await wait(100);
    await again;
    expect(room.be.snapshot().karaoke.sounds).toBe(0);
  });

  it("can be sung without being heard", async () => {
    const { asked } = await myTurn();
    fireEvent.click(within(sheet()).getByRole("switch", { name: /^Que no me oigan/ }));
    await wait();
    expect(asked("room_mute")).toEqual([{ muted: true }]);
    press("Empezar");
    await wait(OPENS);
    expect(screen.getByText("No te oyen")).toBeVisible();
    press("Que no me oigan");
    await wait();
    expect(asked("room_mute")).toHaveLength(2);
    expect(screen.getByText("Te oyen")).toBeVisible();
  });

  it("can be given up before it begins", async () => {
    const room = await myTurn();
    press("Paso esta vez");
    await wait(100);
    expect(turns(room)[0].state).toBe("left");
    expect(sheet()).toHaveAccessibleName("Le toca a Luis");
    expect(queue()[0]).toBe("Túpasó");
    expect(screen.queryByTestId("mic-level")).toBeNull();
  });

  it(
    "gives points, and then comes the next one",
    async () => {
      const room = await myTurn();
      slowFrames();
      press("Empezar");
      await wait(OPENS);
      expect(stage()).toHaveTextContent("Ana (tú)Normal · sigue Luis");
      await wait(20_000);
      expect(points()).toBeGreaterThan(500);
      await wait(45_000);
      expect(turns(room)[0].state).toBe("done");
      expect(sheet()).toHaveAccessibleName("Le toca a Luis");
      expect(sheet()).toHaveTextContent(
        /^Le toca a LuisAna hizo [\d\s]+ puntos\. Empieza en cuanto/,
      );
      // What is over the stage is of who has the turn now.
      expect(points()).toBe(0);
      expect(screen.getByText("0:00 de 1:02")).toBeVisible();
    },
    SONG_TAKES,
  );

  it("stops in a pause, and goes on where it was", async () => {
    const room = await myTurn();
    press("Empezar");
    await wait(OPENS + 5000);
    key(" ");
    await wait(100);
    expect(phase()).toBe("paused");
    expect(sheet()).toHaveTextContent("Los demás te esperan.");
    expect(button("Seguir")).toHaveFocus();
    press("Seguir");
    await wait(2000);
    expect(phase()).toBe("playing");
    expect(orders(room)).toEqual(["play", "pause", "play"]);
  });

  it("space pauses from the volume", async () => {
    const room = await myTurn();
    press("Empezar");
    await wait(OPENS + 5000);
    act(() => screen.getByRole("slider", { name: "Música" }).focus());
    key(" ");
    await wait(100);
    expect(phase()).toBe("paused");
    expect(orders(room)).toEqual(["play", "pause"]);
  });

  it("goes on where it was, with its points, also after a pause that closes the song", async () => {
    const room = await myTurn();
    press("Empezar");
    await wait(OPENS + 12_000);
    const before = points();
    expect(before).toBeGreaterThan(0);
    key("Escape");
    await wait(35_000);
    expect(room.be.snapshot().karaoke.sing).toMatchObject({ phase: "ended", why: "silence" });
    // For them, and for the others, it is only a pause.
    expect(phase()).toBe("paused");
    expect(sheet()).toHaveAccessibleName("En pausa");
    expect(sheet()).toHaveTextContent("Los demás te esperan.");
    expect(turns(room)[0].state).toBe("singing");
    const { turn } = turns(room)[0];
    press("Seguir");
    await wait(OPENS);
    expect(phase()).toBe("playing");
    expect(turns(room)[0].turn).toBe(turn);
    expect(points()).toBeGreaterThanOrEqual(before);
    expect(room.be.snapshot().karaoke.sing!.ms).toBeGreaterThan(11_000);
  });

  it("stops when the window is hidden, and the microphone with it", async () => {
    vi.spyOn(document, "hidden", "get").mockImplementation(() => hidden);
    const hide = (on: boolean) => {
      hidden = on;
      act(() => void document.dispatchEvent(new Event("visibilitychange")));
    };
    const { be } = await myTurn();
    hide(true);
    await wait(100);
    expect(be.snapshot().karaoke.sing).toBeNull();
    hide(false);
    await wait(100);
    press("Empezar");
    await wait(OPENS);
    expect(be.snapshot().karaoke.sing).toMatchObject({ phase: "playing", microphone: true });
    hide(true);
    await wait(100);
    expect(be.snapshot().karaoke.sing).toMatchObject({ phase: "paused", microphone: false });
  });

  it("goes on with another microphone, or is given up, when it fails", async () => {
    const room = await myTurn();
    press("Empezar");
    await wait(OPENS);
    act(() => room.be.karaoke.interrupt("microphone"));
    await wait(100);
    expect(sheet()).toHaveTextContent("No se puede usar el micrófono.");
    // Nobody sings without one in a room.
    expect(none(/sin micrófono/i)).toBe(true);
    press("Intentar otra vez");
    await wait(2000);
    expect(phase()).toBe("playing");
  });

  it("begins again when the song broke", async () => {
    const room = await myTurn();
    press("Empezar");
    await wait(OPENS);
    const [before] = turns(room);
    act(() => room.be.karaoke.interrupt("error"));
    await wait(100);
    expect(turns(room)[0]).toMatchObject({ who: 0, state: "next" });
    expect(turns(room)[0].turn).not.toBe(before.turn);
    const alert = screen.getByRole("alert");
    expect(within(alert).getByRole("button", { name: "Dejar mi turno" })).toBeEnabled();
    fireEvent.click(within(alert).getByRole("button", { name: "Reintentar" }));
    await wait(OPENS);
    expect(phase()).toBe("playing");
  });

  it("says why it can't begin, and tries again", async () => {
    const { asked } = await myTurn();
    const why = { code: "song_damaged", detail: "it can't be read" };
    vi.spyOn(api, "roomSing").mockRejectedValueOnce(why);
    press("Empezar");
    await wait(100);
    const alert = screen.getByRole("alert");
    expect(within(alert).getByRole("button", { name: "Dejar mi turno" })).toBeEnabled();
    fireEvent.click(within(alert).getByRole("button", { name: "Reintentar" }));
    await wait(OPENS);
    expect(asked("room_sing")).toHaveLength(1);
    expect(phase()).toBe("playing");
  });

  it("says that it could not be, and nothing of a download, when nobody knows why", async () => {
    await myTurn();
    vi.spyOn(api, "roomSing").mockRejectedValueOnce({ code: "unknown", detail: "it is busy" });
    press("Empezar");
    await wait(100);
    const alert = screen.getByRole("alert");
    expect(alert).toHaveTextContent("No se pudoPrueba otra vez en un momento.it is busy");
    expect(within(alert).getByRole("button", { name: "Dejar mi turno" })).toBeEnabled();
  });
});

describe("somebody else's turn", () => {
  it("waits for them, and then they are heard with their points", async () => {
    const room = await theirTurn();
    expect(phase()).toBe("next");
    expect(sheet()).toHaveTextContent("Empieza en cuanto Luis pulse Empezar.");
    await room.others((rooms) => rooms.begin());
    await wait(12_000);
    expect(phase()).toBe("playing");
    expect(noSheet()).toBe(true);
    expect(stage()).toHaveTextContent("LuisNormal · sigue Sam");
    expect(screen.getByText("Canta Luis", { selector: "span" })).toBeVisible();
    expect(points()).toBeGreaterThan(500);
    expect(screen.getByTestId("sing-line")).toBeVisible();
    expect(queue()).toEqual(["Túpasó", "Luiscanta", "Samespera"]);
    // Nothing is asked of a song that is of somebody else, but how loud it is.
    expect(orders(room)).toEqual([]);
    expect(none("Que no me oigan")).toBe(true);
    expect(none(/Pausa/)).toBe(true);
  });

  it("is as loud as each one wants, and the own voice is another one", async () => {
    const room = await theirTurn();
    await room.others((rooms) => rooms.begin());
    await wait(2000);
    fireEvent.change(screen.getByRole("slider", { name: "Voz de Luis" }), {
      target: { value: "40" },
    });
    await wait(300);
    const told = calls(room.be, "karaoke_order").slice(-1)[0].args!.order;
    expect(told).toMatchObject({ do: "volume", voice: 0.4 });
  });

  it(
    "is heard to the end, although the room already knows the points",
    async () => {
      const room = await theirTurn();
      slowFrames();
      await room.others((rooms) => rooms.begin());
      await wait(62_050);
      expect(turns(room)[1].state).toBe("done");
      expect(phase()).toBe("playing");
      expect(stage()).toHaveTextContent("LuisNormal · sigue Sam");
      await wait(1500);
      expect(phase()).toBe("next");
      expect(sheet()).toHaveAccessibleName("Le toca a Sam");
    },
    SONG_TAKES,
  );

  it("can only be skipped by who opened the room", async () => {
    const room = await theirTurn();
    const { turn } = turns(room)[1];
    press("Saltar su turno");
    await wait(100);
    expect(room.asked("room_skip")).toEqual([{ turn }]);
    expect(sheet()).toHaveAccessibleName("Le toca a Sam");
  });

  it("says that they are about to begin until they are heard, and not that they are in pause", async () => {
    const room = await theirTurn();
    await room.others((rooms) => [rooms.begin(), rooms.setStuck(true)]);
    await wait(3000);
    expect(phase()).toBe("coming");
    expect(noSheet()).toBe(true);
    expect(screen.queryByText("En pausa")).toBeNull();
    expect(within(stage()).getAllByRole("status")[0]).toHaveTextContent("Luis está por empezar");
    expect(queue()[1]).toBe("Luisahora");
    // What there is to choose meanwhile.
    expect(screen.getByRole("slider", { name: "Voz de Luis" })).toBeEnabled();
    expect(screen.queryByText("Canta Luis", { ignore: "[role=status]" })).toBeNull();
    await room.others((rooms) => rooms.setStuck(false));
    await wait(1000);
    expect(phase()).toBe("playing");
    expect(queue()[1]).toBe("Luiscanta");
    expect(screen.queryByText("Luis está por empezar")).toBeNull();
    expect(screen.getByText("Canta Luis", { ignore: "[role=status]" })).toBeVisible();
  });

  it("says that they did not want to be heard, in the place of how loud they are", async () => {
    const room = await theirTurn();
    await room.others((rooms) => [rooms.mutes(1, true), rooms.begin()]);
    await wait(2000);
    expect(phase()).toBe("playing");
    expect(screen.getByText("Luis apagó su voz")).toBeVisible();
    expect(screen.queryByRole("slider", { name: "Voz de Luis" })).toBeNull();
    expect(screen.getByRole("slider", { name: "Música" })).toBeEnabled();
    await room.others((rooms) => rooms.mutes(1, false));
    expect(screen.queryByText("Luis apagó su voz")).toBeNull();
    expect(screen.getByRole("slider", { name: "Voz de Luis" })).toBeEnabled();
  });

  it("can be skipped when their voice never comes", async () => {
    const room = await theirTurn();
    await room.others((rooms) => [rooms.begin(), rooms.setStuck(true)]);
    await wait(8200);
    expect(sheet()).toHaveTextContent("La voz de Luis no llega. Sigue sola cuando vuelva.");
    press("Saltar su turno");
    await wait(100);
    expect(sheet()).toHaveAccessibleName("Le toca a Sam");
  });

  it("stops by itself while their voice does not arrive", async () => {
    const room = await theirTurn();
    await room.others((rooms) => rooms.begin());
    await wait(5000);
    await room.others((rooms) => rooms.setStuck(true));
    await wait(300);
    expect(sheet()).toHaveTextContent("La voz de Luis no llega. Sigue sola cuando vuelva.");
    await room.others((rooms) => rooms.setStuck(false));
    await wait(1000);
    expect(phase()).toBe("playing");
    expect(noSheet()).toBe(true);
  });

  it("waits for who lost the connection, and goes on without them", async () => {
    const room = await theirTurn();
    await room.others((rooms) => rooms.begin());
    await wait(5000);
    await room.others((rooms) => rooms.loses(1));
    expect(phase()).toBe("gone");
    expect(sheet()).toHaveAccessibleName("Luis perdió la conexión");
    expect(sheet()).toHaveTextContent("Tiene 2:00 para volver a su turno.");
    expect(queue()[1]).toBe("Luis2:00");
    await room.others((rooms) => rooms.returns(1));
    expect(sheet()).toHaveAccessibleName("Le toca a Luis");
    expect(sheet()).toHaveTextContent("Luis ya volvió. La canción sigue cuando quiera.");
    await room.others((rooms) => rooms.begin());
    await wait(1000);
    expect(phase()).toBe("playing");
    await room.others((rooms) => rooms.loses(1));
    // Of whoever comes next nothing was heard.
    press("Seguir con Sam");
    await wait(100);
    expect(sheet()).toHaveAccessibleName("Le toca a Sam");
  });

  it("keeps what was heard of who lost the connection until they are heard again", async () => {
    const room = await theirTurn();
    await room.others((rooms) => rooms.begin());
    await wait(13_000);
    const before = points();
    const time = () => screen.getByRole("banner").textContent.match(/\d+:\d\d de/)![0];
    const at = time();
    expect(before).toBeGreaterThan(0);
    expect(at).toMatch(/^0:1/);
    const same = () => expect([points(), time()]).toEqual([before, at]);
    await room.others((rooms) => rooms.loses(1));
    expect(phase()).toBe("gone");
    same();
    // They are back, and did not go on yet.
    await room.others((rooms) => rooms.returns(1));
    await wait(2000);
    expect(phase()).toBe("next");
    same();
    await room.others((rooms) => [rooms.begin(), rooms.setStuck(true)]);
    await wait(1000);
    expect(phase()).toBe("coming");
    same();
    await room.others((rooms) => rooms.setStuck(false));
    await wait(3000);
    expect(phase()).toBe("playing");
    expect(points()).toBeGreaterThanOrEqual(before);
    expect(time() > at).toBe(true);
    // Whoever comes next begins with nothing.
    await room.others((rooms) => rooms.loses(1));
    press("Seguir con Sam");
    await wait(100);
    expect(sheet()).toHaveAccessibleName("Le toca a Sam");
    expect([points(), time()]).toEqual([0, "0:00 de"]);
  });

  it("goes to the next one when somebody leaves", async () => {
    const room = await theirTurn();
    await room.others((rooms) => rooms.begin());
    await wait(5000);
    await room.others((rooms) => rooms.leave(1));
    await wait(100);
    expect(sheet()).toHaveAccessibleName("Le toca a Sam");
    expect(queue()[1]).toBe("Luispasó");
  });

  it("takes the keyboard to nobody's song", async () => {
    const room = await theirTurn();
    await room.others((rooms) => rooms.begin());
    await wait(5000);
    key(" ");
    await wait(100);
    expect(phase()).toBe("playing");
    expect(orders(room)).not.toContain("pause");
    // Escape asks, because it is the whole room that is left.
    key("Escape");
    await wait(100);
    expect(sheet()).toHaveAccessibleName("¿Cerrar la sala?");
    expect(button("Quedarme")).toHaveFocus();
    key("Escape");
    await wait(100);
    expect(noSheet()).toBe(true);
    key("Escape");
    await wait(100);
    fireEvent.click(within(sheet()).getByRole("button", { name: "Cerrar la sala" }));
    await wait(100);
    expect(room.be.snapshot().rooms.room).toBeNull();
    expect(screen.getByRole("navigation", { name: "Secciones" })).toBeVisible();
  });
});

describe("whoever comes in later", () => {
  const HAD = { points: 5200, hits: 4, best: null, last: null, record: false };
  const time = () => screen.getByRole("banner").querySelector("h1 + p")!.textContent;
  const said = () => within(stage()).getAllByRole("status")[0].textContent;
  /** the stars and the lines in a row, that are drawn */
  const feats = () =>
    within(screen.getByRole("banner"))
      .queryAllByRole("img")
      .map((one) => one.getAttribute("aria-label"));
  const turnOf = (who: number, name: string, more: Partial<RoomTurn> = {}): RoomTurn => ({
    ...{ turn: 10 + who, who, name, character: null, state: "next", score: null },
    ...more,
  });
  /** Luis is let into the room of Ana, where Sam is too, and this is the first table that comes. */
  async function late(turns: RoomTurn[], before = (_: InRoom["be"]["rooms"]) => {}) {
    const room = await enterRoom({ host: false });
    await room.others((rooms) => rooms.hostSong("Taller Kirie - Noche de papel"));
    await wait(500);
    await room.others((rooms) => [before(rooms), rooms.finds({ turns, playing: true })]);
    await wait(300);
    return room;
  }
  const goesOn = async (room: InRoom, who: string) => {
    await room.others((rooms) => [rooms.begin(), rooms.setStuck(true)]);
    await wait(500);
    expect(phase()).toBe("coming");
    expect(said()).toBe(`Canta ${who}`);
    expect(screen.queryByText(`${who} está por empezar`)).toBeNull();
    expect(time()).toBe("1:02");
    await room.others((rooms) => rooms.setStuck(false));
    await wait(1500);
    expect(phase()).toBe("playing");
    expect(time()).toMatch(/^0:0\d de 1:02$/);
  };

  it("knows that whoever has the turn lost the connection while they sang", async () => {
    const turns = [turnOf(2, "Sam", { score: HAD }), turnOf(1, "Luis")];
    const room = await late(turns, (rooms) => rooms.loses(2));
    expect(sheet()).toHaveAccessibleName("Sam perdió la conexión");
    expect(sheet()).toHaveTextContent("Tiene 2:00 para volver a su turno.");
    // What they had is told, and not where their song is nor how many lines in a row went well.
    expect([points(), time()]).toEqual([5200, "1:02"]);
    expect(feats()).toEqual(["2 de 5 estrellas"]);
    await room.others((rooms) => rooms.returns(2));
    expect(sheet()).toHaveAccessibleName("Le toca a Sam");
    expect(sheet()).toHaveTextContent("Sam ya volvió. La canción sigue cuando quiera.");
    expect(sheet()).not.toHaveTextContent("Empezar");
    expect([points(), time()]).toEqual([5200, "1:02"]);
    await goesOn(room, "Sam");
  });

  it("says nothing that may not be true of who opened the room, whose points are not told", async () => {
    const room = await late([turnOf(0, "Ana"), turnOf(1, "Luis")]);
    expect(sheet()).toHaveAccessibleName("Le toca a Ana");
    expect(sheet()).toHaveTextContent("En cuanto Ana cante, se oye aquí.");
    expect(sheet()).not.toHaveTextContent(/Empieza|volvió/);
    expect(time()).toBe("1:02");
    expect(screen.getByTestId("sing-points")).toBeEmptyDOMElement();
    expect(feats()).toEqual([]);
    await goesOn(room, "Ana");
    expect(screen.getByTestId("sing-points")).not.toBeEmptyDOMElement();
    expect(feats()).toHaveLength(2);
  });

  it("does not know where the song is of somebody who sings already", async () => {
    const room = await late([turnOf(2, "Sam", { state: "singing" }), turnOf(1, "Luis")]);
    expect(phase()).toBe("coming");
    expect([said(), time()]).toEqual(["Canta Sam", "1:02"]);
    // The one after them begins in front of everybody.
    await room.others((rooms) => rooms.passes());
    expect(time()).toBe("0:00 de 1:02");
  });

  it("knows that a turn that they saw come is going to begin", async () => {
    const turns = [turnOf(2, "Sam"), turnOf(0, "Ana"), turnOf(1, "Luis")];
    const room = await late(turns);
    expect(sheet()).toHaveTextContent("Empieza en cuanto Sam pulse Empezar.");
    expect([points(), time()]).toEqual([0, "0:00 de 1:02"]);
    await room.others((rooms) => rooms.passes());
    expect(sheet()).toHaveTextContent("Empieza en cuanto Ana pulse Empezar.");
    expect([points(), time()]).toEqual([0, "0:00 de 1:02"]);
  });

  it("begins the own turn from the start, also when the others had heard something of it", async () => {
    await late([turnOf(1, "Luis", { score: HAD }), turnOf(2, "Sam")]);
    expect(sheet()).toHaveAccessibleName("Te toca");
    expect([points(), time()]).toEqual([0, "0:00 de 1:02"]);
  });
});

describe("when the lyrics come", () => {
  const lag = () => screen.getByTestId("sing-lag").textContent;
  /** the line that is painted, and how far its first word is */
  const painted = () => {
    const word = screen.getByTestId("sing-line").firstElementChild as HTMLElement;
    return [word.textContent, Number(word.style.getPropertyValue("--done"))];
  };

  it("is set by who sings, and the space bar still stops the song", async () => {
    await myTurn();
    expect(screen.queryByTestId("sing-lag")).toBeNull();
    press("Empezar");
    await wait(OPENS);
    expect(lag()).toBe("A tiempo");
    // As a click of the mouse does, which takes the focus unless it is told not to.
    expect(fireEvent.mouseDown(button("Atrasar la letra"))).toBe(false);
    press("Atrasar la letra");
    press("Atrasar la letra");
    expect(lag()).toBe("0,10 s después");
    key(" ");
    await wait(100);
    expect(phase()).toBe("paused");
    // It would be under what is said over the song.
    expect(screen.queryByTestId("sing-lag")).toBeNull();
  });

  it("is set by who hears, moves the lyrics, and is remembered", async () => {
    const { others } = await theirTurn();
    await others((rooms) => rooms.begin());
    await wait(4000);
    for (let i = 0; i < 20 && painted()[1] === 0; i++) await wait(100);
    const [word, done] = painted();
    expect(done).toBeGreaterThan(0);
    for (let i = 0; i < 20; i++) press("Atrasar la letra");
    expect(lag()).toBe("1,00 s después");
    expect(button("Atrasar la letra")).toBeDisabled();
    await wait(50);
    expect(painted()).toEqual([word, 0]);
    expect(lagOf(useSinging.getState())).toBe(1000);
  });
});

describe("without connection", () => {
  /** Ana sings, and has some points. */
  async function singing() {
    const room = await myTurn();
    press("Empezar");
    await wait(OPENS + 12_000);
    expect(points()).toBeGreaterThan(0);
    return room;
  }

  /** The program takes half a second to open. */
  function opensSlowly() {
    const { roomSing } = api;
    vi.spyOn(api, "roomSing").mockImplementationOnce(async (how) => {
      await new Promise((opens) => setTimeout(opens, 500));
      return roomSing(how);
    });
  }

  it("says to who sings that they may not be heard, for as long as it lasts", async () => {
    const room = await singing();
    const says = (text: string) => screen.queryByText(text, { ignore: "[role=status]" });
    expect(says("Te oyen")).toBeVisible();
    await room.others((rooms) => rooms.setUnheard(true));
    expect(says("Quizá no te oyen")).toBeVisible();
    expect(says("Te oyen")).toBeNull();
    expect(within(stage()).getAllByRole("status")[2]).toHaveTextContent("Quizá no te oyen");
    expect(phase()).toBe("playing");
    // Whoever did not want to be heard already knows.
    press("Que no me oigan");
    await wait(100);
    expect(says("No te oyen")).toBeVisible();
    press("Que no me oigan");
    await room.others((rooms) => rooms.setUnheard(false));
    expect(says("Te oyen")).toBeVisible();
    expect(within(stage()).getAllByRole("status")[2]).toBeEmptyDOMElement();
  });

  it("does not say that somebody hears while nobody else is there", async () => {
    const room = await singing();
    const says = (text: string) => screen.queryByText(text, { ignore: "[role=status]" });
    await room.others((rooms) => rooms.loses(1));
    expect(says("Te oyen")).toBeVisible();
    await room.others((rooms) => rooms.loses(2));
    expect(says("Nadie te oye")).toBeVisible();
    expect(says("Te oyen")).toBeNull();
    expect(within(stage()).getAllByRole("status")[2]).toHaveTextContent("Nadie te oye");
    expect(phase()).toBe("playing");
    // It is known for sure, whatever the server answers.
    await room.others((rooms) => rooms.setUnheard(true));
    expect(says("Nadie te oye")).toBeVisible();
    await room.others((rooms) => [rooms.setUnheard(false), rooms.returns(2)]);
    expect(says("Te oyen")).toBeVisible();
    expect(within(stage()).getAllByRole("status")[2]).toBeEmptyDOMElement();
  });

  it("goes on with the own turn where it was, with its points", async () => {
    const room = await singing();
    const before = points();
    const { turn } = turns(room)[0];
    await room.others((rooms) => rooms.lose());
    expect(screen.queryByTestId("room-stage")).toBeNull();
    await wait(5000);
    await room.others((rooms) => rooms.recover());
    expect(turns(room)[0]).toMatchObject({ turn, state: "next" });
    expect(phase()).toBe("paused");
    expect(sheet()).toHaveAccessibleName("En pausa");
    expect(sheet()).toHaveAccessibleDescription(
      "Se cortó tu conexión. Sigues donde ibas, con tus puntos.",
    );
    expect(button("Seguir")).toHaveFocus();
    expect(points()).toBe(before);
    expect(screen.getByRole("banner")).toHaveTextContent(/0:1\d de/);
    expect(screen.queryByTestId("mic-level")).toBeNull();
    await wait(1000);
    expect(room.asked("room_sing")).toHaveLength(1);

    opensSlowly();
    press("Seguir");
    await wait(1900);
    expect(phase()).toBe("opening");
    expect(points()).toBe(before);
    await wait(1000);
    expect(phase()).toBe("playing");
    expect(room.asked("room_sing")).toHaveLength(2);
    expect(room.be.snapshot().karaoke.sing).toMatchObject({ microphone: true });
    // What stops it from now on is told as always.
    key("Escape");
    await wait(100);
    expect(sheet()).toHaveAccessibleDescription("Los demás te esperan.");
  });

  it("keeps the points of a turn for that one only", async () => {
    const room = await singing();
    key("Escape");
    await wait(100);
    press("Dejar mi turno");
    await wait(100);
    await room.others((rooms) => [rooms.begin(), rooms.finish(), rooms.begin(), rooms.finish()]);
    await wait(100);
    press("Otra vez");
    await wait(300);
    opensSlowly();
    press("Empezar");
    await wait(200);
    expect(phase()).toBe("opening");
    expect(points()).toBe(0);
  });

  /** Without connection, somebody goes to another song and comes back when there is. */
  async function meanwhile(room: InRoom, song: RegExp, does: () => void) {
    await room.others((rooms) => rooms.lose());
    press("Karaoke");
    fireEvent.click(screen.getByRole("button", { name: song }));
    await wait(1000);
    does();
    await wait(1000);
    press("Karaoke");
    await room.others((rooms) => rooms.recover());
    press("Volver a la sala");
    await wait(100);
  }

  it("goes on where it was although a microphone was tried meanwhile", async () => {
    const room = await singing();
    const before = points();
    await meanwhile(room, /^Lado B/, () => {
      // It is open to look at it before a song.
      expect(screen.getByTestId("mic-level")).toBeVisible();
    });
    expect(sheet()).toHaveAccessibleName("En pausa");
    press("Seguir");
    await wait(OPENS);
    expect(phase()).toBe("playing");
    expect(points()).toBeGreaterThanOrEqual(before);
    expect(room.be.snapshot().karaoke.sing!.ms).toBeGreaterThan(12_000);
  });

  it("goes on without the noise, or with it, as it began", async () => {
    const room = await singing();
    const asked = () =>
      room.asked("room_sing").map((one) => (one.request as RoomSingRequest).clean);
    const clean = () => room.be.snapshot().karaoke.clean;
    await meanwhile(room, /^Lado B/, () =>
      fireEvent.click(screen.getByRole("switch", { name: /^Reducir ruido/ })),
    );
    press("Seguir");
    await wait(OPENS);
    expect(phase()).toBe("playing");
    expect(clean()).toBe(true);
    // The next turn is as it was chosen last.
    key("Escape");
    await wait(100);
    press("Dejar mi turno");
    await wait(100);
    await room.others((rooms) => [rooms.begin(), rooms.finish(), rooms.begin(), rooms.finish()]);
    await wait(100);
    press("Otra vez");
    await wait(300);
    press("Empezar");
    await wait(OPENS);
    expect(phase()).toBe("playing");
    expect(clean()).toBe(false);
    expect([asked()[0], asked().slice(-1)[0]]).toEqual([true, false]);
  });

  it("begins the own turn again if another song was opened meanwhile", async () => {
    const room = await singing();
    await meanwhile(room, /^Dos Manos/, () => press("Escuchar la línea 2"));
    expect(phase()).toBe("next");
    expect(sheet()).toHaveAccessibleName("Te toca");
    press("Empezar");
    await wait(OPENS);
    expect(room.be.snapshot().karaoke.sing!.ms).toBeLessThan(3000);
  });

  it("goes back to the wings, and to the song when it is back", async () => {
    const room = await theirTurn();
    await room.others((rooms) => rooms.begin());
    await wait(5000);
    await room.others((rooms) => rooms.lose());
    expect(screen.queryByTestId("room-stage")).toBeNull();
    expect(screen.getByRole("navigation", { name: "Secciones" })).toBeVisible();
    expect(screen.getByText("Volviendo a entrar…")).toBeVisible();
    await room.others((rooms) => rooms.recover());
    expect(stage()).toBeVisible();
  });
});

describe("when the server loses the room", () => {
  it("waits for those who still have to sing, who do it from the start", async () => {
    const goes = vi.spyOn(Show.prototype, "go");
    const { others } = await theirTurn();
    const said = () =>
      within(stage())
        .getAllByRole("status")
        .map((one) => one.textContent);
    const time = () => screen.getByRole("banner").querySelector("h1 + p")!.textContent;
    await others((rooms) => rooms.begin());
    await wait(13_000);
    expect(points()).toBeGreaterThan(0);
    await others((rooms) => rooms.forgets());
    expect(sheet()).toHaveAccessibleName("Luis perdió la conexión");
    expect(sheet()).toHaveTextContent("Tiene 2:00 para volver a su turno.");
    expect(queue()).toEqual(["Túpasó", "Luis2:00", "Samespera"]);
    expect([points(), time()]).toEqual([0, "0:00 de 1:02"]);
    expect(said()).toEqual(["Luis perdió la conexión", "", ""]);
    expect(goes).toHaveBeenLastCalledWith({ at: "closed", who: 1, gone: true });

    // To come back they call at the door, as anybody.
    await wait(10_000);
    await others((rooms) => rooms.knock(ROOM_PEOPLE[1]));
    expect(said()).toEqual(["Luis perdió la conexión", "Luis quiere entrar", ""]);
    press("Dejar entrar a Luis");
    await wait(300);
    expect(sheet()).toHaveAccessibleName("Le toca a Luis");
    expect(sheet()).toHaveTextContent("Empieza en cuanto Luis pulse Empezar.");
    expect(said()).toEqual(["Le toca a Luis", "", ""]);
    expect(queue()).toEqual(["Túpasó", "Luisahora", "Samespera"]);

    // And the turn of who did not is skipped as any other.
    await others((rooms) => [rooms.begin(), rooms.finish()]);
    expect(sheet()).toHaveAccessibleName("Sam perdió la conexión");
    expect(sheet()).toHaveTextContent("Tiene 1:50 para volver a su turno.");
    press("Seguir con los resultados");
    await wait(100);
    expect(phase()).toBe("results");
  });

  it("leads back to the door, with a way out, and in again", async () => {
    const { others } = await enterRoom({ host: false });
    await others((rooms) => rooms.hostSong("Taller Kirie - Noche de papel"));
    await wait(500);
    await others((rooms) => [rooms.copy(2, { kind: "ready" }), rooms.hostTurns([0, 1, 2])]);
    await others((rooms) => [rooms.hostStart(), rooms.begin()]);
    await wait(2000);
    expect(phase()).toBe("playing");

    await others((rooms) => rooms.forgets());
    expect(screen.queryByTestId("room-stage")).toBeNull();
    expect(screen.getByRole("heading", { level: 2, name: "Tocando la puerta" })).toBeVisible();
    expect(screen.getByRole("status")).toHaveTextContent(
      "Se perdió la conexión con la sala. Ana tiene que dejarte entrar otra vez.",
    );
    expect(button("Cancelar")).toBeEnabled();
    // From the songs too.
    press("Karaoke");
    expect(screen.getByRole("heading", { name: "Sigues tocando la puerta" })).toBeVisible();
    press("Volver a la sala");
    expect(button("Cancelar")).toBeEnabled();
    await others((rooms) => rooms.letIn());
    expect(screen.getByTestId("room")).toBeVisible();
    expect(screen.queryByText("Tocando la puerta")).toBeNull();
  });
});

describe("somebody at the door", () => {
  it("is told to who sings, in the place of the turns, and the space bar still stops the song", async () => {
    const room = await myTurn();
    press("Empezar");
    await wait(OPENS);
    await room.others((rooms) => [
      rooms.knock({ name: "Eva", character: null, sings: ["perfect"] }),
      rooms.knock(),
    ]);
    const caller = within(stage()).getByTestId("room-caller");
    expect(caller).toHaveTextContent("Eva quiere entrar");
    expect(within(stage()).getAllByRole("status")[1]).toHaveTextContent("Eva quiere entrar");
    const theTurns = () => screen.queryByRole("list", { name: "Turnos" });
    expect(theTurns()).toBeNull();
    act(() => button("Dejar entrar a Eva").focus());
    press("Dejar entrar a Eva");
    await wait(300);
    expect(room.people().map((one) => one.name)).toContain("Eva");
    // The next one who calls, with the keyboard back in the song.
    expect(caller).toHaveTextContent("Noa quiere entrar");
    expect(stage()).toHaveFocus();
    expect(phase()).toBe("playing");
    press("No dejar entrar a Noa");
    await wait(300);
    expect(room.people().map((one) => one.name)).not.toContain("Noa");
    expect(screen.queryByTestId("room-caller")).toBeNull();
    expect(theTurns()).toBeVisible();
    key(" ");
    await wait();
    expect(phase()).toBe("paused");
  });
});

it("who was refused during a song is remembered when it is over", async () => {
  const { others } = await theirTurn(1);
  await others((rooms) => rooms.knock());
  press(/^No dejar entrar a/);
  await wait();
  await others((rooms) => [rooms.begin(), rooms.finish()]);
  await wait(100);
  key("Escape");
  await wait();
  expect(button("Cambiar invitación")).toBeVisible();
});

describe("the results", () => {
  /** Luis and Sam sing at once; Ana does not. */
  async function results(guests = 2) {
    const room = await theirTurn(guests);
    for (let i = 0; i < guests; i++) {
      await room.others((rooms) => [rooms.begin(), rooms.finish()]);
      await wait(100);
    }
    return room;
  }
  const rows = () =>
    within(sheet())
      .getAllByRole("listitem")
      .map((one) => one.textContent?.replace(/\s/g, ""));

  it("are of who sang, from the best one", async () => {
    await results();
    expect(phase()).toBe("results");
    expect(sheet()).toHaveAccessibleName("Resultados");
    expect(sheet()).toHaveAccessibleDescription(/Gana Luis, por [\d\s]+ puntos/);
    expect(rows()).toHaveLength(2);
    expect(rows()[0]).toMatch(/^1Luis/);
    expect(rows()[1]).toMatch(/^2Sam/);
    expect(button("Otra canción")).toHaveFocus();
  });

  it("give the same place to those who are even, and nobody wins", async () => {
    const goes = vi.spyOn(Show.prototype, "go");
    const room = await enterRoom();
    const who = [
      ["Eva", "good"],
      ["Luis", "perfect"],
      ["Sam", "perfect"],
    ] as const;
    await room.others((rooms) =>
      who.map(([name, sings]) => rooms.enter({ name, character: null, sings: [sings] })),
    );
    await withSong(room);
    press("Empezar");
    await wait(300);
    press("Paso esta vez");
    await wait(100);
    for (const _ of who) {
      await room.others((rooms) => [rooms.begin(), rooms.finish()]);
      await wait(100);
    }
    expect(rows()[0]).toMatch(/^1Luis/);
    expect(rows()[1]).toMatch(/^1Sam/);
    expect(rows()[2]).toMatch(/^3Eva/);
    expect(sheet()).toHaveAccessibleDescription(/^Hay empate 1\s?Luis.* 1\s?Sam.* 3\s?Eva/);
    // Nor over the stage, nor on it.
    expect(screen.getByRole("banner")).toHaveTextContent(/^Luis y Sam/);
    expect(goes).toHaveBeenLastCalledWith({ at: "results", first: [2, 3], record: false });
  });

  it("offer no next song, whatever album is chosen in Karaoke", async () => {
    await results();
    const { songs, setAlbum } = useKaraoke.getState();
    const albums = [7];
    act(() => {
      useKaraoke.setState({ songs: songs!.map((song) => ({ ...song, albums })) });
      setAlbum(7);
    });
    const answers = within(sheet()).getAllByRole("button");
    expect(answers.map((one) => one.textContent)).toEqual([
      "Otra canción",
      "Otra vez",
      "Volver a la sala",
    ]);
  });

  it("go away to choose another song", async () => {
    await results();
    press("Otra canción");
    await wait(300);
    expect(screen.queryByTestId("room-stage")).toBeNull();
    expect(screen.getByRole("dialog", { name: "Elegir la canción" })).toBeVisible();
  });

  it("begin again, and go back to the room with Escape", async () => {
    const { asked } = await results();
    press("Otra vez");
    await wait(300);
    expect(asked("room_start")).toHaveLength(2);
    expect(sheet()).toHaveAccessibleName("Te toca");
    press("Paso esta vez");
    await wait(100);
    await act(() => api.roomStop());
    // Nobody sang: there is nothing to tell.
    expect(screen.getByTestId("room")).toBeVisible();
  });

  it("stay for a guest until they have seen them", async () => {
    const room = await enterRoom({ host: false });
    await room.others((rooms) => rooms.hostSong("Taller Kirie - Noche de papel"));
    await wait(500);
    await room.others((rooms) => rooms.copy(2, { kind: "ready" }));
    await room.others((rooms) => [rooms.hostTurns([0, 2]), rooms.hostStart()]);
    expect(none("Saltar su turno")).toBe(true);
    for (let i = 0; i < 2; i++) {
      await room.others((rooms) => [rooms.begin(), rooms.finish()]);
      await wait(100);
    }
    expect(sheet()).toHaveTextContent("Ana elige la que sigue.");
    expect(none("Otra canción")).toBe(true);
    // The host is already making another plan.
    await room.others((rooms) => rooms.hostTurns([2, 0]));
    expect(phase()).toBe("results");
    key("Escape");
    await wait(100);
    expect(screen.getByTestId("room")).toBeVisible();
  });

  it("show who left as they were", async () => {
    const room = await enterRoom();
    const beto = ROOM_PEOPLE.find((one) => one.name === "Beto")!;
    await room.others((rooms) => rooms.enter(beto));
    await withSong(room);
    press("Empezar");
    await wait(300);
    press("Paso esta vez");
    await wait(100);
    await room.others((rooms) => [rooms.begin(), rooms.finish(), rooms.leave(1)]);
    await wait(100);
    expect(rows()[0]).toMatch(/^1Beto/);
    // Without a character, they would have another of the ones of ymd.
    const face = within(sheet()).getByTestId("face");
    expect(face).toHaveAttribute("data-character", beto.character!.id);
    expect(performerOf({ ...beto, character: null }, []).id).not.toBe(beto.character!.id);
  });

  it("have a list that can be reached when they are many", async () => {
    await results(6);
    expect(rows()).toHaveLength(6);
    expect(within(sheet()).getByRole("list")).toHaveAttribute("tabindex", "0");
    expect(queue()).toHaveLength(7);
  });
});

it("does not take the window of another section", async () => {
  await myTurn();
  act(() => useNav.getState().navigate("catalog"));
  await wait(100);
  expect(screen.getByRole("navigation", { name: "Secciones" })).toBeVisible();
  act(() => useNav.getState().openOnline("room"));
  await wait(100);
  expect(sheet()).toHaveAccessibleName("Te toca");
});
