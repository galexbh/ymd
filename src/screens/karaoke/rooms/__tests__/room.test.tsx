// The wings of a room in the running app: what each one sees while nobody sings, and what they do.
import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { api } from "../../../../ipc/commands";
import type { SoundCheckRequest } from "../../../../ipc/types";
import { useDeps } from "../../../../store/deps";
import { useNav } from "../../../../store/nav";
import { useRooms } from "../../../../store/rooms";
import { useSinging } from "../../../../store/singing";
import { button, enterRoom, none, press, readyRoom, wait, withSong, type InRoom } from "./inRoom";

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  localStorage.clear();
});

const desk = () => screen.getByRole("region", { name: "Lo que sigue" });
/** What a screen reader says of the card. */
const aloud = () => within(desk()).getAllByRole("status")[0].textContent;
const line = () =>
  within(screen.getByRole("list", { name: "En la sala, en el orden en que cantan" }))
    .getAllByRole("listitem")
    .map((one) => one.textContent);
const names = () => line().map((text) => /[A-Z][a-z]+/.exec(text ?? "")![0]);
/** The one that stands out. */
const main = () =>
  screen
    .getAllByRole("button")
    .filter((one) => /primary/.test(one.className))
    .map((one) => one.textContent);
const menuOf = (name: string) => {
  press(new RegExp(`^\\d? ?${name} `));
  return screen.getByRole("menu", { name: `Qué hacer con ${name}` });
};
const choose = (name: string, action: RegExp) =>
  fireEvent.click(within(menuOf(name)).getByRole("menuitem", { name: action }));

describe("the room of who opened it", () => {
  it("begins with the invitation, and copies it", async () => {
    const { be } = await enterRoom();
    const write = vi.spyOn(navigator.clipboard, "writeText");
    expect(screen.getByRole("heading", { level: 1, name: "Tu sala" })).toBeVisible();
    expect(screen.getByText("Quedan 4 h")).toBeVisible();
    expect(main()).toEqual(["Copiar invitación"]);
    expect(desk()).toHaveTextContent("Quien entre con tu invitación aparece en la fila.");
    press("Copiar invitación");
    await wait();
    expect(write).toHaveBeenCalledWith(be.snapshot().rooms.room!.invitation);
    expect(screen.getByText("Copiada. Pégala en su chat.")).toBeVisible();
    await wait(6100);
    expect(screen.getByText("Invita a tus amigos")).toBeVisible();
  });

  it("asks before letting somebody in, one at a time", async () => {
    const { others, asked } = await enterRoom();
    await others((rooms) => [rooms.knock(), rooms.knock()]);
    expect(screen.getByText("Luis quiere entrar")).toBeVisible();
    expect(main()).toEqual(["Dejar entrar"]);
    press("Dejar entrar a Luis");
    await wait(300);
    expect(names()).toEqual(["Ana", "Luis"]);
    // The next one is there, and so is the keyboard.
    expect(screen.getByText("Sam quiere entrar")).toBeVisible();
    expect(button("No dejar entrar a Sam")).toHaveFocus();
    press("No dejar entrar a Sam");
    await wait(300);
    expect(names()).toEqual(["Ana", "Luis"]);
    expect(asked("room_refuse")).toEqual([{ call: 2 }]);
    expect(button("Copiar invitación")).toHaveFocus();
  });

  describe("with somebody who does not stop calling", () => {
    const CHANGE = "Cambiar invitación";
    const invitation = ({ be }: InRoom) => be.snapshot().rooms.room!.invitation;
    async function pestered() {
      const room = await readyRoom(1);
      await room.others((rooms) => rooms.knock());
      expect(none(CHANGE)).toBe(true);
      press("No dejar entrar a Sam");
      await wait();
      return room;
    }

    it("changes the invitation, nobody leaves, and the new one is what comes next", async () => {
      const room = await pestered();
      const { others, asked, people } = room;
      const write = vi.spyOn(navigator.clipboard, "writeText");
      const before = invitation(room);
      expect(button(CHANGE)).toHaveAccessibleDescription(
        "Con otra invitación, la de antes deja de servir. Nadie sale de la sala.",
      );
      expect(main()).toEqual(["Empezar"]);
      // They call again, and with them there the way out is still at hand.
      await others((rooms) => rooms.knock());
      expect(main()).toEqual(["Dejar entrar"]);
      button(CHANGE).focus();
      press(CHANGE);
      await wait();
      expect(asked("room_renew")).toHaveLength(1);
      expect(invitation(room)).not.toBe(before);
      expect(people()).toHaveLength(2);
      expect(none(/^Dejar entrar/)).toBe(true);
      expect(none(CHANGE)).toBe(true);
      expect(screen.getByText("La invitación es nueva.")).toHaveRole("status");
      expect(button("Copiar invitación")).toHaveFocus();
      expect(main()).toEqual(["Copiar invitación"]);
      // Going somewhere else does not make it less necessary.
      act(() => useNav.getState().navigate("catalog"));
      await wait();
      act(() => useNav.getState().openOnline("room"));
      await wait();
      expect(main()).toEqual(["Copiar invitación"]);
      press("Copiar invitación");
      await wait();
      expect(write).toHaveBeenLastCalledWith(invitation(room));
      expect(main()).toEqual(["Empezar"]);
      await wait(6100);
      expect(screen.getByText("¿Falta alguien?")).toBeVisible();
    });

    it("still asks for it if it could not be copied", async () => {
      await pestered();
      vi.spyOn(navigator.clipboard, "writeText").mockRejectedValue(new Error("busy"));
      press(CHANGE);
      await wait();
      press("Copiar invitación");
      await wait();
      expect(screen.getByText("No se pudo copiar. Prueba otra vez.")).toBeVisible();
      expect(main()).toEqual(["Copiar invitación"]);
    });

    it("can be changed too when nobody else gets to the door", async () => {
      const { others } = await readyRoom(1);
      await others((rooms) => [rooms.knock(), rooms.knock(), rooms.knock()]);
      expect(none(CHANGE)).toBe(true);
      await others((rooms) => rooms.knock());
      expect(button(CHANGE)).toBeEnabled();
    });

    it("is of no use once somebody was put out, because it changed already", async () => {
      await pestered();
      choose("Luis", /^Sacar de la sala/);
      await wait();
      expect(none(CHANGE)).toBe(true);
    });

    it("says why it could not be changed, and it is still there", async () => {
      const room = await pestered();
      const before = invitation(room);
      vi.spyOn(api, "renewRoom").mockRejectedValue({ code: "network", detail: "" });
      press(CHANGE);
      await wait();
      expect(screen.getByText("Se perdió la conexión")).toBeVisible();
      expect(invitation(room)).toBe(before);
      expect(button(CHANGE)).toBeEnabled();
      expect(main()).toEqual(["Empezar"]);
    });
  });

  describe("when something can't be done", () => {
    const UNKNOWN = { code: "unknown", detail: "nobody answered" };
    const told = () => screen.queryAllByText("No se pudo").length;

    it("says so without speaking of downloads, once, and it goes away", async () => {
      const { others } = await readyRoom();
      await others((rooms) => rooms.setOrdersFail("unknown"));
      for (let i = 0; i < 2; i++) {
        press("Empezar");
        await wait();
      }
      expect(told()).toBe(1);
      expect(screen.getByText("Prueba otra vez en un momento.")).toBeVisible();
      expect(screen.queryByText(/descarga/)).toBeNull();
      // Above, and not over the button that is pressed again.
      const region = screen.getByText("No se pudo").closest("[aria-live]");
      expect(region).toHaveAttribute("data-high");
      expect(button("Empezar")).toBeEnabled();
      await wait(8100);
      expect(told()).toBe(0);
      act(() => useNav.getState().navigate("catalog"));
      expect(region).not.toHaveAttribute("data-high");
    });

    it("says it once also for two things at the same time", async () => {
      await readyRoom();
      vi.spyOn(api, "roomMute").mockRejectedValue(UNKNOWN);
      const mute = screen.getByRole("switch", { name: /^Que no me oigan/ });
      fireEvent.click(mute);
      fireEvent.click(mute);
      await wait();
      expect(told()).toBe(1);
    });

    it("still says what is known, until something else is asked for", async () => {
      await readyRoom();
      vi.spyOn(api, "roomStart").mockRejectedValueOnce({ code: "room_unreachable", detail: "" });
      press("Empezar");
      await wait();
      expect(told()).toBe(0);
      expect(screen.getByText("No se pudo conectar con la sala")).toBeVisible();
      press("Empezar");
      await wait(100);
      expect(screen.getByTestId("room-stage")).toBeVisible();
      expect(screen.queryByText("No se pudo conectar con la sala")).toBeNull();
    });
  });

  it("is never an empty page", async () => {
    await enterRoom();
    // Nothing in ymd says it of whoever opened it.
    act(() => useRooms.setState((st) => ({ room: { ...st.room!, phase: { kind: "waiting" } } })));
    expect(screen.getByRole("heading", { level: 1, name: "Tu sala" })).toBeVisible();
    expect(desk()).toHaveTextContent("Volviendo a entrar");
    expect(button("Cerrar la sala")).toBeEnabled();
  });

  it("chooses one of the songs that have a voice", async () => {
    const { others, asked } = await enterRoom();
    await others((rooms) => rooms.enter());
    expect(main()).toEqual(["Elegir canción"]);
    press("Elegir canción");
    const list = screen.getByRole("dialog", { name: "Elegir la canción" });
    expect(within(list).queryByRole("button", { name: /Ventana al sur/ })).toBeNull();
    expect(list).toHaveTextContent("Ventana al surNo trae voz, así que no da puntos");
    fireEvent.click(within(list).getByRole("button", { name: /Noche de papel/ }));
    await wait(500);
    expect(asked("room_song")).toHaveLength(1);
    expect(screen.queryByRole("dialog", { name: "Elegir la canción" })).toBeNull();
    expect(within(desk()).getByRole("heading", { name: /Noche de papel/ })).toBeVisible();
    expect(desk()).toHaveTextContent("Solo falta Luis, que aún no descarga la canción.");
    expect(button("Empezar")).toBeDisabled();
  });

  it("says that a song that nobody else could find is of no use", async () => {
    await enterRoom();
    const why = { code: "unsupported_url", detail: "a part of a video" };
    vi.spyOn(api, "roomSong").mockRejectedValueOnce(why);
    press("Elegir canción");
    press(/Noche de papel/);
    await wait();
    expect(screen.getByText("Esa canción no sirve para una sala")).toBeVisible();
  });

  it("shows how each copy goes, and begins without who is missing", async () => {
    const { others, asked } = await readyRoom();
    await others((rooms) => rooms.copy(2, { kind: "preparing", progress: 0.4 }));
    expect(line()[1]).toContain("Canción lista");
    expect(line()[2]).toMatch(/Preparando 40\s?%/);
    expect(desk()).toHaveTextContent(/Solo falta Sam: va por el 40\s?%\./);
    expect(button("Empezar")).toBeDisabled();
    press("Empezar sin Sam");
    await wait();
    expect(asked("room_turns").slice(-1)[0]).toEqual({ who: [0, 1], difficulty: "normal" });
    expect(asked("room_start")).toHaveLength(1);
    expect(screen.getByTestId("room-stage")).toBeVisible();
  });

  it("begins again after the others sang without who opened it", async () => {
    const { others } = await readyRoom();
    await others((rooms) => rooms.copy(0, { kind: "missing" }));
    press("Empezar sin Ana");
    await wait();
    // Without the song there is nothing to hear.
    expect(screen.queryByTestId("room-stage")).toBeNull();
    await others((rooms) => [rooms.hostStop(), rooms.copy(0, { kind: "ready" })]);
    expect(button("Empezar")).toBeEnabled();
    expect(button("Empezar")).not.toHaveAttribute("aria-busy");
  });

  it("begins when everybody is ready, in the order that it says", async () => {
    const { asked } = await readyRoom();
    expect(main()).toEqual(["Empezar"]);
    expect(desk()).toHaveTextContent("Abre Ana y sigue Luis.");
    expect(asked("room_turns").slice(-1)[0]).toEqual({ who: [0, 1, 2], difficulty: "normal" });
    const planned = asked("room_turns").length;
    press("Empezar");
    await wait();
    // The room knew the plan already.
    expect(asked("room_turns")).toHaveLength(planned);
    expect(asked("room_start")).toHaveLength(1);
  });

  it("changes the order with the menu, and everybody is told once", async () => {
    const { asked } = await readyRoom();
    const before = asked("room_turns").length;
    const first = within(menuOf("Ana")).getByRole("menuitem", { name: "Cantar antes" });
    expect(first).toHaveAttribute("aria-disabled", "true");
    fireEvent.click(screen.getByRole("menuitem", { name: "Cantar después" }));
    await wait();
    expect(names()).toEqual(["Luis", "Ana", "Sam"]);
    expect(asked("room_turns").slice(before)).toEqual([{ who: [1, 0, 2], difficulty: "normal" }]);
    expect(desk()).toHaveTextContent("Abre Luis y sigue Ana.");
  });

  it("changes the order by dragging, and tells it when it is dropped", async () => {
    const { asked } = await readyRoom();
    const before = asked("room_turns").length;
    const sam = screen.getByRole("button", { name: /Sam/ });
    const at = (type: string, clientX: number) =>
      act(() => void window.dispatchEvent(new MouseEvent(type, { clientX, bubbles: true })));
    fireEvent.pointerDown(sam, { button: 0, clientX: 500 });
    at("pointermove", 503);
    expect(names()).toEqual(["Ana", "Luis", "Sam"]);
    at("pointermove", 1);
    expect(names()).toEqual(["Sam", "Ana", "Luis"]);
    await wait();
    expect(asked("room_turns")).toHaveLength(before);
    at("pointerup", 1);
    await wait();
    expect(asked("room_turns").slice(before)).toEqual([{ who: [2, 0, 1], difficulty: "normal" }]);
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("only listens, and sings again", async () => {
    const { asked, be } = await readyRoom();
    const turns = () => be.snapshot().rooms.room!.turns.map((turn) => turn.who);
    choose("Ana", /^Solo escuchar/);
    await wait();
    // At the end of the line, without a place in it.
    expect(names()).toEqual(["Luis", "Sam", "Ana"]);
    expect(line()[2]).toContain("Solo escucha");
    expect(turns()).toEqual([1, 2]);
    expect(button("Empezar")).toBeEnabled();
    choose("Ana", /^Volver a cantar/);
    await wait();
    expect(asked("room_listen")).toEqual([{ listens: true }, { listens: false }]);
    expect(turns()).toEqual([1, 2, 0]);
  });

  it("puts somebody out, and nobody else can be told to listen", async () => {
    const { asked } = await readyRoom();
    expect(within(menuOf("Sam")).queryByRole("menuitem", { name: /^Solo escuchar/ })).toBeNull();
    fireEvent.click(screen.getByRole("menuitem", { name: /^Sacar de la sala/ }));
    await wait();
    expect(asked("room_put_out")).toEqual([{ id: 2 }]);
    expect(names()).toEqual(["Ana", "Luis"]);
  });

  it("says in one line what each level changes, and everybody gets it", async () => {
    const { asked } = await readyRoom();
    expect(desk()).toHaveTextContent("Perdona desafinar un poco.");
    fireEvent.click(screen.getByRole("radio", { name: "Fácil" }));
    await wait();
    expect(desk()).toHaveTextContent("Perdona más al desafinar.");
    expect(asked("room_turns").slice(-1)[0]).toEqual({ who: [0, 1, 2], difficulty: "easy" });
  });

  it("keeps the place of who loses the connection, and counts it", async () => {
    const { others } = await readyRoom();
    await others((rooms) => rooms.loses(1));
    expect(desk()).toHaveTextContent("Luis perdió la conexión. Se le guarda el lugar 2:00.");
    await wait(5000);
    expect(line()[1]).toContain("Sin conexión 1:55");
    // The seconds are to look at: a screen reader would not stop.
    expect(aloud()).toBe("Luis perdió la conexión");
    await others((rooms) => rooms.returns(1));
    expect(button("Empezar")).toBeEnabled();
    await others((rooms) => rooms.leave(1));
    expect(names()).toEqual(["Ana", "Sam"]);
  });

  it("can put out who the server lost, and has the door open for the others", async () => {
    const { others, people, asked } = await readyRoom(7);
    expect(none("Copiar invitación")).toBe(true);
    press("Empezar");
    await wait(300);
    // Without the song at hand they are seen in the wings.
    await others((rooms) => [rooms.copy(0, { kind: "missing" }), rooms.forgets()]);
    expect(names()).toHaveLength(8);
    expect(line()[1]).toContain("Sin conexión 2:00");
    expect(button("Copiar invitación")).toBeEnabled();
    choose("Sam", /^Sacar de la sala/);
    await wait();
    expect(asked("room_put_out")).toEqual([{ id: 257 }]);
    expect(names()).not.toContain("Sam");
    expect(people()).toHaveLength(7);
    await others((rooms) => rooms.knock());
    press("Dejar entrar a Luis");
    await wait(300);
    expect(people().filter((one) => one.name === "Luis")).toHaveLength(1);
    expect(names()[1]).toBe("Luis");
    expect(line()[1]).not.toContain("Sin conexión");
  });

  it("asks before closing, because it is over for everybody", async () => {
    const { be } = await enterRoom();
    press("Cerrar la sala");
    const asks = screen.getByRole("dialog", { name: "Cerrar la sala" });
    fireEvent.click(within(asks).getByRole("button", { name: "Cancelar" }));
    expect(be.snapshot().rooms.room).not.toBeNull();
    press("Cerrar la sala");
    fireEvent.click(
      within(screen.getByRole("dialog")).getByRole("button", { name: "Cerrar la sala" }),
    );
    await wait();
    expect(be.snapshot().rooms.room).toBeNull();
    expect(screen.getByRole("heading", { level: 1, name: "Karaoke" })).toBeVisible();
  });

  it("goes back to Karaoke without leaving", async () => {
    const { be } = await enterRoom();
    press("Volver a Karaoke, sin salir de la sala");
    await wait();
    expect(be.snapshot().rooms.room?.phase.kind).toBe("in");
    act(() => useNav.getState().openOnline("room"));
    expect(screen.getByTestId("room")).toBeVisible();
  });

  it("warns when there is little time left", async () => {
    const { others } = await enterRoom();
    const left = () => screen.getByText(/^Queda/).dataset.soon;
    expect(left()).toBeUndefined();
    await others((rooms) => rooms.setLeft(9 * 60_000));
    expect(screen.getByText("Quedan 9 min")).toBeVisible();
    expect(left()).toBe("true");
  });

  it("looks for the connection by itself, and says so", async () => {
    const { others } = await readyRoom();
    await others((rooms) => rooms.lose());
    expect(desk()).toHaveTextContent("Volviendo a entrar…");
    expect(none("Empezar")).toBe(true);
    expect(none("Copiar invitación")).toBe(true);
    expect(names()).toEqual(["Ana", "Luis", "Sam"]);
    await others((rooms) => rooms.recover());
    expect(button("Empezar")).toBeEnabled();
  });

  it("has a place for the characters that are not here", async () => {
    const { others, be } = await enterRoom();
    expect(none(/^Descargar/)).toBe(true);
    await others((rooms) => [rooms.enter(), rooms.enter()]);
    expect(desk()).toHaveTextContent("Sam trae un personaje que no tienes.");
    press("Descargar el personaje");
    await wait(3000);
    expect(be.calls.filter((one) => one.cmd === "karaoke_character_get")).toHaveLength(1);
    expect(none("Descargar el personaje")).toBe(true);
  });
});

describe("the room for who came", () => {
  it("says who chooses, and gives no orders", async () => {
    await enterRoom({ host: false });
    expect(screen.getByRole("heading", { level: 1, name: "La sala de Ana" })).toBeVisible();
    expect(names()).toEqual(["Ana", "Luis", "Sam"]);
    expect(desk()).toHaveTextContent("Ana todavía no elige la canción.");
    expect(none("Elegir canción")).toBe(true);
    expect(none("Copiar invitación")).toBe(true);
    expect(none(/Ana/)).toBe(true);
  });

  it("downloads and prepares its copy, and waits for the others", async () => {
    const { others } = await enterRoom({ host: false });
    await others((rooms) => rooms.hostSong());
    await wait(500);
    expect(desk()).toHaveTextContent("Dificultad: NormalPerdona desafinar un poco.");
    expect(desk()).toHaveTextContent("La descarga tu ymd desde YouTube. Tarda unos minutos.");
    expect(main()).toEqual(["Descargar y preparar"]);
    press("Descargar y preparar");
    await wait(1700);
    expect(desk()).toHaveTextContent(/Descargando · \d0\s?%/);
    expect(screen.getByRole("progressbar", { name: "Avance de la preparación" })).toBeVisible();
    await wait(60_000);
    expect(desk()).toHaveTextContent("Ya la tienes. Falta Sam.");
    await others((rooms) => rooms.copy(2, { kind: "ready" }));
    expect(desk()).toHaveTextContent("Todo listo. Ana empieza cuando quiera.");
  });

  it("says why it did not come, and tries again", async () => {
    const { others, asked } = await enterRoom({ host: false });
    await others((rooms) => [rooms.hostSong(), rooms.setGetFails("network")]);
    await wait(500);
    press("Descargar y preparar");
    await wait(6000);
    const alert = within(desk()).getByRole("alert");
    expect(alert).toBeVisible();
    await others((rooms) => rooms.setGetFails(null));
    fireEvent.click(within(alert).getByRole("button", { name: "Reintentar" }));
    await wait(500);
    expect(asked("room_get_song")).toHaveLength(2);
    expect(within(desk()).queryByRole("alert")).toBeNull();
  });

  describe("without the Separator", () => {
    const SAYS = /desde YouTube, junto con el Separador \(\d+.*MiB\)\./;
    const installing = () =>
      within(desk()).queryByText("Instalando lo que falta. La canción seguirá sola");
    async function without() {
      const room = await enterRoom({ host: false });
      await act(() => useDeps.getState().remove("separator"));
      await room.others((rooms) => rooms.hostSong());
      await wait(500);
      return room;
    }

    it("says it before, and one button brings both", async () => {
      const { asked } = await without();
      expect(desk()).toHaveTextContent(SAYS);
      expect(main()).toEqual(["Descargar y preparar"]);
      press("Descargar y preparar");
      await wait(100);
      expect(installing()).toBeVisible();
      expect(none("Descargar y preparar")).toBe(true);
      expect(asked("room_get_song")).toEqual([]);
      // Leaving the room on screen does not leave it half done.
      act(() => useNav.getState().navigate("receive"));
      await wait(10_000);
      expect(asked("deps_install")).toEqual([{ id: "separator" }]);
      expect(asked("room_get_song")).toHaveLength(1);
      act(() => useNav.getState().openOnline("room"));
      await wait(60_000);
      expect(desk()).toHaveTextContent("Ya la tienes. Falta Sam.");
    });

    it("can be stopped, and the button is there again", async () => {
      const { asked } = await without();
      press("Descargar y preparar");
      await wait(100);
      press("Cancelar: La Retreta - Barrilete");
      await wait(1000);
      expect(installing()).toBeNull();
      expect(button("Descargar y preparar")).toHaveFocus();
      expect(desk()).toHaveTextContent(SAYS);
      await wait(60_000);
      expect(asked("room_get_song")).toEqual([]);
    });

    it("says why it could not be installed, and tries again", async () => {
      const { be, asked } = await without();
      be.setDepFails("separator", true);
      press("Descargar y preparar");
      await wait(20_000);
      const alert = within(desk()).getByRole("alert");
      expect(alert).toHaveTextContent("No se pudo instalar Separador");
      expect(asked("room_get_song")).toEqual([]);
      be.setDepFails("separator", false);
      fireEvent.click(within(alert).getByRole("button", { name: /^Reintentar/ }));
      await wait(20_000);
      expect(asked("room_get_song")).toHaveLength(1);
    });

    it("does not get a song that is no longer the one", async () => {
      const { others, asked } = await without();
      press("Descargar y preparar");
      await wait(100);
      await others((rooms) => rooms.hostSong("La Retreta - Papalote"));
      await wait(20_000);
      expect(installing()).toBeNull();
      expect(asked("room_get_song")).toEqual([]);
      expect(desk()).toHaveTextContent("La descarga tu ymd desde YouTube. Tarda unos minutos.");
    });

    it("leads to Add-ons when ymd knows it only at the end", async () => {
      const { others } = await enterRoom({ host: false });
      await others((rooms) => [rooms.hostSong(), rooms.setGetFails("separator_missing")]);
      await wait(500);
      press("Descargar y preparar");
      await wait(6000);
      const alert = within(desk()).getByRole("alert");
      expect(alert).toHaveTextContent("Instálalo en Add-ons y vuelve a intentarlo.");
      fireEvent.click(within(alert).getByRole("button", { name: "Abrir Add-ons" }));
      await wait();
      expect(screen.getByRole("heading", { level: 1, name: "Add-ons" })).toBeVisible();
    });
  });

  it("only prepares one that is in the catalog", async () => {
    const { others } = await enterRoom({ host: false });
    await others((rooms) => rooms.hostSong("Taller Kirie - Noche de papel"));
    await wait(500);
    await others((rooms) => rooms.copy(1, { kind: "missing" }));
    expect(desk()).toHaveTextContent("Ya está en tu Catálogo. Solo falta prepararla.");
    expect(main()).toEqual(["Preparar"]);
  });

  it("says what to do when ymd can't download it", async () => {
    const { others } = await enterRoom({ host: false });
    await others((rooms) => rooms.hostSong("La Retreta - Barrilete", false));
    await wait(500);
    expect(desk()).toHaveTextContent(
      "ymd no puede descargarla aquí. Búscala en YouTube, descárgala desde Recibir y prepárala en Karaoke.",
    );
    expect(main()).toEqual([]);
  });

  it("says what to do with another version", async () => {
    const { others } = await enterRoom({ host: false });
    await others((rooms) => rooms.hostSong());
    await wait(500);
    await others((rooms) => rooms.copy(1, { kind: "other" }));
    expect(desk()).toHaveTextContent("Tu copia es otra versión. Bórrala del Catálogo");
    press("Abrir Catálogo");
    await wait();
    expect(screen.getByRole("heading", { level: 1, name: "Catálogo" })).toBeVisible();
  });

  it("waits in the wings while the others sing, if it has no copy", async () => {
    const { others } = await enterRoom({ host: false });
    await others((rooms) => rooms.hostSong());
    await wait(500);
    await others((rooms) => [rooms.hostTurns([0, 2]), rooms.hostStart()]);
    expect(desk()).toHaveTextContent("Le toca a Ana.");
    await others((rooms) => rooms.begin());
    await wait(20_000);
    expect(desk()).toHaveTextContent(/Canta Ana: [\d\s]+ puntos\./);
    expect(line()[0]).toContain("Canta ahora");
    expect(button("Descargar y preparar")).toBeEnabled();
  });

  it("says who is waited for, if it has no copy, and until when", async () => {
    const { others } = await enterRoom({ host: false });
    await others((rooms) => rooms.hostSong());
    await wait(500);
    await others((rooms) => [rooms.hostTurns([2, 0]), rooms.hostStart(), rooms.begin()]);
    expect(aloud()).toBe("Canta Sam");
    await others((rooms) => rooms.loses(2));
    expect(desk()).toHaveTextContent("Sam perdió la conexión. Se le guarda el lugar 2:00.");
    expect(aloud()).toBe("Sam perdió la conexión");
    // Whoever sings now is who matters.
    await others((rooms) => [rooms.returns(2), rooms.loses(0)]);
    expect(desk()).toHaveTextContent("Le toca a Sam.");
    await others((rooms) => rooms.passes());
    expect(desk()).toHaveTextContent("Ana perdió la conexión. La sala espera 2:00.");
  });

  it("shows those who the server lost with the others, though they are more than eight", async () => {
    const { others, people } = await enterRoom({ host: false });
    await others((rooms) => rooms.hostSong());
    await wait(500);
    const lost = ["Rafa", "Tere", "Paco", "Lola", "Hugo", "Nico", "Iker"].map((name, i) => ({
      ...people()[2],
      ...{ id: 256 + i, name, awayUntil: Date.now() + 1000 * (60 + i) },
    }));
    const turns = lost.map(({ id, name, character }) => ({
      ...{ turn: id, who: id, name, character },
      ...{ state: "next" as const, score: null },
    }));
    await others((rooms) => {
      for (let i = 0; i < 5; i++) rooms.enter();
      rooms.finds({ people: [...people(), ...lost], turns, playing: true });
    });
    expect(names()).toHaveLength(15);
    expect(names().slice(0, 8)).toEqual([...lost.map((one) => one.name), "Ana"]);
    expect(line()[0]).toContain("Sin conexión 1:00");
    expect(line()[6]).toContain("Sin conexión 1:06");
    const list = screen.getByRole("list", { name: /^En la sala/ });
    expect(list).toHaveAttribute("data-crowd");
    // Somebody is back, with another number, and there is one of them.
    await others((rooms) =>
      rooms.enter({ name: "Tere", character: turns[1].character, sings: [] }),
    );
    expect(names()).toHaveLength(15);
    expect(names().filter((one) => one === "Tere")).toHaveLength(1);
    expect(names()[1]).toBe("Tere");
    expect(line()[1]).not.toContain("Sin conexión");
    // In Karaoke there are the faces of those who are there.
    press("Karaoke");
    const faces = within(screen.getByRole("region", { name: "La sala" })).getAllByRole("listitem");
    expect(faces).toHaveLength(9);
  });

  it("waits for who opened it", async () => {
    const { others } = await enterRoom({ host: false });
    await others((rooms) => rooms.hostSong());
    await wait(500);
    await others((rooms) => rooms.loses(0));
    expect(desk()).toHaveTextContent("Ana perdió la conexión. La sala espera 2:00.");
    expect(aloud()).toBe("Ana perdió la conexión");
  });

  it("leaves at once", async () => {
    const { be } = await enterRoom({ host: false });
    press("Salir de la sala");
    await wait();
    expect(be.snapshot().rooms.room).toBeNull();
    expect(screen.getByRole("heading", { level: 1, name: "Karaoke" })).toBeVisible();
  });
});

describe("the own microphone", () => {
  const level = () => screen.queryByTestId("mic-level");

  it("is only open while it is tried, and closes by itself", async () => {
    const { be } = await enterRoom();
    expect(level()).toBeNull();
    expect(be.calls.some((one) => one.cmd === "karaoke_check")).toBe(false);
    press("Probar");
    await wait(500);
    expect(level()).toBeVisible();
    await wait(19_000);
    expect(level()).toBeVisible();
    await wait(1000);
    expect(level()).toBeNull();
    press("Probar");
    await wait(500);
    press("Listo");
    expect(level()).toBeNull();
  });

  it("is the one that is remembered from before", async () => {
    const room = await enterRoom({
      before: () => act(() => useSinging.getState().choose({ microphone: "mic:laptop" })),
    });
    const list = screen.getByRole("combobox", { name: "Micrófono" });
    expect(room.asked("room_listen")).toEqual([]);
    expect(list).toHaveValue("mic:laptop");
  });

  it("is given up in the list, to only listen", async () => {
    const { asked } = await enterRoom({ host: false });
    const list = screen.getByRole("combobox", { name: "Micrófono" });
    fireEvent.change(list, { target: { value: "-" } });
    await wait();
    expect(asked("room_listen")).toEqual([{ listens: true }]);
    expect(names()).toEqual(["Ana", "Sam", "Luis"]);
    expect(none("Probar")).toBe(true);
    expect(screen.queryByRole("switch")).toBeNull();
    fireEvent.change(list, { target: { value: "" } });
    await wait();
    expect(asked("room_listen").slice(-1)[0]).toEqual({ listens: false });
  });

  it("is not needed to be heard by nobody", async () => {
    const { asked, be } = await enterRoom();
    const mute = screen.getByRole("switch", { name: /^Que no me oigan/ });
    expect(mute.closest("label")).toHaveTextContent("Solo mandas tus notas y tus puntos.");
    fireEvent.click(mute);
    await wait();
    expect(asked("room_mute")).toEqual([{ muted: true }]);
    expect(be.snapshot().rooms.room?.muted).toBe(true);
  });

  it("is heard without its noise, which is the choice of before singing", async () => {
    const { be } = await enterRoom();
    const noise = () => screen.getByRole("switch", { name: /^Reducir ruido/ });
    const checks = () =>
      be.calls
        .filter((one) => one.cmd === "karaoke_check")
        .map((one) => (one.args!.request as SoundCheckRequest).clean);
    expect(noise()).toBeChecked();
    press("Probar");
    await wait(500);
    fireEvent.click(noise());
    await wait(500);
    expect(noise()).not.toBeChecked();
    expect(checks()).toEqual([true, false]);
    expect(level()).toBeVisible();
    expect(useSinging.getState().noisy).toEqual(["mic:headset"]);
    fireEvent.change(screen.getByRole("combobox", { name: "Micrófono" }), {
      target: { value: "mic:laptop" },
    });
    await wait();
    expect(noise()).toBeChecked();
    // Nobody else hears of it.
    expect(JSON.stringify(be.snapshot().rooms.room)).not.toContain("clean");
  });

  it("only listens where there is none", async () => {
    const { asked } = await enterRoom({
      before: (be) => be.karaoke.setDevices({ microphones: [] }),
    });
    await wait();
    expect(asked("room_listen")).toEqual([{ listens: true }]);
    expect(button("Buscar otra vez")).toBeEnabled();
    expect(screen.queryByRole("switch")).toBeNull();
  });
});

it("chooses the difficulty that is remembered from before", async () => {
  const room = await enterRoom({
    before: () => act(() => useSinging.getState().choose({ difficulty: "hard" })),
  });
  await room.others((rooms) => rooms.enter());
  await withSong(room);
  expect(room.asked("room_turns").slice(-1)[0]).toEqual({ who: [0, 1], difficulty: "hard" });
});
