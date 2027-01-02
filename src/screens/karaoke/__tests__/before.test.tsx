// What is chosen before singing, in the running app. A microphone that is being tried closes unless it
// is told that somebody is there, so for that both share the real clock, moved by hand.
import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { calls, renderApp, type Harness } from "../../../app/__tests__/harness";
import { api } from "../../../ipc/commands";
import type { MockBackendOptions } from "../../../ipc/mock";
import type { KaraokeSong, SingOrder, SingRequest, SoundCheckRequest } from "../../../ipc/types";
import { useKaraoke } from "../../../store/karaoke";
import { useNav } from "../../../store/nav";
import { useSinging } from "../../../store/singing";

let hidden = false;
const hide = (on: boolean) => {
  hidden = on;
  act(() => void document.dispatchEvent(new Event("visibilitychange")));
};

afterEach(() => {
  vi.restoreAllMocks();
  localStorage.clear();
  hidden = false;
});

const press = (name: string) => fireEvent.click(screen.getByRole("button", { name }));

async function before(
  title = "Taller Kirie - Noche de papel",
  ready: (app: Harness) => void = () => {},
  options: MockBackendOptions = {},
) {
  vi.spyOn(document, "hidden", "get").mockImplementation(() => hidden);
  const app = await renderApp({ karaoke: "songs", route: "karaoke", ...options });
  ready(app);
  const { itemId } = app.be.snapshot().karaoke.songs.find((song) => song.title === title)!;
  let { tick } = app;
  if (options.clock === "real") {
    vi.useFakeTimers();
    tick = (ms) => act(() => vi.advanceTimersByTimeAsync(ms!).then(() => {}));
  }
  act(() => useNav.getState().openSong("before", itemId));
  await tick(0);
  const check = () => app.be.snapshot().karaoke.check;
  const orders = () => calls(app.be, "karaoke_order").map((c) => (c.args!.order as SingOrder).do);
  const start = () => app.user.click(screen.getByRole("button", { name: "Empezar" }));
  const sung = () => calls(app.be, "karaoke_sing").map((c) => c.args!.request as SingRequest);
  return { ...app, tick, check, orders, start, sung };
}
const names = () =>
  screen.getAllByRole("textbox", { name: /^Nombre de quien canta/ }) as HTMLInputElement[];
const microphone = () => screen.getByRole("combobox", { name: "Micrófono" });

const tone = () => screen.getByTestId("song-key");

describe("Antes de cantar", () => {
  it("says what the song is and the best marks", async () => {
    await before();
    expect(screen.getByRole("heading", { name: "Antes de cantar" })).toHaveFocus();
    const song = screen.getByRole("region", { name: "Taller Kirie - Noche de papel" });
    expect(song).toHaveTextContent("1:02");
    const marks = within(song).getAllByRole("term");
    expect(marks.map((mark) => mark.parentElement!.textContent)).toEqual([
      "Fácil6\u202f420Luis",
      "Normal8\u202f169Ana",
    ]);
  });

  it("without marks it says so, and leads to the lyrics", async () => {
    const { user } = await before("Lado B - Cinta azul");
    expect(screen.getByText("Todavía nadie la ha cantado con puntos.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Revisar la letra" }));
    expect(screen.getByRole("list", { name: "Letra" })).toBeInTheDocument();
  });

  it("each one writes their name, and the next song knows them", async () => {
    const { user, start, sung, tick } = await before();
    expect(names()).toHaveLength(1);
    expect(names()[0]).toHaveAttribute("placeholder", "Cantante 1");
    expect(screen.queryByRole("button", { name: /^Quitar a/ })).toBeNull();
    await user.type(names()[0], "Ana");
    await user.click(screen.getByRole("button", { name: "Agregar a alguien" }));
    expect(names()[1]).toHaveFocus();
    await user.keyboard("Luis");
    await user.click(screen.getByRole("button", { name: "Agregar a alguien" }));
    await user.click(screen.getByRole("button", { name: "Agregar a alguien" }));
    // Four are the most.
    expect(screen.queryByRole("button", { name: "Agregar a alguien" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Quitar a Cantante 4" }));
    expect(names()[2]).toHaveFocus();
    await user.click(screen.getByRole("button", { name: "Quitar a Cantante 3" }));
    await start();
    await tick(0);
    expect(sung()[0].turn).toMatchObject({ name: "Ana", difficulty: "normal", microphone: null });

    await user.keyboard("{Escape}");
    await user.click(screen.getByRole("button", { name: /^Lado B/ }));
    expect(names().map((one) => one.value)).toEqual(["Ana", "Luis"]);
    await user.click(screen.getByRole("button", { name: "Quitar a Ana" }));
    expect(names()[0]).toHaveFocus();
    await user.click(screen.getByRole("button", { name: "Agregar a Ana" }));
    expect(names()[1]).toHaveFocus();
    expect(names().map((one) => one.value)).toEqual(["Luis", "Ana"]);
  });

  it("Enter in a name starts, as in any form", async () => {
    const { user, sung, tick } = await before();
    await user.type(names()[0], "Ana{Enter}");
    await tick(0);
    expect(screen.getByTestId("sing")).toBeInTheDocument();
    expect(sung()).toHaveLength(1);
  });

  it("each one has a character, that comes back with their name", async () => {
    const { user, start, sung } = await before();
    await user.type(names()[0], "Ana");
    const pick = () => screen.getByRole("button", { name: /^Personaje de Ana/ });
    expect(pick()).toHaveAccessibleName("Personaje de Ana: Kiri");
    await user.click(pick());
    await user.click(screen.getByRole("radio", { name: "Amate" }));
    await user.click(screen.getByRole("button", { name: "Listo" }));
    expect(pick()).toHaveAccessibleName("Personaje de Ana: Amate");
    await user.click(screen.getByRole("button", { name: "Agregar a alguien" }));
    // Nobody has written their name yet, and there is somebody to see.
    expect(screen.getByRole("button", { name: "Personaje de Cantante 2: Kiri" })).toBeVisible();
    await start();
    expect(useSinging.getState().looks).toEqual({ Ana: "amate" });
    // ymd is not told: it is only for the eyes.
    expect(JSON.stringify(sung())).not.toContain("amate");
  });

  it("the stage can be left out, and it is remembered", async () => {
    const { user, start } = await before();
    const stage = () => screen.getByRole("button", { name: /^Escenario: / });
    expect(stage()).toHaveAccessibleName("Escenario: Teatro de papel. Cambiarlo");
    await user.click(stage());
    await user.click(screen.getByRole("radio", { name: "Sin escenario" }));
    await user.click(screen.getByRole("button", { name: "Listo" }));
    expect(stage()).toHaveAccessibleName("Escenario: Sin escenario. Cambiarlo");
    await start();
    expect(screen.queryByTestId("stage")).toBeNull();
    expect(useSinging.getState().stage).toBe(false);
  });

  it("how hard it is goes with the turn", async () => {
    const { user, start, sung, tick } = await before();
    expect(screen.getByText("Perdona desafinar un poco.")).toBeInTheDocument();
    await user.click(screen.getByRole("radio", { name: "Difícil" }));
    expect(screen.getByText("Cada nota tiene que sonar casi exacta.")).toBeInTheDocument();
    await start();
    await tick(0);
    expect(sung()[0].turn).toMatchObject({ difficulty: "hard" });
  });
});

describe("a song without the original voice", () => {
  it("says so, and asks for nothing that is only for the points", async () => {
    const { be, check, start, sung, tick } = await before("Gato en Casa - Ventana al sur");
    await tick(500);
    const about = "Esta versión no trae la voz original";
    expect(screen.getByText(about)).toBeInTheDocument();
    expect(screen.getByText(/^Se canta con la letra, sin puntos/)).toBeInTheDocument();
    for (const role of ["textbox", "combobox", "radiogroup", "meter", "slider"]) {
      expect(screen.queryByRole(role), role).toBeNull();
    }
    expect(screen.queryByRole("button", { name: "Probar retraso" })).toBeNull();
    expect(screen.queryByRole("heading", { name: "Mejores marcas" })).toBeNull();
    // Nor is any microphone opened to try it.
    expect(calls(be, "karaoke_check")).toHaveLength(0);
    expect(check()).toBeNull();
    await start();
    await tick(0);
    expect(sung()[0].turn).toBeNull();
    // The choices are still there for the next song.
    expect(useSinging.getState().scored).toBe(true);
  });

  it("is not stopped by devices that can't be read", async () => {
    const { start, sung, tick } = await before("Gato en Casa - Ventana al sur", () =>
      vi
        .spyOn(api, "karaokeDevices")
        .mockRejectedValue({ code: "karaoke_failed", detail: "no answer" }),
    );
    expect(screen.queryByRole("alert")).toBeNull();
    await start();
    await tick(0);
    expect(sung()).toHaveLength(1);
  });
});

describe("the microphone", () => {
  it("shows how loud it hears, and closes with the screen", async () => {
    const { check, tick, orders } = await before(undefined, undefined, { clock: "real" });
    const level = screen.getByRole("meter", { name: "Qué tan fuerte te oye" });
    expect(screen.getByText("Abriendo el micrófono")).toBeInTheDocument();
    await tick(250);
    expect(screen.getByText(/^Canta un poco/)).toBeInTheDocument();
    expect(level).toHaveAttribute("aria-valuenow", "0");
    await tick(3000);
    expect(screen.getByText("Te oye bien.")).toBeInTheDocument();
    expect(Number(level.getAttribute("aria-valuenow"))).toBeGreaterThan(20);
    expect(check()).toMatchObject({ kind: "level", phase: "running" });
    press("Volver a Karaoke");
    await tick(0);
    expect(check()).toBeNull();
    expect(orders().slice(-1)).toEqual(["stop"]);
  });

  it("leaves nothing open when the screen goes before it answers", async () => {
    let answer = () => {};
    const { check, tick } = await before(undefined, () => {
      const real = api.karaokeCheck;
      vi.spyOn(api, "karaokeCheck").mockImplementation(async (request) => {
        await new Promise<void>((resolve) => (answer = resolve));
        return real(request);
      });
    });
    act(() => useNav.getState().navigate("catalog"));
    answer();
    await tick(500);
    expect(check()).toBeNull();
  });

  it("closes when nobody looks, and opens again", async () => {
    const { be, check, tick } = await before();
    await tick(500);
    hide(true);
    await tick(0);
    expect(check()).toBeNull();
    expect(screen.getByRole("meter")).toHaveAttribute("aria-valuenow", "0");
    hide(false);
    await tick(500);
    expect(check()).toMatchObject({ phase: "running" });
    expect(calls(be, "karaoke_check")).toHaveLength(2);
  });

  it("another one can be chosen, or none", async () => {
    const { be, user, tick, start, sung, check } = await before();
    const options = within(microphone()).getAllByRole("option");
    expect(options.map((one) => one.textContent)).toEqual([
      "El del sistema: Micrófono (Audífonos con cable)",
      "Micrófono (Audífonos con cable)",
      "Micrófono integrado",
      "Sin micrófono, sin puntos",
    ]);
    await user.selectOptions(microphone(), "Micrófono integrado");
    await tick(0);
    expect(calls(be, "karaoke_check").slice(-1)[0].args).toEqual({
      request: { kind: "level", microphone: "mic:laptop", clean: true },
    });
    await user.selectOptions(microphone(), "Sin micrófono, sin puntos");
    await tick(0);
    expect(check()).toBeNull();
    // Nothing that is only for the points.
    expect(screen.queryByRole("textbox")).toBeNull();
    expect(screen.queryByRole("radiogroup", { name: "Dificultad" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Probar retraso" })).toBeNull();
    await start();
    await tick(0);
    expect(sung()[0].turn).toBeNull();
  });

  it("without any, it is sung without points", async () => {
    const { be, user, tick, start, sung } = await before(undefined, ({ be }) =>
      be.karaoke.setDevices({ microphones: [] }),
    );
    expect(microphone()).toHaveDisplayValue("Sin micrófono, sin puntos");
    expect(screen.getByText(/^No hay ningún micrófono conectado/)).toBeInTheDocument();
    be.karaoke.setDevices({ microphones: [{ id: "mic:new", name: "Otro", default: true }] });
    await user.click(screen.getByRole("button", { name: "Intentar otra vez" }));
    await tick(0);
    expect(microphone()).toHaveDisplayValue("El del sistema: Otro");
    be.karaoke.setDevices({ microphones: [] });
    await act(() => useSinging.getState().loadDevices());
    await start();
    await tick(0);
    expect(sung()[0].turn).toBeNull();
  });

  it("one that the system does not allow says what to do, and can be tried again", async () => {
    const { be, user, tick } = await before(undefined, ({ be }) =>
      be.karaoke.setMicrophoneFails("permission"),
    );
    await tick(300);
    expect(screen.getByText("El sistema no deja usar el micrófono")).toBeInTheDocument();
    expect(screen.getByText(/Privacidad y seguridad, Micrófono/)).toBeInTheDocument();
    be.karaoke.setMicrophoneFails(null);
    await user.click(screen.getByRole("button", { name: "Intentar otra vez" }));
    expect(microphone()).toHaveFocus();
    await tick(300);
    expect(screen.getByRole("meter")).toBeInTheDocument();
    expect(screen.queryByText("El sistema no deja usar el micrófono")).toBeNull();
  });

  it("devices that can't be read can be read again", async () => {
    const read = vi.spyOn(api, "karaokeDevices");
    const { user, tick } = await before(undefined, () =>
      read.mockRejectedValue({ code: "karaoke_failed", detail: "no answer" }),
    );
    const retry = screen.getByRole("button", { name: "Reintentar" });
    read.mockRestore();
    await user.click(retry);
    await tick(0);
    expect(screen.queryByRole("button", { name: "Reintentar" })).toBeNull();
    expect(within(microphone()).getAllByRole("option")).toHaveLength(4);
  });
});

describe("Reducir ruido", () => {
  const noise = () => screen.getByRole("switch", { name: /^Reducir ruido/ });
  const checks = (be: Harness["be"]) =>
    calls(be, "karaoke_check").map((call) => call.args!.request as SoundCheckRequest);

  it("is on, and the level is opened again when it changes", async () => {
    const { be, tick, check, sung } = await before(undefined, undefined, { clock: "real" });
    await tick(500);
    expect(noise()).toBeChecked();
    expect(noise()).toHaveAccessibleDescription("Quita el ventilador y otros ruidos que no paran.");
    expect(checks(be)).toEqual([{ kind: "level", microphone: null, clean: true }]);
    const first = check()!.runId;
    noise().focus();
    fireEvent.click(noise());
    await tick(0);
    expect(noise()).not.toBeChecked();
    expect(noise()).toHaveFocus();
    expect(screen.getByText("Abriendo el micrófono")).toBeInTheDocument();
    expect(checks(be).slice(1)).toEqual([{ kind: "level", microphone: null, clean: false }]);
    await tick(500);
    expect(check()).toMatchObject({ kind: "level", phase: "running" });
    expect(check()!.runId).not.toBe(first);
    press("Empezar");
    await tick(0);
    expect(sung()[0].turn).toMatchObject({ microphone: null, clean: false });
  });

  it("is of each microphone, and comes back with it", async () => {
    const { user, tick } = await before();
    await user.click(noise());
    await user.selectOptions(microphone(), "Micrófono integrado");
    await tick(0);
    expect(noise()).toBeChecked();
    // The one that the system uses, by its name.
    await user.selectOptions(microphone(), "Micrófono (Audífonos con cable)");
    expect(noise()).not.toBeChecked();
    press("Volver a Karaoke");
    await tick(0);
    fireEvent.click(screen.getByRole("button", { name: /^Lado B/ }));
    expect(noise()).not.toBeChecked();
  });

  it("is not there without a microphone", async () => {
    const { user } = await before();
    await user.selectOptions(microphone(), "Sin micrófono, sin puntos");
    expect(screen.queryByRole("switch")).toBeNull();
    await user.selectOptions(microphone(), "Micrófono integrado");
    expect(noise()).toBeEnabled();
  });

  it("is not there when none is connected, nor without the original voice", async () => {
    const { be } = await before(undefined, ({ be }) => be.karaoke.setDevices({ microphones: [] }));
    expect(screen.queryByRole("switch")).toBeNull();
    const { itemId } = be.snapshot().karaoke.songs.find((song) => !song.hasVoice)!;
    be.karaoke.setDevices({ microphones: [{ id: "mic:new", name: "Otro", default: true }] });
    await act(() => useSinging.getState().loadDevices());
    expect(noise()).toBeChecked();
    act(() => useNav.getState().openSong("before", itemId));
    expect(screen.queryByRole("switch")).toBeNull();
  });

  it("can't be changed until ymd knows which microphone it is", async () => {
    const read = vi.spyOn(api, "karaokeDevices");
    const { user, tick } = await before(undefined, () =>
      read.mockRejectedValue({ code: "karaoke_failed", detail: "no answer" }),
    );
    expect(noise()).toBeChecked();
    expect(noise()).toBeDisabled();
    read.mockRestore();
    await user.click(screen.getByRole("button", { name: "Reintentar" }));
    await tick(0);
    expect(noise()).toBeEnabled();
  });

  it("does not change how the delay is measured", async () => {
    const { be, tick } = await before(undefined, undefined, { clock: "real" });
    for (const _ of ["on", "off"]) {
      press("Probar retraso");
      press("Hacer sonar los tonos");
      await tick(100);
      expect(checks(be).slice(-1)).toEqual([{ kind: "delay", microphone: null, clean: false }]);
      expect(be.snapshot().karaoke.clean).toBe(false);
      press("Cancelar");
      await tick(0);
      fireEvent.click(noise());
      await tick(0);
    }
  });

  it("in English", async () => {
    await before(undefined, undefined, { settings: { language: "en" } });
    expect(screen.getByRole("switch", { name: /^Reduce noise/ })).toHaveAccessibleDescription(
      "Takes out the fan and other noises that never stop.",
    );
  });
});

describe("Probar retraso", () => {
  const ask = () => {
    press("Probar retraso");
    return screen.getByRole("dialog", { name: "Probar retraso" });
  };

  it("waits for a click, plays the tones and remembers the delay for these devices", async () => {
    const { check, tick, sung } = await before(undefined, undefined, { clock: "real" });
    await tick(500);
    const dialog = ask();
    await tick(0);
    // Two would not share the microphone, and nobody asked for tones yet.
    expect(check()).toBeNull();
    expect(within(dialog).getByRole("button", { name: "Hacer sonar los tonos" })).toHaveFocus();
    press("Hacer sonar los tonos");
    await tick(3000);
    expect(check()).toMatchObject({ kind: "delay", phase: "running" });
    const bar = within(dialog).getByRole("progressbar", { name: "Buscando los tonos" });
    expect(Number(bar.getAttribute("aria-valuenow"))).toBeGreaterThan(20);
    await tick(4000);
    expect(within(dialog).getByText(/^El retraso es de 137 ms/)).toBeInTheDocument();
    expect(useSinging.getState().delays).toEqual({ "mic:headset|out:headset": 137 });
    press("Listo");
    await tick(500);
    // The level comes back.
    expect(check()).toMatchObject({ kind: "level", phase: "running" });
    press("Empezar");
    await tick(0);
    expect(sung()[0].turn).toMatchObject({ delay: 137 });
  });

  it("with headphones it says how to do it by ear", async () => {
    const { tick } = await before(undefined, ({ be }) => be.karaoke.setDelay(null), {
      clock: "real",
    });
    const dialog = ask();
    press("Hacer sonar los tonos");
    await tick(7000);
    expect(within(dialog).getByText("El micrófono no oyó los tonos")).toBeInTheDocument();
    expect(within(dialog).getByText(/muévela con las flechas/)).toBeInTheDocument();
    expect(useSinging.getState().delays).toEqual({});
    expect(within(dialog).getByRole("button", { name: "Probar otra vez" })).toBeEnabled();
  });

  it("the tones stop with the window, and don't come back by themselves", async () => {
    const { check, tick } = await before(undefined, undefined, { clock: "real" });
    ask();
    press("Hacer sonar los tonos");
    await tick(1000);
    hide(true);
    await tick(0);
    expect(check()).toBeNull();
    hide(false);
    await tick(1000);
    expect(check()).toBeNull();
    press("Hacer sonar los tonos");
    await tick(1000);
    expect(check()).toMatchObject({ kind: "delay" });
  });
});

describe("the key", () => {
  const lower = () => press("Bajar el tono");
  const higher = () => press("Subir el tono");
  const saved = (be: Harness["be"], title = "Taller Kirie - Noche de papel") =>
    be.snapshot().karaoke.songs.find((song) => song.title === title)!.key;
  const asked = (be: Harness["be"]) =>
    calls(be, "karaoke_set_key").map((call) => call.args!.key as number);

  it("goes a semitone at a time, says it with words, and is remembered", async () => {
    const { be, tick } = await before();
    const group = screen.getByRole("group", { name: "Tono" });
    expect(within(group).getByRole("status")).toBe(tone());
    expect(tone()).toHaveTextContent(/^Original$/);
    lower();
    expect(tone()).toHaveTextContent("1 semitono más bajo");
    lower();
    expect(tone()).toHaveTextContent("−2");
    expect(tone()).toHaveTextContent("2 semitonos más bajo");
    // What is only a sign is not for who listens.
    expect(within(tone()).getByText("−2")).toHaveAttribute("aria-hidden", "true");
    await tick(100);
    expect(saved(be)).toBe(-2);
    for (let i = 0; i < 3; i++) higher();
    expect(tone()).toHaveTextContent("+1");
    expect(tone()).toHaveTextContent("1 semitono más alto");
    await tick(100);
    expect(saved(be)).toBe(1);

    press("Volver a Karaoke");
    await tick(0);
    fireEvent.click(screen.getByRole("button", { name: /^Taller Kirie/ }));
    expect(tone()).toHaveTextContent("+1");
    press("Volver a Karaoke");
    await tick(0);
    fireEvent.click(screen.getByRole("button", { name: /^Los de Abril/ }));
    expect(tone()).toHaveTextContent(/^Original$/);
  });

  it("every tap counts, and only the last one stays", async () => {
    const { be, tick } = await before();
    for (let i = 0; i < 5; i++) lower();
    expect(tone()).toHaveTextContent("−5");
    await tick(200);
    expect(tone()).toHaveTextContent("−5");
    expect(saved(be)).toBe(-5);
    // Those in between were never asked for.
    expect(asked(be)).toEqual([-1, -5]);
  });

  it("stops at six without losing the focus", async () => {
    const { be, user, tick } = await before();
    const button = screen.getByRole("button", { name: "Subir el tono" });
    button.focus();
    for (let i = 0; i < 8; i++) await user.keyboard("{Enter}");
    expect(tone()).toHaveTextContent("+6");
    expect(button).toHaveFocus();
    expect(button).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByRole("button", { name: "Bajar el tono" })).not.toHaveAttribute(
      "aria-disabled",
    );
    await tick(200);
    expect(saved(be)).toBe(6);
    lower();
    expect(button).not.toHaveAttribute("aria-disabled");
  });

  it("goes back to what was saved, and says so without speaking of downloads", async () => {
    const { be, tick } = await before();
    lower();
    await tick(100);
    be.karaoke.setKeyFails("unknown");
    lower();
    lower();
    expect(tone()).toHaveTextContent("−3");
    await tick(100);
    expect(tone()).toHaveTextContent("−1");
    expect(saved(be)).toBe(-1);
    expect(screen.getAllByText("No se guardó el tono")).toHaveLength(1);
    expect(screen.getByText("Prueba otra vez en un momento.")).toBeInTheDocument();
    expect(screen.queryByText(/descarga/)).toBeNull();
    // Trying again takes what it said away.
    be.karaoke.setKeyFails(null);
    lower();
    expect(screen.queryByText("No se guardó el tono")).toBeNull();
    await tick(100);
    expect(saved(be)).toBe(-2);
  });

  it("a list of songs that comes late does not bring the old one back", async () => {
    const { tick } = await before();
    let answer: (songs: KaraokeSong[]) => void = () => {};
    const old = useKaraoke.getState().songs!;
    vi.spyOn(api, "karaokeSongs").mockReturnValueOnce(new Promise((done) => (answer = done)));
    const reading = useKaraoke.getState().loadSongs();
    lower();
    await tick(100);
    await act(async () => {
      answer(structuredClone(old));
      await reading;
    });
    expect(tone()).toHaveTextContent("−1");
  });

  it("is also there without the original voice", async () => {
    const { be, tick } = await before("Gato en Casa - Ventana al sur");
    higher();
    await tick(100);
    expect(tone()).toHaveTextContent("+1");
    expect(saved(be, "Gato en Casa - Ventana al sur")).toBe(1);
  });

  it("in English", async () => {
    await before("Taller Kirie - Noche de papel", () => {}, {
      settings: { language: "en" },
    });
    const group = screen.getByRole("group", { name: "Key" });
    fireEvent.click(within(group).getByRole("button", { name: "Lower the key" }));
    expect(tone()).toHaveTextContent("1 semitone lower");
    fireEvent.click(within(group).getByRole("button", { name: "Lower the key" }));
    expect(tone()).toHaveTextContent("2 semitones lower");
  });
});
