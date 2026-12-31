import { act, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { calls, renderApp } from "../../../../../app/__tests__/harness";
import { INVITATION, ROOM_PEOPLE } from "../../../../../ipc/mock/rooms";
import type { RoomOut } from "../../../../../ipc/types";
import { useNav } from "../../../../../store/nav";
import { useRooms } from "../../../../../store/rooms";

const menu = () => screen.queryByRole("button", { name: "Cantar en línea" });
const strip = () => within(screen.getByRole("region", { name: "La sala" }));

async function start() {
  return renderApp({ karaoke: "songs", route: "karaoke", rooms: { server: "ready" } });
}
/** With a room of this computer that goes on while they look at the songs. */
async function open() {
  const app = await start();
  act(() => void useRooms.getState().open({ name: "Ana", character: null }));
  await app.tick(1000);
  return { ...app, room: app.be.rooms };
}

describe("Cantar en línea", () => {
  it("is a menu with what each one is for", async () => {
    const { be, user } = await start();
    await user.click(menu()!);
    expect(screen.getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Crear sala Tus amigos entran con una invitación.",
      "Entrar a una sala Con la invitación que te mandaron.",
      "Mi servidor de salas Actualizarlo o quitarlo.",
    ]);
    // Looking at what there is connects to nothing.
    const asked = new Set(be.calls.map((call) => call.cmd).filter((cmd) => /^room/.test(cmd)));
    expect([...asked].sort()).toEqual(["room", "room_server"]);
  });

  it("is also there without songs", async () => {
    const { be, tick } = await renderApp({ route: "karaoke" });
    act(() => void be.invoke("deps_install", { id: "karaoke" }));
    await tick(60_000);
    expect(screen.getByText("Todavía no hay canciones")).toBeVisible();
    expect(menu()).toBeVisible();
  });
});

describe("the strip of the room", () => {
  it("takes the place of the menu, and goes back to the room", async () => {
    const { user, room } = await open();
    expect(menu()).toBeNull();
    expect(strip().getByRole("heading", { name: "Tu sala sigue abierta" })).toBeVisible();
    act(() => void room.enter(ROOM_PEOPLE[1]));
    expect(
      strip()
        .getAllByRole("listitem")
        .map((face) => face.textContent),
    ).toEqual(["Ana", "Luis"]);
    await user.click(strip().getByRole("button", { name: "Volver a la sala" }));
    expect(screen.getByTestId("room")).toBeInTheDocument();
    act(() => useNav.getState().navigate("karaoke"));
    await act(() => useRooms.getState().leave());
    expect(menu()).toBeVisible();
    expect(screen.queryByRole("region", { name: "La sala" })).toBeNull();
  });

  it("says first what waits for them", async () => {
    const { be, room, tick } = await open();
    const news = () => strip().getByRole("status").textContent;
    expect(news()).toBe("Falta elegir la canción.");
    let [luis, sam, noa] = [0, 0, 0];
    act(() => {
      luis = room.enter(ROOM_PEOPLE[1]);
      sam = room.enter(ROOM_PEOPLE[2]);
    });
    const song = be.snapshot().karaoke.songs.find((one) => one.title.endsWith("Noche de papel"))!;
    await act(() => be.invoke("room_song", { itemId: song.itemId }));
    await tick(500);
    expect(news()).toBe("Taller Kirie - Noche de papel: faltan Luis, Sam.");
    act(() => room.copy(luis, { kind: "ready" }));
    expect(news()).toBe("Taller Kirie - Noche de papel: falta Sam.");
    act(() => room.copy(sam, { kind: "ready" }));
    expect(news()).toBe("Taller Kirie - Noche de papel: ya la tiene todo el grupo.");
    await act(() => be.invoke("room_turns", { who: [luis], difficulty: "easy" }));
    await act(() => be.invoke("room_start", {}));
    act(() => room.begin());
    expect(news()).toBe("Ahora canta Luis.");
    act(() => void (noa = room.knock(ROOM_PEOPLE[3])));
    expect(news()).toBe("Noa toca la puerta.");
    act(() => void room.knock(ROOM_PEOPLE[4]));
    expect(news()).toBe("Noa, Eva tocan la puerta.");
    act(() => room.unknock(noa));
    act(() => room.lose());
    expect(news()).toBe("Se perdió la conexión. ymd está volviendo a entrar.");
    act(() => room.out("lost"));
    expect(strip().getByRole("heading")).toHaveTextContent("No se pudo volver a la sala");
    expect(news()).toMatch(/^Pasaron 2 minutos sin conexión y la sala se cerró\./);
    expect(calls(be, "room_leave")).toHaveLength(0);
  });

  it("says that it is their turn before anything else, also after a cut", async () => {
    const { be, room, tick, user } = await open();
    const news = () => strip().getByRole("status").textContent;
    let luis = 0;
    act(() => void (luis = room.enter(ROOM_PEOPLE[1])));
    const song = be.snapshot().karaoke.songs.find((one) => one.title.endsWith("Noche de papel"))!;
    await act(() => be.invoke("room_song", { itemId: song.itemId }));
    await tick(500);
    act(() => room.copy(luis, { kind: "ready" }));
    await act(() => be.invoke("room_turns", { who: [0, luis], difficulty: "easy" }));
    expect(news()).toBe("Taller Kirie - Noche de papel: ya la tiene todo el grupo.");
    await act(() => be.invoke("room_start", {}));
    expect(news()).toBe("Te toca cantar.");
    act(() => void room.knock(ROOM_PEOPLE[3]));
    expect(news()).toBe("Te toca cantar.");
    act(() => room.lose());
    expect(news()).toBe("Se perdió la conexión. ymd está volviendo a entrar.");
    act(() => room.recover());
    expect(news()).toBe("Te toca cantar.");
    await user.click(strip().getByRole("button", { name: "Volver a la sala" }));
    expect(screen.getByTestId("room-stage")).toHaveAttribute("data-phase", "next");
    act(() => useNav.getState().navigate("karaoke"));
    await act(() => be.invoke("room_pass", {}));
    act(() => room.begin());
    expect(news()).toBe("Ahora canta Luis.");
  });

  it.each<[RoomOut, string, string]>([
    [
      "put_out",
      "Ya no estás en la sala",
      "Ana te sacó. Para volver hace falta una invitación nueva.",
    ],
    ["replaced", "Entraste desde otra computadora", "La sala sigue allá. Aquí ya no estás dentro."],
    ["refused", "No te dejaron entrar", "Escríbele a quien te invitó, y vuelve a tocar."],
    ["limit", "Se acabó lo gratis de hoy", "Vuelve para ver cómo quedó."],
  ])("says why it is over: %s", async (why, title, body) => {
    const { be, tick, user } = await start();
    act(() => void useRooms.getState().join(INVITATION, { name: "Luis", character: null }));
    await tick(1000);
    act(() => be.rooms.letIn());
    act(() => be.rooms.out(why));
    expect(strip().getByRole("heading")).toHaveTextContent(title);
    expect(strip().getByRole("status")).toHaveTextContent(body);
    await user.click(strip().getByRole("button", { name: "Ver" }));
    expect(screen.queryByRole("region", { name: "La sala" })).toBeNull();
    expect(screen.getAllByRole("heading", { name: title }).length).toBe(1);
  });
});
