// Singing in the whole screen, in the running app: the ways into it and out of it, and what hides
// when nobody touches anything. The clock is the real one, that the tests move by hand.
import { act, fireEvent, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { calls, renderApp, type Harness } from "../../../app/__tests__/harness";
import { api } from "../../../ipc/commands";
import { useFullScreen } from "../../../store/fullScreen";
import { useKaraoke } from "../../../store/karaoke";
import { useNav } from "../../../store/nav";
import { useSinging } from "../../../store/singing";
import { REST_MS } from "../useWholeScreen";

afterEach(() => {
  vi.restoreAllMocks();
  localStorage.clear();
});

const wait = (ms = 0) => act(() => vi.advanceTimersByTimeAsync(ms).then(() => {}));
const stage = () => screen.getByTestId("sing");
const phase = () => stage().dataset.phase;
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const whole = () => stage().dataset.whole === "true";
const rests = () => stage().dataset.rests === "true";
const leaveButton = () => button(/^Salir(Esc)?$/);
/** What the window was asked for. */
const asked = (be: Harness["be"]) => calls(be, "full_screen").map((one) => one.args!.on);
const move = (screenX: number) => fireEvent.mouseMove(stage(), { screenX, screenY: 300 });

async function key(name: string, more: KeyboardEventInit = {}) {
  fireEvent.keyDown(document.activeElement!, { key: name, ...more });
  await wait();
}

/** Until the song plays, with those who sing. */
async function sing(cast: string[] = ["Ana"]) {
  const { be } = await renderApp({ clock: "real", karaoke: "songs", route: "karaoke" });
  act(() => useSinging.setState({ cast }));
  const song = await screen.findByRole("button", { name: /^Taller Kirie/ });
  vi.useFakeTimers();
  fireEvent.click(song);
  await wait();
  fireEvent.click(button("Empezar"));
  await wait(300 + 3 * 600 + 50);
  expect(phase()).toBe("playing");
  return be;
}

async function goTo(be: Harness["be"], ms: number) {
  const { runId } = be.snapshot().karaoke.sing!;
  await act(() => api.karaokeOrder(runId, { do: "seek", ms }).then(() => {}));
  await wait(200);
}
async function toTheEnd(be: Harness["be"]) {
  await goTo(be, 60_000);
  await wait(2000);
}

describe("the ways into the whole screen and out of it", () => {
  it("the button takes the window there and back", async () => {
    const be = await sing();
    expect(button("Pantalla completa")).toHaveAccessibleDescription("Pantalla completa F");
    expect(screen.getByRole("group", { name: "Ventana" })).toBeInTheDocument();
    expect(leaveButton()).toHaveTextContent("SalirEsc");
    const strip = screen.getByRole("heading", { level: 1 }).closest("header")!;
    expect(strip).toHaveAttribute("data-tauri-drag-region", "deep");

    button("Pantalla completa").focus();
    fireEvent.click(button("Pantalla completa"));
    await wait();
    expect(asked(be)).toEqual([true]);
    expect(whole()).toBe(true);
    // Dragged or closed from here, it would be another window.
    expect(screen.queryByRole("group", { name: "Ventana" })).toBeNull();
    expect(strip).not.toHaveAttribute("data-tauri-drag-region");
    expect(leaveButton()).toHaveTextContent(/^Salir$/);
    // Space has to pause, and not to press it again.
    expect(stage()).toHaveFocus();

    fireEvent.click(button("Salir de pantalla completa"));
    await wait();
    expect(asked(be)).toEqual([true, false]);
    expect(whole()).toBe(false);
    expect(screen.getByRole("group", { name: "Ventana" })).toBeInTheDocument();
  });

  it.each(["f", "F", "F11"])("the key %s does the same", async (name) => {
    const be = await sing();
    await key(name);
    expect(whole()).toBe(true);
    // Held down it is still one press.
    await key(name, { repeat: true });
    expect(whole()).toBe(true);
    await key(name);
    expect(whole()).toBe(false);
    expect(asked(be)).toEqual([true, false]);
    expect(phase()).toBe("playing");
  });

  it("other keys with F are not for it", async () => {
    const be = await sing();
    await key("f", { ctrlKey: true });
    await key("f", { altKey: true });
    await key("f", { metaKey: true });
    expect(asked(be)).toEqual([]);
  });

  it("Escape leaves the whole screen first, and then the song", async () => {
    const be = await sing();
    await key("f");
    await key("Escape");
    expect(whole()).toBe(false);
    expect(phase()).toBe("playing");
    // The same press, held down.
    await key("Escape", { repeat: true });
    expect(phase()).toBe("playing");
    await key("Escape");
    expect(screen.queryByTestId("sing")).toBeNull();
    expect(asked(be)).toEqual([true, false]);
  });

  it("the keys are of a dialog while it is over the song", async () => {
    const be = await sing();
    await key("f");
    await key("?");
    expect(screen.getByRole("dialog", { name: "Atajos de teclado" })).toBeInTheDocument();
    await key("f");
    await key("Escape");
    expect(screen.queryByRole("dialog", { name: "Atajos de teclado" })).toBeNull();
    expect(whole()).toBe(true);
    expect(asked(be)).toEqual([true]);
  });

  it("the system can do it by itself", async () => {
    const be = await sing();
    await key("f");
    act(() => be.simulateFullScreen(false));
    expect(whole()).toBe(false);
    expect(phase()).toBe("playing");
    act(() => be.simulateFullScreen(true));
    expect(whole()).toBe(true);
    await key("Escape");
    expect(asked(be)).toEqual([true, false]);
    expect(phase()).toBe("playing");
  });

  it("when the window can't, the song goes on as it was", async () => {
    await sing();
    vi.spyOn(api, "fullScreen").mockRejectedValueOnce({ code: "unknown", detail: "no window" });
    await key("f");
    expect(whole()).toBe(false);
    expect(useFullScreen.getState().asked).toBe(false);
    await key("Escape");
    expect(screen.queryByTestId("sing")).toBeNull();
  });
});

describe("how long it lasts", () => {
  it("goes on between turns, in the results and with «Otra vez»", async () => {
    const be = await sing(["Ana", "Luis"]);
    await key("f");
    await toTheEnd(be);
    expect(screen.getByRole("group", { name: "Le toca a Luis" })).toBeInTheDocument();
    expect(whole()).toBe(true);
    fireEvent.click(button("Empezar"));
    await wait(2300);
    await toTheEnd(be);
    expect(screen.getByRole("group", { name: "Resultados" })).toBeInTheDocument();
    expect(whole()).toBe(true);
    fireEvent.click(button("Otra vez"));
    await wait(2300);
    expect(phase()).toBe("playing");
    expect(whole()).toBe(true);
    expect(asked(be)).toEqual([true]);
  });

  it.each<[string, (be: Harness["be"]) => void]>([
    ["the button", () => fireEvent.click(leaveButton())],
    ["another section", () => act(() => useNav.getState().navigate("catalog"))],
    ["a song that is not there any more", () => act(() => useKaraoke.setState({ songs: [] }))],
  ])("the window is as it was after leaving with %s", async (_, leave) => {
    const be = await sing();
    await key("f");
    leave(be);
    await wait();
    expect(screen.queryByTestId("sing")).toBeNull();
    expect(asked(be)).toEqual([true, false]);
    expect(be.snapshot().fullScreen).toBe(false);
    expect(screen.getByRole("group", { name: "Ventana" })).toBeInTheDocument();
  });

  it("also when it was on its way there", async () => {
    const be = await sing();
    fireEvent.keyDown(stage(), { key: "f" });
    fireEvent.click(leaveButton());
    await wait();
    expect(asked(be)).toEqual([true, false]);
    expect(be.snapshot().fullScreen).toBe(false);
  });

  it("hidden in the tray it is a window again, with the song in pause", async () => {
    const be = await sing();
    await key("f");
    await act(async () => void be.simulateWindowClose());
    expect(whole()).toBe(false);
    expect(screen.getByTestId("sing")).toBeInTheDocument();
  });

  it("whoever does not use it asks the window for nothing", async () => {
    const be = await sing();
    await key("Escape");
    expect(asked(be)).toEqual([]);
  });
});

describe("the bar and the cursor", () => {
  it("hide when nobody touches anything, and only in the whole screen", async () => {
    await sing();
    await wait(REST_MS + 100);
    expect(rests()).toBe(false);
    await key("f");
    await wait(REST_MS - 100);
    expect(rests()).toBe(false);
    await wait(200);
    expect(rests()).toBe(true);
    await key("f");
    expect(rests()).toBe(false);
  });

  it("come back with the mouse, but not when only the page moved under it", async () => {
    await sing();
    await key("f");
    move(500);
    await wait(REST_MS + 50);
    expect(rests()).toBe(true);
    move(500);
    expect(rests()).toBe(true);
    move(501);
    expect(rests()).toBe(false);
    await wait(REST_MS - 100);
    move(502);
    await wait(REST_MS - 100);
    expect(rests()).toBe(false);
    await wait(200);
    expect(rests()).toBe(true);
  });

  it("come back with any key", async () => {
    await sing();
    await key("f");
    await wait(REST_MS + 50);
    await key("Shift");
    expect(rests()).toBe(false);
    expect(phase()).toBe("playing");
  });

  it("stay while the keyboard is in the bar", async () => {
    await sing();
    await key("f");
    await wait(REST_MS + 50);
    act(() => screen.getByRole("slider", { name: "Música" }).focus());
    expect(rests()).toBe(false);
    await wait(4 * REST_MS);
    expect(rests()).toBe(false);
    act(() => stage().focus());
    await wait(REST_MS + 50);
    expect(rests()).toBe(true);
  });

  it("do not stay for what the mouse left there, and the keys still work", async () => {
    await sing();
    await key("f");
    const music = screen.getByRole("slider", { name: "Música" });
    fireEvent.pointerDown(music);
    act(() => music.focus());
    await wait(REST_MS + 50);
    expect(rests()).toBe(true);
    expect(stage()).toHaveFocus();
    await key(" ");
    await wait(50);
    expect(phase()).toBe("paused");
  });

  it("stay while the song is paused, and hide when it goes on", async () => {
    await sing();
    await key("f");
    await wait(REST_MS + 50);
    await key(" ");
    await wait(50);
    expect(phase()).toBe("paused");
    await wait(3 * REST_MS);
    expect(rests()).toBe(false);
    // With something to answer, the focus is there.
    await key("f");
    await key("f");
    expect(button("Seguir")).toHaveFocus();
    fireEvent.click(button("Seguir"));
    await wait(REST_MS + 50);
    expect(phase()).toBe("playing");
    expect(rests()).toBe(true);
  });

  it("stay when it is over", async () => {
    const be = await sing();
    await key("f");
    await toTheEnd(be);
    expect(phase()).toBe("over");
    await wait(3 * REST_MS);
    expect(rests()).toBe(false);
  });

  it("stay when it failed", async () => {
    const be = await sing();
    await key("f");
    await wait(REST_MS + 50);
    act(() => be.karaoke.interrupt("error"));
    expect(phase()).toBe("failed");
    await wait(3 * REST_MS);
    expect(rests()).toBe(false);
  });
});

it("a line too long for the width says so", async () => {
  const be = await sing();
  expect(screen.getByTestId("sing-line")).not.toHaveAttribute("data-long");
  await goTo(be, 42_000);
  expect(screen.getByTestId("sing-line")).toHaveTextContent(/^Seabrenlasflores/);
  expect(screen.getByTestId("sing-line")).toHaveAttribute("data-long");
});
