import { act, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { calls, renderApp } from "../../../../../app/__tests__/harness";
import type { MockBackendOptions } from "../../../../../ipc/mock";
import { MOCK_PERMISSION, ROOM_ACCOUNTS, ROOM_SERVER } from "../../../../../ipc/mock/roomServer";
import { useNav } from "../../../../../store/nav";
import { useRooms } from "../../../../../store/rooms";
import { useSinging } from "../../../../../store/singing";

const BUTTON = { signsIn: true } as const;
const button = (name: string) => screen.getByRole("button", { name });
/** the arrow of the strip is another way */
const home = () => screen.getAllByRole("button", { name: "Volver a Karaoke" }).pop()!;
const heading = (name: string) => screen.getByRole("heading", { level: 2, name });
const inRoom = () => screen.queryByTestId("room");
/** the steps, with how each one is */
const steps = () =>
  within(within(screen.getByRole("main")).getByRole("list"))
    .getAllByRole("listitem")
    .map((row) => `${row.dataset.state} ${row.children[1].textContent!.split(",")[0]}`);

async function start(rooms: MockBackendOptions["rooms"] = BUTTON, name = "Ana") {
  const app = await renderApp({ karaoke: "songs", route: "karaoke", rooms });
  act(() => useSinging.getState().setName(0, name));
  const open = async (item: string) => {
    await app.user.click(button("Cantar en línea"));
    await app.user.click(screen.getByRole("menuitem", { name: new RegExp(`^${item}`) }));
    await app.tick();
  };
  return { ...app, open, cloud: app.be.rooms.server };
}
async function connect(rooms: MockBackendOptions["rooms"] = BUTTON) {
  const app = await start(rooms);
  await app.open("Crear sala");
  await app.user.click(button("Conectar con Cloudflare"));
  await app.tick();
  return app;
}

describe("Crear sala, the first time", () => {
  it("says what is accepted before anything is opened", async () => {
    const { be, user, tick, open } = await start();
    await open("Crear sala");
    expect(screen.getByRole("heading", { level: 1, name: "Crear sala" })).toHaveFocus();
    expect(screen.getByText(/^Deja editar los servidores de tu cuenta/)).toBeVisible();
    expect(screen.getByText("Te oirán cuando cantes")).toBeVisible();
    expect(calls(be, "room_server_make")).toHaveLength(0);
    await user.click(button("Conectar con Cloudflare"));
    await tick();
    expect(calls(be, "room_server_make")[0].args).toEqual({ account: null, byHand: false });
    // What was pressed is gone, and the keyboard goes on from what there is now.
    expect(heading("Acepta en el navegador")).toHaveFocus();
  });

  it("asks for a name before it goes to Cloudflare", async () => {
    const { be, user, open } = await start(BUTTON, " ");
    await open("Crear sala");
    await user.click(button("Conectar con Cloudflare"));
    const name = screen.getByRole("textbox", { name: "Tu nombre en la sala" });
    expect(name).toHaveFocus();
    expect(name).toHaveAccessibleDescription("Escribe tu nombre, para que sepan quién eres.");
    expect(calls(be, "room_server_make")).toHaveLength(0);
    await user.type(name, "Ana");
    expect(screen.queryByRole("alert")).toBeNull();
    await user.click(button("Conectar con Cloudflare"));
    expect(calls(be, "room_server_make")).toHaveLength(1);
  });

  it("follows each step, and ends in the room", async () => {
    const { be, tick } = await connect();
    await tick(2500);
    expect(heading("Preparando tu sala")).toHaveFocus();
    expect(steps()).toEqual([
      "done Recibir el permiso",
      "now Elegir la cuenta",
      "later Reservar la dirección",
      "later Subir la sala",
      "later Encenderla",
      "later Devolver el permiso",
    ]);
    await tick(1200);
    expect(steps()[3]).toBe("now Subir la sala");
    expect(screen.getByText(ROOM_SERVER)).toBeVisible();
    expect(screen.getByRole("status")).toHaveTextContent("Paso 4 de 6: Subir la sala");
    await tick(1800);
    expect(steps()[5]).toBe("now Devolver el permiso");
    // There is nothing left to stop.
    expect(screen.queryByRole("button", { name: "Cancelar" })).toBeNull();
    await tick(500);
    expect(heading("Tu sala está lista")).toBeVisible();
    await tick(1000);
    expect(inRoom()).toBeInTheDocument();
    expect(calls(be, "room_open")).toHaveLength(1);
    expect(calls(be, "room_open")[0].args).toEqual({
      me: { name: "Ana", character: { id: "kiri", version: 0 } },
    });
  });

  it("tries once to open the room, and the server stays", async () => {
    const { be, user, tick, open } = await start();
    be.rooms.setEntryFails("room_unreachable");
    await open("Crear sala");
    await user.click(button("Conectar con Cloudflare"));
    await tick(60_000);
    expect(calls(be, "room_open")).toHaveLength(1);
    expect(heading("Tu lugar ya está listo")).toBeVisible();
    expect(screen.getByRole("alert")).toHaveTextContent("No se pudo conectar con la sala");
  });

  it("does not open the room if they went to look at something else", async () => {
    const { be, tick, open } = await connect();
    act(() => useNav.getState().navigate("catalog"));
    await tick(20_000);
    expect(calls(be, "room_open")).toHaveLength(0);
    act(() => useNav.getState().navigate("karaoke"));
    await tick();
    await open("Crear sala");
    await tick(1000);
    expect(heading("Tu lugar ya está listo")).toBeVisible();
    expect(calls(be, "room_open")).toHaveLength(0);
  });

  it("with several accounts, one is chosen", async () => {
    const { be, user, tick, open, cloud } = await start();
    cloud.setAccounts(ROOM_ACCOUNTS);
    await open("Crear sala");
    await user.click(button("Conectar con Cloudflare"));
    await tick(3000);
    const accounts = screen.getByRole("radiogroup", { name: "¿En cuál cuenta va tu sala?" });
    expect(within(accounts).getByRole("radio", { name: "Ana Cantos" })).toBeChecked();
    await user.click(within(accounts).getByRole("radio", { name: "Colegio San Marcos" }));
    await user.click(button("Usar esta cuenta"));
    await tick();
    expect(calls(be, "room_server_make")[1].args).toEqual({ account: "a3", byHand: false });
    expect(steps()[2]).toBe("now Reservar la dirección");
    expect(screen.getByText("Colegio San Marcos")).toBeVisible();
  });

  it("can be canceled while it waits, and while it works", async () => {
    const { user, tick } = await connect();
    await user.click(button("Cancelar"));
    await tick();
    expect(heading("Canten juntos, cada quien en su casa")).toHaveFocus();
    await user.click(button("Conectar con Cloudflare"));
    await tick(3000);
    await user.click(button("Cancelar"));
    await tick();
    expect(heading("Cancelando")).toBeVisible();
    // It did not get there: it is not told as done.
    expect(steps().slice(2)).toEqual([
      "later Reservar la dirección",
      "later Subir la sala",
      "later Encenderla",
      "now Devolver el permiso",
    ]);
    await tick(1000);
    expect(heading("Canten juntos, cada quien en su casa")).toBeVisible();
  });

  it("opens the page of Cloudflare again", async () => {
    const { be, user } = await connect();
    await user.click(button("Abrir otra vez"));
    expect(calls(be, "open_link")[0].args).toMatchObject({
      url: expect.stringMatching(/^https:\/\/dash\.cloudflare\.com\/oauth2/),
    });
  });
});

describe("Crear sala, with a permission that is copied", () => {
  it("is the only way without a button, and says that it has to be deleted", async () => {
    const { be, user, tick } = await connect({});
    expect(screen.queryByRole("button", { name: "Usar un permiso copiado" })).toBeNull();
    expect(heading("Dale el permiso a ymd")).toHaveFocus();
    expect(screen.getByText(/y al final te ayuda a borrarlo/)).toBeVisible();
    // Nothing is opened until they have read it.
    expect(calls(be, "open_link")).toHaveLength(0);
    await user.click(button("Abrir Cloudflare"));
    // ymd takes it once it is copied. It can't give it back: there is no such step.
    await tick(3000);
    expect(steps()).toHaveLength(5);
    await tick(4000);
    expect(heading("Tu sala está lista. Borra el permiso")).toBeVisible();
    expect(inRoom()).toBeNull();
    await user.click(button("Abrir la lista"));
    expect(calls(be, "open_link")[1].args).toMatchObject({
      url: expect.stringMatching(/\/api-tokens$/),
    });
    await user.click(button("Ya lo borré"));
    await tick(1000);
    expect(calls(be, "room_server_forget_permission")).toHaveLength(1);
    expect(inRoom()).toBeInTheDocument();
  });

  it("can be deleted later, and it is said again the next time", async () => {
    const { be, user, tick, open } = await connect({});
    await user.click(button("Abrir Cloudflare"));
    await tick(8000);
    // Pressed twice, it is still one room.
    await user.dblClick(button("Borrarlo después"));
    await tick(1000);
    expect(calls(be, "room_open")).toHaveLength(1);
    expect(inRoom()).toBeInTheDocument();
    expect(calls(be, "room_server_forget_permission")).toHaveLength(0);
    await act(() => useRooms.getState().leave());
    act(() => useNav.getState().navigate("karaoke"));
    await tick();
    await open("Crear sala");
    expect(heading("Tu sala está lista. Borra el permiso")).toBeVisible();
  });

  it("is pasted by hand, and stays nowhere", async () => {
    const { be, user, tick } = await connect({});
    await user.click(button("Pegarlo a mano"));
    const field = screen.getByLabelText("Permiso");
    expect(field).toHaveFocus();
    expect(field).toHaveAttribute("type", "password");
    await user.type(field, "hello");
    await user.click(button("Usarlo"));
    await tick();
    expect(screen.getByRole("alert")).toHaveTextContent(/^Eso no es un permiso/);
    expect(field).toHaveValue("");
    expect(field).toHaveFocus();
    const logged = vi.spyOn(console, "error");
    await user.click(field);
    await user.paste(MOCK_PERMISSION);
    await user.click(button("Usarlo"));
    await tick();
    expect(calls(be, "room_server_paste")).toHaveLength(2);
    expect(steps()[1]).toBe("now Elegir la cuenta");
    expect(document.body.innerHTML).not.toContain(MOCK_PERMISSION);
    expect(JSON.stringify(useRooms.getState())).not.toContain(MOCK_PERMISSION);
    expect(JSON.stringify({ ...localStorage })).not.toContain(MOCK_PERMISSION);
    expect(logged).not.toHaveBeenCalled();
  });

  it("one that Cloudflare did not take back is told too", async () => {
    const { tick, open, user, cloud } = await start();
    cloud.setKeepsPermission(true);
    await open("Crear sala");
    await user.click(button("Conectar con Cloudflare"));
    await tick(10_000);
    expect(heading("Tu sala está lista, pero quedó el permiso")).toBeVisible();
    expect(screen.getByText(/^Cloudflare no contestó cuando ymd lo devolvió/)).toBeVisible();
  });
});

describe("Crear sala, when it does not go well", () => {
  async function fail(step: "browser" | "account" | "upload", code: string, rooms = BUTTON) {
    const app = await start(rooms);
    app.cloud.setFails(step, code as never);
    await app.open("Crear sala");
    await app.user.click(button("Conectar con Cloudflare"));
    await app.tick(10_000);
    return { ...app, alert: within(screen.getByRole("alert")) };
  }

  it("says which step failed, and tries again in the same account", async () => {
    const { be, user, tick, alert, cloud } = await fail("upload", "cloudflare_failed");
    expect(heading("La sala no quedó lista")).toBeVisible();
    expect(steps()).toEqual([
      "done Recibir el permiso",
      "done Elegir la cuenta",
      "done Reservar la dirección",
      "failed Subir la sala",
      "later Encenderla",
      "done Devolver el permiso",
    ]);
    cloud.setFails("upload", null);
    await user.click(alert.getByRole("button", { name: "Reintentar" }));
    await tick();
    expect(calls(be, "room_server_make")[1].args).toEqual({ account: "a1", byHand: false });
    await tick(10_000);
    expect(inRoom()).toBeInTheDocument();
  });

  it.each([
    ["browser", "cloudflare_denied", "Conectar otra vez", "dáselo en la página de Cloudflare."],
    ["account", "cloudflare_email", "Ya lo confirmé", "confírmalo y reintenta."],
    ["account", "cloudflare_permission", "Conectar otra vez", "ya viene lista: no cambies nada."],
    ["account", "cloudflare_unreachable", "Reintentar", "Revisa tu conexión y reintenta."],
  ] as const)("%s: %s", async (step, code, again, says) => {
    const { be, user, alert } = await fail(step, code);
    expect(screen.getByRole("alert")).toHaveTextContent(says);
    await user.click(alert.getByRole("button", { name: again }));
    expect(calls(be, "room_server_make")).toHaveLength(2);
  });

  it("does not touch what somebody else made there", async () => {
    const { be, user, tick, alert } = await fail("upload", "cloudflare_name_taken");
    await user.click(alert.getByRole("button", { name: "Abrir Cloudflare" }));
    expect(calls(be, "open_link")[0].args).toMatchObject({
      url: "https://dash.cloudflare.com/?to=/:account/workers-and-pages",
    });
    await user.click(alert.getByRole("button", { name: "Usar otra cuenta" }));
    await tick();
    expect(calls(be, "room_server_make")[1].args).toEqual({ account: null, byHand: false });
  });

  it("a copied permission that is left can still be of use, or be deleted", async () => {
    const { be, user, tick, open, cloud } = await start({});
    cloud.setFails("upload", "cloudflare_failed");
    await open("Crear sala");
    await user.click(button("Conectar con Cloudflare"));
    await user.click(button("Abrir Cloudflare"));
    await tick(8000);
    expect(screen.getByText(/^El permiso sigue abierto/)).toBeVisible();
    await user.click(button("Ya lo borré"));
    await tick();
    expect(screen.queryByText(/^El permiso sigue abierto/)).toBeNull();
    await user.click(button("Reintentar"));
    await tick();
    expect(calls(be, "room_server_make")[1].args).toMatchObject({ byHand: true });
    expect(heading("Dale el permiso a ymd")).toBeVisible();
  });

  it("is forgotten by canceling, and by coming back", async () => {
    const { user, tick, open } = await fail("upload", "cloudflare_failed");
    await user.click(button("Volver a Karaoke"));
    await open("Crear sala");
    expect(heading("Canten juntos, cada quien en su casa")).toBeVisible();
    await user.click(button("Conectar con Cloudflare"));
    await tick(10_000);
    await user.click(button("Cancelar"));
    await tick();
    expect(heading("Canten juntos, cada quien en su casa")).toHaveFocus();
  });
});

describe("Crear sala, with the server there", () => {
  it("only asks who comes in", async () => {
    const { be, user, tick, open } = await start({ server: "ready" });
    await open("Crear sala");
    expect(heading("Tu lugar ya está listo")).toBeVisible();
    await user.click(button("Crear sala"));
    expect(button("Crear sala")).toHaveAttribute("aria-busy", "true");
    await tick(1000);
    expect(inRoom()).toBeInTheDocument();
    expect(calls(be, "room_server_make")).toHaveLength(0);
  });

  it("says why the room does not open", async () => {
    const { be, user, tick, open } = await start({ server: "ready", signsIn: true });
    be.rooms.setEntryFails("room_unreachable");
    await open("Crear sala");
    await user.click(button("Crear sala"));
    await tick(1000);
    expect(screen.getByRole("alert")).toHaveTextContent("No se pudo conectar con la sala");
    // Somebody removed it in Cloudflare: it is put there again.
    be.rooms.setEntryFails("room_server_missing");
    await user.click(button("Crear sala"));
    await tick(1000);
    be.rooms.setEntryFails(null);
    expect(screen.getByText("El permiso es amplio")).toBeVisible();
    await user.click(button("Conectar con Cloudflare"));
    await tick(10_000);
    expect(inRoom()).toBeInTheDocument();
  });

  it("says that there is no more for today, and until when", async () => {
    vi.useFakeTimers({ now: new Date("2026-10-08T15:00:00Z"), toFake: ["Date"] });
    try {
      const { be, user, tick, open } = await start({ server: "ready" });
      be.rooms.setEntryFails("room_limit");
      await open("Crear sala");
      await user.click(button("Crear sala"));
      await tick(1000);
      expect(heading("Se acabó lo gratis de hoy")).toBeVisible();
      expect(
        screen.getByText(/^Cloudflare da unas 28 horas de sala al día\. Se renueva/),
      ).toHaveTextContent(/(hoy|mañana) a las? \d{1,2}:\d{2}\.$/);
      await user.click(home());
      be.rooms.setEntryFails(null);
      await open("Crear sala");
      expect(heading("Tu lugar ya está listo")).toBeVisible();
    } finally {
      vi.useRealTimers();
    }
  });

  it("says that it could not look for the server, and looks again", async () => {
    const { user, tick } = await start({ server: "ready" });
    act(() => {
      const serverError = { code: "unknown", detail: "the keychain is locked" } as const;
      useRooms.setState({ server: null, serverError });
      useNav.getState().openOnline("create");
    });
    // The screen looks by itself when it opens.
    await tick();
    expect(heading("Tu lugar ya está listo")).toBeVisible();
    act(() =>
      useRooms.setState({ server: null, serverError: { code: "unknown", detail: "it is locked" } }),
    );
    await user.click(button("Reintentar"));
    await tick();
    expect(heading("Tu lugar ya está listo")).toBeVisible();
  });
});

describe("Mi servidor de salas", () => {
  it("is offered only if there is one, and says where it is", async () => {
    const { user, open } = await start({ server: "ready" });
    await open("Mi servidor de salas");
    const dialog = within(screen.getByRole("dialog", { name: "Mi servidor de salas" }));
    expect(dialog.getByText(ROOM_SERVER)).toBeVisible();
    expect(dialog.getByText("Está al día.")).toBeVisible();
    expect(dialog.getByText(/el permiso amplio de tu cuenta/)).toBeVisible();
    expect(dialog.queryByRole("button", { name: "Actualizarlo" })).toBeNull();
    await user.click(dialog.getByRole("button", { name: "Cerrar" }));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("is brought up to date, without opening a room", async () => {
    const { be, user, tick, open } = await start({ server: "outdated", signsIn: true });
    await open("Mi servidor de salas");
    await user.click(button("Actualizarlo"));
    await tick(3000);
    expect(screen.getByRole("heading", { level: 1, name: "Actualizar mi servidor" })).toBeVisible();
    expect(heading("Actualizando tu servidor")).toBeVisible();
    await tick(10_000);
    expect(heading("Tu servidor quedó al día")).toBeVisible();
    expect(calls(be, "room_open")).toHaveLength(0);
    await user.click(home());
    await tick();
    await open("Crear sala");
    expect(heading("Tu lugar ya está listo")).toBeVisible();
  });

  it("can also be updated from where the room is created", async () => {
    const { be, user, tick, open } = await start({ server: "outdated", signsIn: true });
    await open("Crear sala");
    expect(screen.getByText(/permiso amplio de tu cuenta\.$/)).toBeVisible();
    await user.click(button("Actualizar"));
    await tick(10_000);
    expect(heading("Tu servidor quedó al día")).toBeVisible();
    expect(calls(be, "room_open")).toHaveLength(0);
  });

  it("is removed, and then it is not offered", async () => {
    const { user, tick, open } = await start({ server: "ready", signsIn: true });
    await open("Mi servidor de salas");
    await user.click(button("Quitar mi servidor"));
    await tick(3000);
    expect(steps()).toEqual([
      "done Recibir el permiso",
      "done Quitar el servidor",
      "now Devolver el permiso",
    ]);
    await tick(1000);
    expect(heading("Tu servidor ya no está")).toBeVisible();
    await user.click(home());
    await user.click(button("Cantar en línea"));
    expect(screen.queryByRole("menuitem", { name: /^Mi servidor/ })).toBeNull();
  });

  it("tries to remove it again, if it could not be", async () => {
    const { be, user, tick, open, cloud } = await start({ server: "ready", signsIn: true });
    cloud.setFails("account", "cloudflare_unreachable");
    await open("Mi servidor de salas");
    await user.click(button("Quitar mi servidor"));
    await tick(10_000);
    expect(heading("Tu servidor no se quitó")).toBeVisible();
    cloud.setFails("account", null);
    await user.click(button("Reintentar"));
    await tick(10_000);
    expect(calls(be, "room_server_remove")).toHaveLength(2);
    expect(calls(be, "room_server_make")).toHaveLength(0);
    expect(heading("Tu servidor ya no está")).toBeVisible();
  });

  it("goes back to the songs when it is canceled, and it is still there", async () => {
    const { user, tick, open } = await start({ server: "ready" });
    await open("Mi servidor de salas");
    await user.click(button("Quitar mi servidor"));
    await tick();
    expect(heading("Dale el permiso a ymd")).toBeVisible();
    await user.click(button("Cancelar"));
    await tick();
    expect(screen.getByRole("heading", { level: 1, name: "Karaoke" })).toBeVisible();
    await open("Mi servidor de salas");
    expect(screen.getByText(ROOM_SERVER)).toBeVisible();
  });

  it("removing it with a copied permission leaves one to delete", async () => {
    const { user, tick, open } = await start({ server: "ready" });
    await open("Mi servidor de salas");
    await user.click(button("Quitar mi servidor"));
    await tick();
    await user.click(button("Abrir Cloudflare"));
    await tick(8000);
    expect(heading("Tu servidor ya no está. Borra el permiso")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Borrarlo después" })).toBeNull();
    await user.click(button("Ya lo borré"));
    await tick();
    expect(heading("Tu servidor ya no está")).toHaveFocus();
  });
});
