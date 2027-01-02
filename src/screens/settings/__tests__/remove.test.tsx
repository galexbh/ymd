import { act, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { calls, renderApp } from "../../../app/__tests__/harness";
import type { MockPlatform } from "../../../ipc/mock/fixtures";

async function openDialog(options: Parameters<typeof renderApp>[0] = {}) {
  const app = await renderApp({ route: "settings", section: "advanced", ...options });
  await app.user.click(screen.getByTestId("remove-ymd"));
  await app.tick(0);
  return { ...app, dialog: await screen.findByRole("dialog", { name: "Quitar ymd" }) };
}

describe("Ajustes → Avanzado: Quitar ymd", () => {
  it("says what goes and what stays before anything does", async () => {
    const { be, user, tick, dialog } = await openDialog({ karaoke: "songs" });
    const [goes, stays] = within(dialog).getAllByRole("list");
    expect(goes).toHaveTextContent(/Herramientas y add-ons.*[MG]iB/);
    expect(goes).toHaveTextContent(/Canciones y personajes.*MiB/);
    expect(goes).toHaveTextContent(/Catálogo, cookies y ajustes.*MiB/);
    expect(goes).toHaveTextContent("Cuentas y claves guardadas");
    const there = be.snapshot().history.filter((h) => h.exists).length;
    expect(stays).toHaveTextContent(`Tus ${there} descargas, en sus carpetas`);
    // the safe answer is the one at hand
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toHaveFocus();
    expect(calls(be, "remove_everything")).toHaveLength(0);

    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await tick(0);
    expect(screen.queryByRole("dialog", { name: "Quitar ymd" })).toBeNull();
    expect(be.snapshot().handedOver).toBe(false);
  });

  it("says what nobody but the person can delete", async () => {
    const { dialog } = await openDialog({ rooms: { server: "ready" }, telegram: "on" });
    expect(within(dialog).getByText("Tu servidor de salas sigue en Cloudflare")).toBeVisible();
    expect(within(dialog).getByText(/Cantar en línea → Mi servidor de salas/)).toBeVisible();
    expect(within(dialog).getByText(/envía \/deletebot a BotFather/)).toBeVisible();
  });

  it("without songs nor downloads it does not count them", async () => {
    const { dialog } = await openDialog({ scenario: "first-run" });
    const [goes, stays] = within(dialog).getAllByRole("list");
    expect(goes).not.toHaveTextContent("Canciones y personajes");
    expect(stays).toHaveTextContent("Tus descargas, en sus carpetas");
    expect(within(dialog).queryByText(/Cloudflare/)).toBeNull();
    expect(within(dialog).queryByText(/Telegram/)).toBeNull();
  });

  it.each<[MockPlatform, string, RegExp]>([
    ["windows", "Abrir el desinstalador", /se abre su desinstalador/],
    ["macos", "Borrar y cerrar ymd", /arrastra ymd de Aplicaciones a la Papelera/],
    ["linux", "Borrar y cerrar ymd", /quita el paquete con sudo apt remove ymd/],
  ])("on %s it says what comes next", async (platform, button, next) => {
    const { be, user, tick, dialog } = await openDialog({ platform });
    expect(dialog).toHaveTextContent(next);
    await user.click(within(dialog).getByRole("button", { name: button }));
    await tick(0);
    expect(be.snapshot().handedOver).toBe(true);
    // the window does not say what goes: it is not its business
    expect(calls(be, "remove_everything")[0]?.args ?? {}).toEqual({});
  });

  it("if it cannot begin, it says so and ymd goes on", async () => {
    const { be, user, tick, dialog } = await openDialog();
    act(() => be.setRemovalFails("uninstall.exe: access denied"));
    await user.click(within(dialog).getByTestId("remove-confirm"));
    await tick(0);
    expect(within(dialog).getByText("No se pudo empezar")).toBeInTheDocument();
    expect(within(dialog).getByText(/access denied/)).toBeInTheDocument();
    expect(within(dialog).getByTestId("remove-confirm")).toBeEnabled();
  });
});
