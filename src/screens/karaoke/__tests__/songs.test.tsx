// The section: when it is there, its songs, and taking one away.
import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { calls, choose, openMore, renderApp } from "../../../app/__tests__/harness";
import { api } from "../../../ipc/commands";
import { useDeps } from "../../../store/deps";
import { useKaraoke } from "../../../store/karaoke";
import { useNav } from "../../../store/nav";

const songs = () => screen.findByTestId("karaoke-songs");
const names = async () =>
  within(await songs())
    .getAllByRole("button", { name: /^(?!Más acciones)/ })
    .map((one) => one.querySelector("[title]")!.textContent);

afterEach(() => void vi.restoreAllMocks());

describe("the section", () => {
  it("is not in the side panel until the add-on is installed", async () => {
    const { be, user } = await renderApp({ scenario: "ready" });
    expect(screen.queryByTestId("nav-karaoke")).toBeNull();
    // Nor does it take the shortcut of the section after it.
    await user.keyboard("{Control>}4{/Control}");
    expect(useNav.getState().route).toBe("deps");
    // Nobody asks about songs that can't exist.
    expect(calls(be, "karaoke_sing")).toHaveLength(0);
    act(() => useNav.getState().navigate("karaoke"));
    expect(screen.getByText("Falta Karaoke")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Abrir Add-ons" }));
    expect(useNav.getState().route).toBe("addons");
  });

  it("asks to be updated when it goes with another version of ymd", async () => {
    const { be, user, tick } = await renderApp({ karaoke: "songs", route: "karaoke" });
    await songs();
    const report = await api.depsReport(false);
    const deps = report.deps.map((d) => (d.id === "karaoke" ? { ...d, updateAvailable: true } : d));
    act(() => useDeps.getState().setReport({ ...report, deps }));
    expect(screen.getByText("Karaoke tiene una versión nueva")).toBeInTheDocument();
    expect(screen.queryByTestId("karaoke-songs")).toBeNull();
    expect(screen.queryByRole("button", { name: "Cantar en línea" })).toBeNull();

    await user.click(screen.getByRole("button", { name: "Actualizar" }));
    await tick(60_000);
    expect(calls(be, "deps_install").map((c) => c.args!.id)).toEqual(["karaoke"]);
    expect(await names()).toHaveLength(6);
  });

  it("comes after the Catálogo, with its own shortcut", async () => {
    const { user } = await renderApp({ karaoke: "songs", route: "queue" });
    const nav = screen.getByRole("navigation", { name: "Secciones" });
    const order = within(nav)
      .getAllByRole("button")
      .map((one) => one.dataset.testid);
    expect(order.indexOf("nav-karaoke")).toBe(order.indexOf("nav-catalog") + 1);
    await user.keyboard("{Control>}4{/Control}");
    expect(useNav.getState().route).toBe("karaoke");
    await user.keyboard("{Control>}5{/Control}");
    expect(useNav.getState().route).toBe("deps");
  });

  it("without songs, says where they come from", async () => {
    const { user } = await renderApp({ scenario: "complete", route: "karaoke" });
    expect(await screen.findByText("Todavía no hay canciones")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Ir al Catálogo" }));
    expect(useNav.getState().route).toBe("catalog");
  });

  it("«Agregar canción» leads to the Catálogo and says what to do there", async () => {
    const { user } = await renderApp({ karaoke: "songs", route: "karaoke" });
    await user.click(screen.getByRole("button", { name: "Agregar canción" }));
    expect(useNav.getState().route).toBe("catalog");
    expect(screen.getByText("Elige Cantar en el menú ⋯ de una canción")).toBeInTheDocument();
  });

  it("can be read again when it could not be read", async () => {
    const read = vi.spyOn(api, "karaokeSongs");
    read.mockRejectedValue({ code: "storage", detail: "busy" });
    const { user } = await renderApp({ karaoke: "songs", route: "karaoke" });
    const retry = await screen.findByRole("button", { name: "Reintentar" });
    read.mockRestore();
    await user.click(retry);
    expect(await names()).toHaveLength(6);
    expect(screen.queryByRole("button", { name: "Reintentar" })).toBeNull();
  });
});

describe("a song", () => {
  it("opens at once, or its lyrics if nobody looked at them", async () => {
    const { user } = await renderApp({ karaoke: "songs", route: "karaoke" });
    expect((await names())[0]).toBe("Dos Manos - Grulla (video oficial)");
    await user.click(screen.getByRole("button", { name: /^Dos Manos.*Falta revisar la letra/ }));
    expect(screen.getByRole("heading", { name: "Revisar la letra" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Volver a Karaoke" }));
    await user.click(
      screen.getByRole("button", { name: /^Taller Kirie.*1:02.*mejor marca 8.169/ }),
    );
    expect(screen.getByRole("heading", { name: "Antes de cantar" })).toHaveFocus();
  });

  it("can be sung before looking at its lyrics", async () => {
    const app = await renderApp({ karaoke: "songs", route: "karaoke" });
    await songs();
    const menu = await openMore(app, "Dos Manos - Grulla (video oficial)");
    const items = within(menu).getAllByRole("menuitem");
    expect(items.map((item) => item.textContent)).toEqual([
      "Revisar la letra",
      "Cantar",
      "Quitar de Karaoke",
    ]);
    await app.user.click(items[1]);
    expect(screen.getByTestId("before-singing")).toBeInTheDocument();
  });

  it("leaves Karaoke and stays in the Catálogo", async () => {
    const app = await renderApp({ karaoke: "songs", route: "karaoke" });
    await songs();
    const title = "Los de Abril - Cometa roja";
    await choose(app, title, "Quitar de Karaoke");
    let dialog = screen.getByRole("dialog", { name: "¿Quitar de Karaoke?" });
    expect(dialog).toHaveTextContent("La canción sigue en el Catálogo");
    expect(dialog).not.toHaveTextContent("ya no está en el disco");
    await app.user.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    expect(await names()).toContain(title);

    await choose(app, title, "Quitar de Karaoke");
    dialog = screen.getByRole("dialog", { name: "¿Quitar de Karaoke?" });
    await app.user.click(within(dialog).getByRole("button", { name: "Quitar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(await names()).not.toContain(title);
    expect(screen.getByRole("button", { name: "Agregar canción" })).toHaveFocus();
    expect(app.be.snapshot().history.some((item) => item.title === title)).toBe(true);
  });

  it("warns that it can't be prepared again when its file is gone", async () => {
    const app = await renderApp({ karaoke: "songs", route: "karaoke" });
    await songs();
    await choose(app, "Lado B - Cinta azul", "Quitar de Karaoke");
    const dialog = screen.getByRole("dialog", { name: "¿Quitar de Karaoke?" });
    expect(dialog).toHaveTextContent("ya no está en el disco");
    vi.spyOn(api, "karaokeRemove").mockRejectedValue({ code: "storage", detail: "in use" });
    await app.user.click(within(dialog).getByRole("button", { name: "Quitar" }));
    expect(await within(dialog).findByText("in use")).toBeInTheDocument();
  });

  it("leaves with its entry of the catalog, even while it is on screen", async () => {
    const { be, tick } = await renderApp({ karaoke: "songs", route: "karaoke" });
    await songs();
    const { itemId } = useKaraoke.getState().songs![2];
    act(() => useNav.getState().openSong("lyrics", itemId));
    await screen.findByRole("list", { name: "Letra" });
    await act(() => api.historyDelete(itemId).then(() => {}));
    await tick(0);
    expect(await names()).toHaveLength(5);
    expect(be.snapshot().karaoke.songs).toHaveLength(5);
  });
});
