import { act, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { calls, renderApp } from "../../../../../app/__tests__/harness";
import { INVITATION } from "../../../../../ipc/mock/rooms";
import { ROOM_SERVER } from "../../../../../ipc/mock/roomServer";
import type { ErrorCode, RoomOut } from "../../../../../ipc/types";
import { useCharacters } from "../../../../../store/characters";
import { useNav } from "../../../../../store/nav";
import { useRooms } from "../../../../../store/rooms";
import { useSinging } from "../../../../../store/singing";

const button = (name: string) => screen.getByRole("button", { name });
const field = () => screen.getByLabelText("Invitación");
const heading = (name: string) => screen.getByRole("heading", { level: 2, name });

async function start(name = "Luis") {
  const app = await renderApp({ karaoke: "songs", route: "karaoke" });
  act(() => useSinging.getState().setName(0, name));
  await app.user.click(button("Cantar en línea"));
  await app.user.click(screen.getByRole("menuitem", { name: /^Entrar a una sala/ }));
  await app.tick();
  const write = async (text: string) => {
    await app.user.clear(field());
    await app.user.click(field());
    if (text) await app.user.paste(text);
    await app.tick();
  };
  return { ...app, write };
}
/** Somebody calls at the door. */
async function knock(why: ErrorCode | RoomOut | null = null) {
  const app = await start();
  app.be.rooms.setEntryFails(why);
  await app.write(INVITATION);
  await app.user.click(button("Entrar"));
  await app.tick(1000);
  return app;
}

describe("Entrar a una sala: the invitation", () => {
  it("connects to nothing until they press Entrar", async () => {
    const { be, user, tick, write } = await start();
    expect(screen.getByRole("heading", { level: 1, name: "Entrar a una sala" })).toHaveFocus();
    expect(screen.getByText("Te oirán cuando cantes")).toBeVisible();
    expect(screen.getByText("Podrían grabarte")).toBeVisible();
    expect(button("Entrar")).toBeDisabled();
    expect(field()).toHaveAccessibleDescription(/^ymd no se conecta a nada/);
    await write(` ${INVITATION} `);
    expect(field()).toHaveAccessibleDescription(
      `Lleva a ${ROOM_SERVER}. Entra solo si te la mandó alguien que conoces.`,
    );
    expect(calls(be, "room_join")).toHaveLength(0);
    await user.click(button("Entrar"));
    await tick();
    expect(calls(be, "room_join")[0].args).toEqual({
      invitation: INVITATION,
      me: { name: "Luis", character: { id: "kiri", version: 0 } },
    });
  });

  it.each([
    [INVITATION.slice(0, 60), /^Está incompleta/],
    [`https://${ROOM_SERVER}`, /^Está incompleta/],
    ["https://www.youtube.com/watch?v=abc", /^Esto no es una invitación de ymd/],
    ["hola", /^Esto no es una invitación de ymd/],
  ])("%s", async (text, says) => {
    const { write } = await start();
    await write(text);
    expect(screen.getByRole("alert")).toHaveTextContent(says);
    expect(field()).toHaveAccessibleDescription(says);
    expect(field()).toBeInvalid();
    expect(button("Entrar")).toBeDisabled();
    await write("");
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("is a secret: it is in no text of the screen, nor kept", async () => {
    const { user, tick, write } = await start();
    await write(INVITATION);
    expect(field()).toHaveAttribute("type", "password");
    await user.click(button("Entrar"));
    await tick(1000);
    const key = INVITATION.split("#")[1];
    expect(document.body.innerHTML).not.toContain(key);
    expect(JSON.stringify(useRooms.getState())).not.toContain(key);
    expect(JSON.stringify({ ...localStorage })).not.toContain(key);
  });

  it("is pasted with a button, that says if there is nothing", async () => {
    const { be, user, tick } = await start();
    be.setClipboard(null);
    await user.click(button("Pegar"));
    await tick();
    expect(screen.getByRole("alert")).toHaveTextContent(/^No hay nada copiado/);
    be.setClipboard(`${INVITATION}\n`);
    await user.click(button("Pegar"));
    await tick();
    expect(screen.queryByRole("alert")).toBeNull();
    expect(field()).toHaveValue(INVITATION);
    expect(button("Entrar")).toBeEnabled();
  });

  it("remembers who came in, and tells nobody of a character that is being tried", async () => {
    const { be, user, tick, write } = await start("Noa");
    expect(useSinging.getState().known).not.toContain("Noa");
    await act(async () => void (await useCharacters.getState().load()));
    const [kiri] = useCharacters.getState().performers;
    const mine = { ...kiri, id: "mine" };
    act(() => useCharacters.setState({ performers: [kiri, mine] }));
    act(() => useSinging.setState({ characters: ["mine", null, null, null] as never }));
    await write(INVITATION);
    await user.click(button("Entrar"));
    await tick();
    expect(calls(be, "room_join")[0].args?.me).toEqual({ name: "Noa", character: null });
    expect(useSinging.getState().known).toContain("Noa");
  });

  it("asks who comes in", async () => {
    const { be, user, write } = await start("");
    await write(INVITATION);
    await user.click(button("Entrar"));
    expect(screen.getByRole("textbox", { name: "Tu nombre en la sala" })).toHaveFocus();
    expect(screen.getByRole("alert")).toHaveTextContent(/^Escribe tu nombre/);
    expect(calls(be, "room_join")).toHaveLength(0);
  });

  it("who they come in as is the first one who sings here, and is chosen the same way", async () => {
    const { user, tick } = await start();
    await user.click(button("Personaje de Luis: Kiri"));
    const dialog = within(screen.getByRole("dialog"));
    await user.click(dialog.getByRole("radio", { name: "Amate" }));
    await tick();
    expect(useSinging.getState().characters[0]).toBe("amate");
  });
});

describe("Entrar a una sala: the door", () => {
  it("waits, and is in as soon as they open", async () => {
    const { be, tick } = await knock();
    expect(heading("Tocando la puerta")).toHaveFocus();
    await tick(60_000);
    expect(heading("Tocando la puerta")).toBeVisible();
    act(() => be.rooms.letIn());
    expect(screen.getByTestId("room")).toHaveAttribute("data-phase", "in");
    expect(useNav.getState().karaoke).toEqual({ kind: "room" });
  });

  it("says who has to let them in again, only if the server lost that room", async () => {
    const { be, user, tick, write } = await knock();
    const says = (text: string) => expect(screen.getByRole("status")).toHaveTextContent(text);
    const first = "Quien te invitó tiene que dejarte entrar. Avísale que ya llegaste.";
    says(first);
    act(() => be.rooms.letIn());
    act(() => be.rooms.forgets());
    says("Se perdió la conexión con la sala. Ana tiene que dejarte entrar otra vez.");
    // They leave, and call again.
    await user.click(button("Cancelar"));
    act(() => useNav.getState().openOnline("enter"));
    await write(INVITATION);
    await user.click(button("Entrar"));
    await tick(1000);
    says(first);
  });

  it("stops waiting, with the invitation still there", async () => {
    const { be, user, tick } = await knock();
    await user.click(button("Cancelar"));
    await tick();
    expect(calls(be, "room_leave")).toHaveLength(1);
    expect(field()).toHaveFocus();
    expect(field()).toHaveValue(INVITATION);
    expect(button("Entrar")).toBeEnabled();
  });

  it("goes on waiting while they look at something else", async () => {
    const { be, user } = await knock();
    await user.click(button("Volver a Karaoke"));
    expect(calls(be, "room_leave")).toHaveLength(0);
    const strip = () => within(screen.getByRole("region", { name: "La sala" }));
    expect(strip().getByRole("heading", { name: "Sigues tocando la puerta" })).toBeVisible();
    // Nobody is known from outside, and no room is left for them.
    expect(strip().queryByRole("list")).toBeNull();
    await user.click(strip().getByRole("button", { name: "Volver a la sala" }));
    expect(heading("Tocando la puerta")).toBeVisible();
    await user.click(button("Volver a Karaoke"));
    act(() => be.rooms.letIn());
    expect(strip().getByRole("heading")).toHaveTextContent("Sigues en la sala de Ana");
  });

  it.each([
    ["refused", "No te dejaron entrar"],
    ["full", "La sala está llena"],
    ["lost", "Se perdió la conexión"],
    ["rude", "No se pudo entrar"],
    ["room_unreachable", "No se pudo conectar con la sala"],
  ] as const)("%s: they can knock again", async (why, title) => {
    const { be, user, tick } = await knock(why);
    expect(heading(title)).toHaveFocus();
    be.rooms.setEntryFails(null);
    await user.click(button("Tocar otra vez"));
    await tick(1000);
    expect(heading("Tocando la puerta")).toBeVisible();
    expect(calls(be, "room_join").map((call) => call.args?.invitation)).toEqual([
      INVITATION,
      INVITATION,
    ]);
  });

  it.each(["room_not_found", "over"] as const)("%s: it takes another invitation", async (why) => {
    const { user, tick } = await knock(why);
    expect(heading("Esa sala ya no está")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Tocar otra vez" })).toBeNull();
    await user.click(button("Pegar otra invitación"));
    await tick();
    expect(field()).toHaveFocus();
    expect(field()).toHaveValue("");
  });

  it.each([
    ["the arrow", 0],
    ["the button", 1],
  ])("what they were told is not told again: %s", async (_, which) => {
    const { user, tick } = await knock("refused");
    await user.click(screen.getAllByRole("button", { name: "Volver a Karaoke" })[which]);
    await tick();
    expect(screen.queryByRole("region", { name: "La sala" })).toBeNull();
    await user.click(button("Cantar en línea"));
    await user.click(screen.getByRole("menuitem", { name: /^Entrar a una sala/ }));
    expect(field()).toBeVisible();
  });
});

describe("the limit of the day", () => {
  /** With the clock of a place, whatever that of this computer. */
  const at = (now: string, zone = "UTC") => {
    vi.stubEnv("TZ", zone);
    vi.useFakeTimers({ now: new Date(now), toFake: ["Date"] });
  };
  const rest = () => {
    vi.useRealTimers();
    vi.unstubAllEnvs();
  };

  it("does not say whose room it is before they are in", async () => {
    at("2026-10-08T15:00:00Z", "America/Tegucigalpa");
    try {
      const { user } = await knock("room_limit");
      expect(heading("Se acabó lo gratis de hoy")).toBeVisible();
      expect(
        screen.getByText(
          "La cuenta de quien creó la sala llegó a su tope del día. Se renueva hoy a las 18:00.",
        ),
      ).toBeVisible();
      await user.click(screen.getAllByRole("button", { name: "Volver a Karaoke" })[1]);
      expect(screen.getByRole("heading", { level: 1, name: "Karaoke" })).toBeVisible();
    } finally {
      rest();
    }
  });

  it("comes to who is in, with the name of who created it", async () => {
    at("2026-10-08T15:00:00Z", "Europe/Madrid");
    try {
      const { be, user } = await knock();
      act(() => be.rooms.letIn());
      // One o'clock is not like the others, in Spanish.
      act(() => be.rooms.out("limit", Date.parse("2026-10-08T23:00:00Z")));
      expect(screen.getByRole("heading", { level: 1, name: "La sala de Ana" })).toBeVisible();
      expect(
        screen.getByText("La cuenta de Ana llegó a su tope del día. Se renueva mañana a la 1:00."),
      ).toBeVisible();
      await user.click(screen.getAllByRole("button", { name: "Volver a Karaoke" })[1]);
      expect(useRooms.getState().room).toBeNull();
    } finally {
      rest();
    }
  });

  it("comes to who created it", async () => {
    const { be, tick } = await start();
    await act(() => useRooms.getState().leave());
    be.rooms.server.handle("room_server_make", { account: null, byHand: false });
    act(() => {
      be.rooms.server.opened(be.rooms.server.status().page!);
    });
    await tick(10_000);
    act(() => void useRooms.getState().open({ name: "Ana", character: null }));
    await tick(1000);
    act(() => useNav.getState().openOnline("room"));
    act(() => be.rooms.out("limit", NaN));
    expect(screen.getByRole("heading", { level: 1, name: "Tu sala" })).toBeVisible();
    expect(
      screen.getByText("Cloudflare da unas 28 horas de sala al día. Se renueva cada día."),
    ).toBeVisible();
  });
});
