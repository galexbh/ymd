import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { api } from "../../../ipc/commands";
import type { AlbumChoice, EnqueueRequest } from "../../../ipc/types";
import { calls, pasteLink, renderApp, type Harness } from "../../../app/__tests__/harness";

const VIDEO = "https://www.youtube.com/watch?v=abcdef12345";
const PLAYLIST = "https://www.youtube.com/playlist?list=PLstudy02";
const LIST = "Mix de estudio — Study Session Vol. 2";

const select = () => screen.getByRole<HTMLSelectElement>("combobox", { name: "Álbum" });
const options = () =>
  within(select())
    .getAllByRole("option")
    .map((option) => option.textContent);
const chosen = () => select().selectedOptions[0].textContent;
const dialog = () => screen.getByRole("dialog", { name: "Nuevo álbum" });

async function card(h: Harness, url: string) {
  pasteLink(url);
  await h.tick(0);
  await screen.findByTestId("accession-card");
  await waitFor(() => expect(options()).toContain("Familia"));
}

async function open(url: string) {
  const h = await renderApp({ albums: "some" });
  await card(h, url);
  return h;
}

async function name({ user }: Harness, text: string) {
  await user.selectOptions(select(), "Nuevo álbum…");
  await user.type(within(dialog()).getByRole("textbox", { name: "Nombre" }), text);
  await user.click(within(dialog()).getByRole("button", { name: "Usar" }));
}

/** Downloads what is in the card, and says for which album. */
async function download({ be, user, tick }: Harness): Promise<AlbumChoice | null> {
  await user.click(screen.getByRole("button", { name: "Descargar" }));
  await tick(0);
  const [req] = calls(be, "enqueue")
    .slice(-1)
    .map((c) => c.args!.req as EnqueueRequest);
  return req.album;
}

const albums = async () => (await api.albumsList()).map((a) => [a.name, a.count]);

afterEach(() => vi.restoreAllMocks());

describe("«Álbum» in the card of a link", () => {
  it("offers those that there are, in the order of the language, and none to begin", async () => {
    const h = await open(VIDEO);
    expect(options()).toEqual([
      "Ninguno",
      "Curso de cocina",
      "Documentales",
      "Familia",
      "Para cantar",
      "Nuevo álbum…",
    ]);
    expect(chosen()).toBe("Ninguno");
    // They arrive after the card, that is said when it appears.
    expect(select().closest("[aria-live]")).toHaveAttribute("aria-live", "off");
    expect(await download(h)).toBeNull();
  });

  it("the file goes in the album by itself", async () => {
    const h = await open(VIDEO);
    await h.user.selectOptions(select(), "Familia");
    expect(chosen()).toBe("Familia");
    const [family] = (await api.albumsList()).filter((a) => a.name === "Familia");
    expect(await download(h)).toEqual({ id: family.id });
    await h.tick(60_000);
    expect(await albums()).toContainEqual(["Familia", family.count + 1]);
  });

  it("begins without an album in each link", async () => {
    const h = await open(VIDEO);
    await h.user.selectOptions(select(), "Familia");
    await download(h);
    await card(h, "https://vimeo.com/76979871");
    expect(chosen()).toBe("Ninguno");

    // Another link in the place of this one, also the same one again.
    for (const url of [VIDEO, VIDEO]) {
      await h.user.selectOptions(select(), "Familia");
      await card(h, url);
      expect(chosen()).toBe("Ninguno");
    }
    expect(await download(h)).toBeNull();
  });

  it("a link from the browser has no album either", async () => {
    const h = await open(VIDEO);
    await h.user.selectOptions(select(), "Familia");
    act(() => h.be.simulateOpenUrl("https://www.youtube.com/watch?v=browser00001"));
    await h.tick(0);
    await h.user.click(screen.getByRole("button", { name: "Usar" }));
    await h.tick(0);
    await screen.findByTestId("accession-card");
    expect(chosen()).toBe("Ninguno");
    expect(await download(h)).toBeNull();
  });

  it("several links have no album", async () => {
    const h = await open(VIDEO);
    await h.user.selectOptions(select(), "Familia");
    pasteLink(`${VIDEO}\n${PLAYLIST}`);
    await h.tick(0);
    await h.user.click(await screen.findByRole("button", { name: /^Encolar 2/ }));
    await h.tick(0);
    const reqs = calls(h.be, "enqueue").map((c) => c.args!.req as EnqueueRequest);
    expect(reqs.map((req) => req.album)).toEqual([null, null]);
  });
});

describe("a new album for a download", () => {
  it("a list can make one with its name, and it is there with the first file", async () => {
    const h = await open(PLAYLIST);
    expect(options()[1]).toBe(`Nuevo: ${LIST}`);
    expect(chosen()).toBe("Ninguno");
    await h.user.selectOptions(select(), `Nuevo: ${LIST}`);
    expect(await download(h)).toEqual({ name: LIST });
    expect((await albums()).map(([name]) => name)).not.toContain(LIST);
    await h.tick(300_000);
    expect(await albums()).toContainEqual([LIST, 12]);

    // From then on it is one more.
    await card(h, PLAYLIST);
    await waitFor(() => expect(options()).toContain(LIST));
    expect(options()).not.toContain(`Nuevo: ${LIST}`);
  });

  it("a video offers no name of its own", async () => {
    await open(VIDEO);
    expect(options().filter((option) => option!.startsWith("Nuevo:"))).toEqual([]);
  });

  it.each([
    ["..\\..\\x --exec", "Nuevo: ..\\..\\x --exec"],
    ["Mix\u202e\u0007\n de\u200b <b>Ana</b>", "Nuevo: Mix de <b>Ana</b>"],
    ["$t(common.cancel) {{count}}", "Nuevo: $t(common.cancel) {{count}}"],
    ["lista ".repeat(1000), `Nuevo: ${"lista ".repeat(10).trimEnd()}`],
  ])("shows the name of a stranger as text: %j", async (title, option) => {
    const h = await renderApp({ albums: "some" });
    const probe = await api.probe(PLAYLIST);
    vi.spyOn(api, "probe").mockResolvedValue({ ...probe, title });
    await card(h, PLAYLIST);
    expect(options()[1]).toBe(option);
    await h.user.selectOptions(select(), within(select()).getAllByRole("option")[1]);
    expect(await download(h)).toEqual({ name: option.slice("Nuevo: ".length) });
  });

  it("offers no name with nothing to read", async () => {
    const h = await renderApp({ albums: "some" });
    const probe = await api.probe(PLAYLIST);
    vi.spyOn(api, "probe").mockResolvedValue({ ...probe, title: " \u202e\u200b " });
    await card(h, PLAYLIST);
    expect(options()[1]).toBe("Curso de cocina");
  });

  it("the person can give the name, and nothing is made until there is a file", async () => {
    const h = await open(VIDEO);
    await name(h, "  Mi   canal ");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(select()).toHaveFocus();
    expect(chosen()).toBe("Nuevo: Mi canal");
    expect(calls(h.be, "album_create")).toEqual([]);
    expect(await download(h)).toEqual({ name: "Mi canal" });
    await h.tick(60_000);
    expect(await albums()).toContainEqual(["Mi canal", 1]);
  });

  it("asks for something to read, and leaving it changes nothing", async () => {
    const h = await open(PLAYLIST);
    await h.user.selectOptions(select(), "Familia");
    await name(h, "   ");
    expect(within(dialog()).getByText("Escribe un nombre")).toBeInTheDocument();
    await h.user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(select()).toHaveFocus();
    expect(chosen()).toBe("Familia");
  });

  it("the name of one that is there is that one", async () => {
    const h = await open(VIDEO);
    await name(h, "FAMILIA");
    expect(chosen()).toBe("Familia");
    expect(options().filter((option) => /familia/i.test(option!))).toEqual(["Familia"]);
    await download(h);
    await h.tick(60_000);
    expect(await albums()).toHaveLength(4);
  });
});
