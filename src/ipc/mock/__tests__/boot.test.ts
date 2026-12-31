import { afterEach, describe, expect, it } from "vitest";
import { api } from "../../commands";
import { bootMock } from "../boot";

describe("mock backend: the address picks the settings it starts with", () => {
  afterEach(() => {
    window.history.replaceState(null, "", "/");
    // It remembers the address between reloads.
    window.localStorage.clear();
  });

  it.each([
    ["/", "system", "system"],
    ["/?theme=dark&lang=en", "dark", "en"],
    ["/?theme=light&lang=es", "light", "es"],
    ["/?theme=neon&lang=fr", "system", "system"],
  ])("%s", async (address, mode, language) => {
    window.history.replaceState(null, "", address);
    const backend = bootMock();
    const settings = await api.settingsGet();
    expect(settings.theme.mode).toBe(mode);
    expect(settings.language).toBe(language);
    backend.dispose();
  });

  it.each([
    ["/?telegram=on&api=on", "on"],
    ["/?telegram=on&api=refused", "refused"],
    ["/?telegram=on", "off"],
    // There is no API without a bot.
    ["/?api=on", "off"],
  ])("%s", async (address, state) => {
    window.history.replaceState(null, "", address);
    const backend = bootMock();
    expect((await api.telegramStatus()).api).toBe(state);
    backend.dispose();
  });

  it.each([
    ["/", { state: { kind: "none" }, signsIn: false }],
    ["/?rooms=ready", { state: { kind: "ready", outdated: false } }],
    ["/?rooms=outdated&cloudflare=button", { state: { outdated: true }, signsIn: true }],
    ["/?rooms=bogus", { state: { kind: "none" } }],
  ])("%s", async (address, server) => {
    window.history.replaceState(null, "", address);
    const backend = bootMock();
    expect(await api.roomServer()).toMatchObject(server);
    backend.dispose();
  });

  it.each([
    ["/", 0],
    ["/?albums=some", 4],
    ["/?albums=many", 14],
    ["/?albums=bogus", 0],
  ])("%s", async (address, albums) => {
    window.history.replaceState(null, "", address);
    const backend = bootMock();
    expect(await api.albumsList()).toHaveLength(albums);
    backend.dispose();
  });
});
