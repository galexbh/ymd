// Singing in the running app, without a microphone; `turns.test.tsx` has one. The player, the screen
// and the fake program share the clock: the real one, that the tests move by hand.
import { act, fireEvent, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { calls, renderApp } from "../../../app/__tests__/harness";
import { api } from "../../../ipc/commands";
import type { SingOrder, SingRequest } from "../../../ipc/types";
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

const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms).then(() => {}));
const stage = () => screen.getByTestId("sing");
const phase = () => stage().dataset.phase;
const line = () => screen.getByTestId("sing-line");
const key = (name: string) => fireEvent.keyDown(document.activeElement!, { key: name });

async function open(title = "Taller Kirie - Noche de papel") {
  vi.spyOn(document, "hidden", "get").mockImplementation(() => hidden);
  const { be } = await renderApp({ clock: "real", karaoke: "songs", route: "karaoke" });
  act(() => useSinging.getState().choose({ scored: false }));
  const song = await screen.findByRole("button", { name: new RegExp(`^${title}`) });
  vi.useFakeTimers();
  fireEvent.click(song);
  fireEvent.click(screen.getByRole("button", { name: "Empezar" }));
  const orders = () => calls(be, "karaoke_order").map((c) => c.args!.order as SingOrder);
  return { be, orders, did: () => orders().map((order) => order.do) };
}

/** Until the song plays: it opens, «3, 2, 1», and the order. */
async function start(title?: string) {
  const app = await open(title);
  await wait(300 + 3 * 600 + 50);
  expect(phase()).toBe("playing");
  return app;
}

describe("Cantar", () => {
  it("takes the whole window, counts and starts by itself", async () => {
    const { did } = await open();
    await wait(0);
    expect(phase()).toBe("opening");
    // The lyrics are there before the program, and would be under the notice.
    expect(screen.getByText("Abriendo la canción")).toBeInTheDocument();
    expect(screen.queryByTestId("sing-line")).toBeNull();
    expect(screen.queryByRole("navigation", { name: "Secciones" })).toBeNull();
    expect(stage()).toHaveFocus();
    expect(stage()).toHaveAccessibleName("Cantar Taller Kirie - Noche de papel");
    await wait(300);
    expect(phase()).toBe("counting");
    for (const n of ["3", "2", "1"]) {
      expect(screen.getByText(n)).toBeInTheDocument();
      await wait(600);
    }
    expect(phase()).toBe("playing");
    expect(did()).toEqual(["play"]);
  });

  it("shows the line that goes and the next one, and paints the words", async () => {
    await start();
    expect(line()).toHaveTextContent("Estanocheelpapelsedespierta");
    expect(screen.getByTestId("sing-next")).toHaveTextContent("y la luna nos viene a escuchar");
    expect(screen.getByText(/^Entra en 5 s$/)).toBeInTheDocument();
    await wait(5000);
    expect(screen.queryByText(/^Entra en/)).toBeNull();
    const words = [...line().children] as HTMLElement[];
    const painted = words.map((word) => Number(word.style.getPropertyValue("--done")));
    expect(painted[0]).toBeGreaterThan(0);
    expect(painted[words.length - 1]).toBe(0);
    await wait(4400);
    expect(screen.getByTestId("sing-next")).toHaveTextContent("doblo un miedo");
    expect(screen.getByText(/^0:09 de 1:02$/)).toBeInTheDocument();
  });

  it("marks the whole line where the words have no times", async () => {
    await start("Lado B - Cinta azul");
    await wait(4700);
    const words = [...line().children] as HTMLElement[];
    expect(words.map((word) => word.style.getPropertyValue("--done"))).toEqual(
      words.map(() => "1.000"),
    );
  });

  it("moves the lyrics when the sound arrives late, and remembers it", async () => {
    const { did } = await start();
    await wait(5000);
    const painted = () =>
      Number((line().firstElementChild as HTMLElement).style.getPropertyValue("--done"));
    const before = painted();
    expect(before).toBeGreaterThan(0);
    const moved = screen.getByTestId("sing-lag");
    expect(moved).toHaveTextContent("A tiempo");
    const later = screen.getByRole("button", { name: "Atrasar la letra" });
    for (let i = 0; i < 3; i++) fireEvent.click(later);
    expect(moved).toHaveTextContent("0,15 s después");
    expect(painted()).toBeLessThan(before);
    for (let i = 0; i < 4; i++) {
      fireEvent.click(screen.getByRole("button", { name: "Adelantar la letra" }));
    }
    expect(moved).toHaveTextContent("0,05 s antes");
    const kept = JSON.parse(localStorage.getItem("ymd.karaokeSinging")!) as { lags: object };
    expect(kept.lags).toEqual({ "out:headset": -50 });
    // Nobody told the program: only what is drawn changes.
    expect(did().filter((what) => what !== "alive")).toEqual(["play"]);

    act(() => useSinging.getState().setLag(1000));
    expect(later).toBeDisabled();
  });

  it("space pauses from the volume", async () => {
    await start();
    await wait(6000);
    act(() => screen.getByRole("slider", { name: "Música" }).focus());
    key(" ");
    await wait(50);
    expect(phase()).toBe("paused");
  });

  it("Space stops it and goes on after counting, and what was sung stays", async () => {
    const { did } = await start();
    await wait(6000);
    key(" ");
    await wait(50);
    expect(phase()).toBe("paused");
    const resume = screen.getByRole("button", { name: "Seguir" });
    expect(resume).toHaveFocus();
    const at = screen.getByText(/ de 1:02$/).textContent;
    await wait(5000);
    expect(screen.getByText(/ de 1:02$/)).toHaveTextContent(at!);

    fireEvent.click(resume);
    expect(phase()).toBe("counting");
    expect(stage()).toHaveFocus();
    // Changing one's mind while it counts.
    key(" ");
    await wait(2000);
    expect(phase()).toBe("paused");
    fireEvent.click(screen.getByRole("button", { name: "Seguir" }));
    await wait(1900);
    expect(phase()).toBe("playing");
    expect(did().filter((what) => what === "play")).toHaveLength(2);
  });

  it("goes back to the start when asked", async () => {
    const { orders } = await start();
    await wait(6000);
    fireEvent.click(screen.getByTestId("sing-pause"));
    await wait(50);
    fireEvent.click(screen.getByRole("button", { name: "Empezar de nuevo" }));
    await wait(1900);
    expect(phase()).toBe("playing");
    expect(orders()).toContainEqual({ do: "seek", ms: 0 });
    expect(screen.getByText("0:00 de 1:02")).toBeInTheDocument();
  });

  it("Escape leaves, and closes the program", async () => {
    const { be, did } = await start();
    key("Escape");
    await wait(0);
    expect(screen.queryByTestId("sing")).toBeNull();
    expect(screen.getByRole("heading", { name: "Karaoke" })).toHaveFocus();
    expect(did().slice(-1)).toEqual(["stop"]);
    expect(be.snapshot().karaoke.sing).toBeNull();
    // Without a screen, nobody says a word.
    const before = did().length;
    await wait(5000);
    expect(did()).toHaveLength(before);
  });

  it("leaves nothing open when it is closed before the program answers", async () => {
    const { be, did } = await open();
    act(() => useNav.getState().navigate("catalog"));
    await wait(1000);
    expect(did().every((what) => what === "stop")).toBe(true);
    expect(be.snapshot().karaoke.sing).toBeNull();
  });

  it("says that somebody is there while what it needs to play opens", async () => {
    // Bluetooth headphones can take longer than the two seconds that the program waits for a word.
    const send = api.karaokeOrder;
    const said: string[] = [];
    vi.spyOn(api, "karaokeOrder").mockImplementation(async (runId, order) => {
      said.push(order.do);
      if (order.do !== "play") return send(runId, order);
      setTimeout(() => void send(runId, order), 2600);
      return true;
    });
    const alive = () => said.filter((what) => what === "alive").length;
    await open();
    await wait(300 + 3 * 600 + 50);
    expect(said.slice(-1)).toEqual(["play"]);
    await wait(2500);
    expect(phase()).toBe("counting");
    expect(alive()).toBe(3);
    await wait(200);
    expect(phase()).toBe("playing");
    // Whoever changes their mind before it plays is no longer there.
    fireEvent.click(screen.getByRole("button", { name: "Pausa" }));
    await wait(50);
    fireEvent.click(screen.getByRole("button", { name: "Seguir" }));
    await wait(3 * 600 + 1000);
    expect(phase()).toBe("counting");
    key("Escape");
    const before = alive();
    await wait(5000);
    expect(alive()).toBe(before);
  });

  it("says that somebody is there only while it plays in view", async () => {
    const { did } = await start();
    const alive = () => did().filter((what) => what === "alive").length;
    await wait(4000);
    expect(alive()).toBe(5);
    expect(phase()).toBe("playing");
    hide(true);
    await wait(50);
    expect(did().slice(-1)).toEqual(["pause"]);
    await wait(5000);
    expect(alive()).toBe(5);
    hide(false);
    await wait(50);
    // It waits for whoever comes back.
    expect(phase()).toBe("paused");
  });

  it("waits in pause when the window was hidden and the page did not know", async () => {
    await open();
    await wait(300 + 2 * 600);
    vi.spyOn(api, "karaokeOrder").mockResolvedValueOnce(false);
    await wait(600 + 50);
    expect(phase()).toBe("paused");
    fireEvent.click(screen.getByRole("button", { name: /^Seguir/ }));
    await wait(3 * 600 + 50);
    expect(phase()).toBe("playing");
  });

  it("a song that leaves the list gives the window back", async () => {
    await start();
    act(() => useKaraoke.setState({ songs: [] }));
    expect(screen.queryByTestId("sing")).toBeNull();
    expect(screen.getByRole("navigation", { name: "Secciones" })).toBeInTheDocument();
  });

  it("a long pause closes the program, and it goes on where it was", async () => {
    const { be } = await start();
    await wait(6000);
    key(" ");
    await wait(31_000);
    const { runId } = be.snapshot().karaoke.sing!;
    expect(be.snapshot().karaoke.sing!.phase).toBe("ended");
    expect(phase()).toBe("paused");
    fireEvent.click(screen.getByRole("button", { name: "Seguir" }));
    await wait(2300);
    expect(phase()).toBe("playing");
    const asked = calls(be, "karaoke_sing").map((c) => (c.args!.request as SingRequest).after);
    expect(asked).toEqual([null, runId]);
    expect(screen.getByText(/^0:06 de/)).toBeInTheDocument();
  });

  it("without speakers it says so, and stops counting", async () => {
    const { be } = await start();
    await wait(1000);
    act(() => be.karaoke.interrupt("output"));
    expect(phase()).toBe("paused");
    expect(screen.getByText(/^No hay salida de sonido/)).toBeInTheDocument();
  });

  it("a program that breaks can be opened again", async () => {
    const { be } = await start();
    act(() => be.karaoke.interrupt("error"));
    expect(phase()).toBe("failed");
    expect(screen.getByText("Karaoke se detuvo por un error")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Reintentar" }));
    await wait(2300);
    expect(phase()).toBe("playing");
  });

  it("a song that is damaged only leads back", async () => {
    vi.spyOn(api, "karaokeLyrics").mockRejectedValue({ code: "song_damaged", detail: "no file" });
    await open();
    await wait(400);
    expect(phase()).toBe("failed");
    expect(screen.queryByRole("button", { name: "Reintentar" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Volver a Karaoke" }));
    expect(screen.queryByTestId("sing")).toBeNull();
  });

  it("at the end it can be sung again", async () => {
    const { be } = await start();
    await wait(62_500);
    expect(phase()).toBe("over");
    expect(screen.getByRole("button", { name: "Otra canción" })).toHaveFocus();
    const opened = calls(be, "karaoke_sing").length;
    fireEvent.click(screen.getByRole("button", { name: "Otra vez" }));
    await wait(2300);
    expect(phase()).toBe("playing");
    expect(calls(be, "karaoke_sing")).toHaveLength(opened + 1);
    expect(screen.getByText("0:00 de 1:02")).toBeInTheDocument();
  });

  it("the volumes are remembered, and dragging does not flood the program", async () => {
    const { be, orders } = await start();
    const voice = screen.getByRole("slider", { name: "Voz original" });
    expect(voice).toHaveValue("20");
    for (const value of ["25", "30", "35", "40"]) fireEvent.change(voice, { target: { value } });
    await wait(200);
    expect(orders().filter((order) => order.do === "volume")).toEqual([
      { do: "volume", music: 0.8, voice: 0.25 },
      { do: "volume", music: 0.8, voice: 0.4 },
    ]);
    key("Escape");
    await wait(0);
    fireEvent.click(screen.getByRole("button", { name: /^Taller Kirie/ }));
    fireEvent.click(screen.getByRole("button", { name: "Empezar" }));
    await wait(400);
    expect(calls(be, "karaoke_sing").slice(-1)[0].args!.request).toMatchObject({
      music: 0.8,
      voice: 0.4,
    });
  });

  describe("the key", () => {
    const tone = () => screen.getByTestId("song-key");
    const press = (name: string, times = 1) => {
      for (let i = 0; i < times; i++) fireEvent.click(screen.getByRole("button", { name }));
    };

    it("changes while it goes on where it was", async () => {
      const { be, did } = await start();
      await wait(6000);
      const at = be.snapshot().karaoke.sing!.ms;
      press("Bajar el tono", 2);
      expect(tone()).toHaveTextContent("2 semitonos más bajo");
      await wait(100);
      const { sounds, sing } = be.snapshot().karaoke;
      expect(sounds).toBe(-2);
      expect(sing!.ms - at).toBeLessThan(300);
      expect(phase()).toBe("playing");
      expect(did().filter((what) => what !== "alive")).toEqual(["play"]);
      expect(calls(be, "karaoke_sing")).toHaveLength(1);
    });

    it("changes in pause without going on, and the song goes on in it", async () => {
      const { be } = await start();
      await wait(6000);
      key(" ");
      await wait(50);
      press("Subir el tono");
      await wait(200);
      expect(phase()).toBe("paused");
      expect(be.snapshot().karaoke.sounds).toBe(1);
      press("Seguir");
      await wait(1900);
      expect(phase()).toBe("playing");
      expect(tone()).toHaveTextContent("+1");
    });

    it("is the last one when it opens again after a long pause", async () => {
      const { be } = await start();
      await wait(6000);
      key(" ");
      await wait(31_000);
      press("Bajar el tono", 3);
      await wait(100);
      expect(be.snapshot().karaoke.sounds).toBe(0);
      press("Seguir");
      await wait(2300);
      expect(phase()).toBe("playing");
      expect(be.snapshot().karaoke.sounds).toBe(-3);
    });

    it("what can't be saved goes back, and is said over the song", async () => {
      const { be } = await start();
      be.karaoke.setKeyFails("unknown");
      press("Bajar el tono");
      await wait(100);
      expect(tone()).toHaveTextContent(/^Original$/);
      expect(phase()).toBe("playing");
      const told = screen.getByText("No se guardó el tono").closest("[aria-live]");
      // Above: the bar is below.
      expect(told).toHaveAttribute("data-high");
    });

    it("with the mouse, Space is still the pause", async () => {
      await start();
      const button = screen.getByRole("button", { name: "Bajar el tono" });
      // The browser gives the focus to what is pressed, unless it is told not to.
      expect(fireEvent.mouseDown(button)).toBe(false);
      fireEvent.click(button);
      expect(stage()).toHaveFocus();
      key(" ");
      await wait(50);
      expect(phase()).toBe("paused");
    });
  });

  it("without the original voice there is one volume, and no points for anybody", async () => {
    const { be, orders } = await open("Gato en Casa - Ventana al sur");
    act(() => useSinging.getState().choose({ scored: true }));
    await wait(300 + 3 * 600 + 50);
    expect(phase()).toBe("playing");
    // What the separator took for a voice is of the music, and sounds with it.
    const asked = calls(be, "karaoke_sing")[0].args!.request;
    expect(asked).toMatchObject({ music: 0.8, voice: 0.8, turn: null });
    expect(calls(be, "karaoke_notes")).toHaveLength(0);
    expect(screen.queryByTestId("sing-points")).toBeNull();
    expect(screen.queryByRole("slider", { name: "Voz original" })).toBeNull();
    fireEvent.change(screen.getByRole("slider", { name: "Música" }), { target: { value: "50" } });
    expect(orders().slice(-1)).toEqual([{ do: "volume", music: 0.5, voice: 0.5 }]);
    // The one of the voice is for the songs that have it.
    expect(useKaraoke.getState().volume).toEqual({ music: 0.5, voice: 0.2 });
  });

  it("the lyrics can be read whole by a screen reader", async () => {
    await start();
    expect(screen.getByRole("heading", { name: "Letra" })).toBeInTheDocument();
    expect(screen.getByText("hasta que el sol nos venga a apagar")).toBeInTheDocument();
  });
});
