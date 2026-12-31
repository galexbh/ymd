// The albums of the simulated catalog behave like those of `history/albums.rs`.
import { describe, expect, it, vi } from "vitest";
import { api, toCommandError } from "../../commands";
import { EVT_KARAOKE_SONGS, type AlbumChoice, type HistoryItem } from "../../types";
import { installMockBackend } from "../index";

const all = { search: null, kind: null, album: null, limit: 100, offset: 0 };
const page = async (over = {}) => (await api.historyQuery({ ...all, ...over })).items;
const change = (itemIds: number[], add: number[], remove: number[] = []) =>
  api.albumItemsChange({ itemIds, add, remove });

async function fails(command: Promise<unknown>): Promise<string> {
  return command.then(
    () => "it worked",
    (e: unknown) => toCommandError(e).code,
  );
}

const LIST = "https://www.youtube.com/playlist?list=PLstudy02";

/** Asks for three of a list, for an album. */
const enqueue = (album: AlbumChoice | null, url = LIST) =>
  api.enqueue({
    url,
    presetId: "best",
    playlistItems: [1, 2, 3],
    outputDir: null,
    videoPassword: null,
    twofactor: null,
    title: "Una",
    thumbnail: null,
    clip: null,
    album,
  });

const counts = async () => (await api.albumsList()).map((a) => [a.name, a.count]);

describe("mock backend — the album of a download", () => {
  it("is made with the first file, and shared by those that ask for the same name", async () => {
    const be = installMockBackend({ clock: "manual" });
    const canceled = await enqueue({ name: "Mix" });
    await api.jobCancel(canceled.id);
    expect(await counts()).toEqual([]);
    await enqueue({ name: "Mix" });
    await enqueue({ name: " mix\u202e " }, `${LIST}b`);
    expect(await counts()).toEqual([]);
    await be.manualClock.advanceAsync(300_000);
    // Whichever has its first file before the other gives it its capital letters.
    expect(await counts()).toEqual([[expect.stringMatching(/^mix$/i), 6]]);
  });

  it("is the one it was from its first file on: renamed, deleted, and with ymd closed", async () => {
    for (const [change, after] of [
      // The simulated one begins the list again: its first file is there twice.
      [(id: number) => api.albumRename(id, "Estudio"), [["Estudio", 4]]],
      [(id: number) => api.albumDelete(id), []],
    ] as const) {
      const be = installMockBackend({ clock: "manual" });
      const { id } = await enqueue({ name: "Mix" });
      while ((await counts()).length === 0) await be.manualClock.advanceAsync(250);
      const [mix] = await api.albumsList();
      await change(mix.id);
      be.simulateRestart();
      expect(await api.jobsPending()).toMatchObject([{ album: { id: mix.id } }]);
      await api.jobsResume([id]);
      await be.manualClock.advanceAsync(300_000);
      expect(await counts()).toEqual(after);
    }
  });

  it("is left out when there is no room, and says it", async () => {
    const be = installMockBackend({ clock: "manual" });
    for (let n = 0; n < 500; n++) await api.albumCreate(`${n}`);
    await enqueue({ name: "Mix" });
    await be.manualClock.advanceAsync(300_000);
    expect(await api.jobsList()).toMatchObject([{ stage: "done", noAlbum: true, notFiled: false }]);
    expect((await page()).slice(0, 3).map((h) => h.albums)).toEqual([[], [], []]);
    expect(await fails(enqueue({ name: " \u202e" }))).toBe("album_name_invalid");
  });
});

describe("mock backend — albums", () => {
  it("counts what is in each one, with the cover of the newest", async () => {
    installMockBackend();
    const { id } = await api.albumCreate("  Una \n lista\u202e ");
    expect(await api.albumsList()).toEqual([{ id, name: "Una lista", count: 0, cover: null }]);
    const items = (await page()).filter((h) => h.thumbnail).slice(0, 3);
    await change([...items.map((h) => h.id), 9999], [id]);
    expect(await api.albumsList()).toMatchObject([{ count: 3, cover: items[0].thumbnail }]);
    await change([items[0].id], [], [id, 77]);
    expect(await api.albumsList()).toMatchObject([{ count: 2, cover: items[1].thumbnail }]);
  });

  it("filters with the rest, and an entry says where it is", async () => {
    installMockBackend({ albums: "some" });
    const [cooking] = (await api.albumsList()).filter((a) => a.name === "Curso de cocina");
    const items = await page({ album: cooking.id });
    expect(items).toHaveLength(cooking.count);
    expect(items.every((h) => h.albums.includes(cooking.id))).toBe(true);
    expect(await page({ album: cooking.id, search: "pan" })).toHaveLength(1);
    expect(await page({ album: cooking.id, kind: "audio" })).toEqual([]);
    expect(await page({ album: 99 })).toEqual([]);
  });

  it("takes no name twice, nor one with nothing to read", async () => {
    installMockBackend();
    const one = await api.albumCreate("Canción");
    const two = await api.albumCreate("Dos");
    for (const same of ["canción", " CANCIÓN "]) {
      expect(await fails(api.albumCreate(same))).toBe("album_name_taken");
      expect(await fails(api.albumRename(two.id, same))).toBe("album_name_taken");
    }
    for (const nothing of ["", " \n", "\u200b"]) {
      expect(await fails(api.albumCreate(nothing))).toBe("album_name_invalid");
    }
    await api.albumRename(one.id, "CANCIÓN");
    expect(await fails(api.albumRename(99, "Tres"))).toBe("album_gone");
    const long = await api.albumCreate("ñ".repeat(80));
    expect(long.name).toBe("ñ".repeat(60));
  });

  it("changes everything or nothing", async () => {
    installMockBackend({ albums: "some" });
    const [album] = await api.albumsList();
    const [item] = await page();
    const before = await api.albumsList();
    expect(await fails(change([item.id], [album.id, 99]))).toBe("album_gone");
    expect(await api.albumsList()).toEqual(before);
  });

  it("says the albums of what is there, and takes 500 at most", async () => {
    installMockBackend({ albums: "some" });
    const [item] = await page();
    expect(await api.albumsOf([item.id, 9999])).toEqual([{ id: item.id, albums: item.albums }]);
    const many = Array.from({ length: 501 }, (_, n) => n);
    expect(await fails(api.albumsOf(many))).toBe("unknown");
    expect(await fails(change(many, []))).toBe("unknown");
    expect(await fails(change([], many))).toBe("unknown");
    expect(await fails(change([], [], many))).toBe("unknown");
  });

  it("puts the files of the person in an album, if it is there", async () => {
    const be = installMockBackend({ albums: "some" });
    const heard = vi.fn();
    be.setEmitter((event) => event === EVT_KARAOKE_SONGS && heard());
    const [album] = await api.albumsList();
    const added = await api.filesAdd(album.id);
    expect(added?.album).toBe(album.id);
    expect(added?.items.map((h) => h.albums)).toEqual([[album.id], [album.id]]);
    const other = await api.albumCreate("Otro");
    // What is new can't be a song yet.
    expect(heard).not.toHaveBeenCalled();
    const again = await api.filesAdd(other.id);
    expect(heard).toHaveBeenCalledTimes(1);
    expect(again?.already.map((h) => h.albums)).toEqual([
      [album.id, other.id],
      [album.id, other.id],
    ]);
    expect((await api.filesAdd(99))?.album).toBeNull();
    expect((await api.filesAdd(null))?.album).toBeNull();
    expect((await page())[0].albums).toEqual([album.id, other.id]);
  });

  it("stops at 500", async () => {
    installMockBackend();
    for (let n = 0; n < 500; n++) await api.albumCreate(`${n}`);
    expect(await fails(api.albumCreate("más"))).toBe("too_many_albums");
  });

  it("keeps the entries of an album that is deleted, and an album without entries", async () => {
    installMockBackend({ albums: "some" });
    const albums = await api.albumsList();
    const total = (await page()).length;
    await api.albumDelete(albums[0].id);
    const items = await page();
    expect(items).toHaveLength(total);
    expect(items.some((h) => h.albums.includes(albums[0].id))).toBe(false);
    await api.historyClear();
    expect((await api.albumsList()).map((a) => a.count)).toEqual([0, 0, 0]);
  });

  it("a song says which ones it is in, and Karaoke hears that they change", async () => {
    const be = installMockBackend({ karaoke: "songs", albums: "some" });
    const heard = vi.fn();
    be.setEmitter((event) => event === EVT_KARAOKE_SONGS && heard());
    const albums = await api.albumsList();
    const idOf = (name: string) => albums.find((album) => album.name === name)!.id;
    const [sing, family] = [idOf("Para cantar"), idOf("Familia")];
    const song = async () =>
      (await api.karaokeSongs()).find((one) => one.title === "Los de Abril - Cometa roja")!;
    const { itemId, albums: before } = await song();
    expect(before).toEqual([sing]);
    await change([itemId], [family]);
    expect((await song()).albums).toEqual([sing, family].sort((a, b) => a - b));
    expect(heard).toHaveBeenCalledTimes(1);
    await api.albumDelete(sing);
    expect((await song()).albums).toEqual([family]);
    expect(heard).toHaveBeenCalledTimes(2);
  });

  it("downloading again keeps the albums", async () => {
    const be = installMockBackend({ clock: "manual" });
    const download = async (): Promise<HistoryItem> => {
      await api.enqueue({
        url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
        presetId: "best",
        playlistItems: null,
        outputDir: null,
        videoPassword: null,
        twofactor: null,
        title: "Una",
        thumbnail: null,
        clip: null,
        album: null,
      });
      await be.manualClock.advanceAsync(120_000);
      return (await page())[0];
    };
    // The second one gets the id in its name, because there is another file with it.
    await download();
    const old = await download();
    const { id } = await api.albumCreate("Mía");
    await change([old.id], [id]);
    const again = await download();
    expect(again.filepath).toBe(old.filepath);
    expect(again.id).not.toBe(old.id);
    expect(again.albums).toEqual([id]);
  });
});
