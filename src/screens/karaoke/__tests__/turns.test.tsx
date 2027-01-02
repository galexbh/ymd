// Singing with a microphone in the running app: the points, the turns, and what happens when it
// fails. The clock is the real one, that the tests move by hand.
import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { calls, renderApp, type Harness } from "../../../app/__tests__/harness";
import { api } from "../../../ipc/commands";
import type { SingOrder, SingRequest } from "../../../ipc/types";
import { useSinging } from "../../../store/singing";

afterEach(() => {
  vi.restoreAllMocks();
  localStorage.clear();
});

const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms).then(() => {}));
const stage = () => screen.getByTestId("sing");
const phase = () => stage().dataset.phase;
const press = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
const points = () =>
  Number(screen.getByTestId("sing-points").firstElementChild!.textContent.replace(/\D/g, ""));

/** Until the count ends. */
const OPENS = 300 + 3 * 600 + 50;

/** Straight to the last seconds: what is won only depends on the place. */
async function toTheEnd(be: Harness["be"]) {
  const { runId } = be.snapshot().karaoke.sing!;
  await act(() => api.karaokeOrder(runId, { do: "seek", ms: 60_000 }).then(() => {}));
  await wait(2200);
}

async function sing(cast: string[], ready: (be: Harness["be"]) => void = () => {}) {
  const { be } = await renderApp({ clock: "real", karaoke: "songs", route: "karaoke" });
  ready(be);
  act(() => useSinging.setState({ cast }));
  const song = await screen.findByRole("button", { name: /^Taller Kirie/ });
  vi.useFakeTimers();
  fireEvent.click(song);
  await wait(0);
  press("Empezar");
  await wait(OPENS);
  const sung = () => calls(be, "karaoke_sing").map((c) => c.args!.request as SingRequest);
  const orders = () =>
    calls(be, "karaoke_order")
      .filter((c) => (c.args!.runId as string).startsWith("sing-"))
      .map((c) => c.args!.order as SingOrder);
  return { be, sung, orders, plays: () => orders().filter((order) => order.do === "play") };
}

describe("the points", () => {
  it("go up while they sing, and each line says how it went", async () => {
    const { plays } = await sing(["Ana", "Luis"]);
    expect(phase()).toBe("playing");
    expect(plays()).toEqual([{ do: "play", microphone: true }]);
    expect(stage()).toHaveTextContent("Normal · después, Luis");
    expect(points()).toBe(0);
    expect(screen.queryByTestId("verdict")).toBeNull();
    await wait(9000);
    expect(points()).toBeGreaterThan(500);
    expect(screen.getByTestId("verdict")).toHaveTextContent("Bien");
    await wait(5000);
    expect(screen.getByTestId("verdict")).toHaveTextContent("Perfecto");
  });

  it("begin again with the song", async () => {
    const { sung } = await sing(["Ana"]);
    await wait(9000);
    fireEvent.click(screen.getByTestId("sing-pause"));
    await wait(50);
    press("Empezar de nuevo");
    await wait(0);
    expect(points()).toBe(0);
    expect(sung()).toHaveLength(1);
  });

  it("wait in a long pause, with the place", async () => {
    const { be, sung } = await sing(["Ana"]);
    await wait(9000);
    fireEvent.click(screen.getByTestId("sing-pause"));
    await wait(50);
    const before = points();
    const { runId } = be.snapshot().karaoke.sing!;
    await wait(31_000);
    expect(phase()).toBe("paused");
    expect(points()).toBe(before);
    press("Seguir");
    await wait(OPENS);
    expect(phase()).toBe("playing");
    expect(points()).toBeGreaterThanOrEqual(before);
    expect(sung().map((one) => one.after)).toEqual([null, runId]);
  });

  it("are of a voice that is heard as when it began, also after a long pause", async () => {
    const { be, sung } = await sing(["Ana", "Luis"]);
    const clean = () => sung().map((one) => one.turn!.clean);
    await wait(3000);
    fireEvent.click(screen.getByTestId("sing-pause"));
    await wait(50);
    act(() => useSinging.getState().setClean(false));
    // A short one: it is the same program.
    press("Seguir");
    await wait(OPENS);
    expect(clean()).toEqual([true]);
    fireEvent.click(screen.getByTestId("sing-pause"));
    await wait(31_000);
    press("Seguir");
    await wait(OPENS);
    expect(phase()).toBe("playing");
    expect(clean()).toEqual([true, true]);
    expect(be.snapshot().karaoke.clean).toBe(true);
    // It counts from the next turn.
    await toTheEnd(be);
    press("Empezar");
    await wait(OPENS);
    expect(clean()).toEqual([true, true, false]);
    expect(be.snapshot().karaoke.clean).toBe(false);
  });

  it("the arrows also move what the microphone hears", async () => {
    const { orders } = await sing(["Ana"]);
    press("Atrasar la letra");
    await wait(0);
    expect(orders()).toContainEqual({ do: "delay", ms: 50 });
  });

  it("arrive with the delay that was set while the song opened", async () => {
    const real = api.karaokeSing;
    const { orders } = await sing(["Ana"], () => {
      vi.spyOn(api, "karaokeSing").mockImplementation(async (request) => {
        const state = await real(request);
        press("Atrasar la letra");
        return state;
      });
    });
    expect(orders()).toContainEqual({ do: "delay", ms: 50 });
  });

  it("says so when there was much to sing and it heard nobody", async () => {
    await sing(["Ana"], (be) => be.karaoke.setPerson({ heard: "nothing" }));
    // Nobody has to sing until the fifth second.
    await wait(9000);
    expect(screen.queryByText(/^No te oigo/)).toBeNull();
    await wait(5000);
    expect(screen.getByText("No te oigo. Revisa el micrófono.")).toHaveAttribute("role", "status");
  });
});

describe("the turns", () => {
  it("each one sings it whole, and at the end it says who won", async () => {
    const { be, sung } = await sing(["Ana", "Luis"]);
    await toTheEnd(be);
    const between = screen.getByRole("group", { name: "Le toca a Luis" });
    expect(between).toHaveTextContent(/Ana hizo 8.348 puntos, con el 84 % de las notas/);
    expect(within(between).getByRole("button", { name: "Empezar" })).toHaveFocus();

    be.karaoke.setPerson({ sings: ["good", "almost", "missed", "perfect"] });
    press("Empezar");
    await wait(OPENS);
    expect(stage()).toHaveTextContent(/^Luis/);
    expect(stage()).not.toHaveTextContent("después");
    expect(phase()).toBe("playing");
    expect(points()).toBe(0);
    await toTheEnd(be);
    const results = screen.getByRole("group", { name: "Resultados" });
    expect(results).toHaveTextContent(/Gana Ana, por 2.628 puntos/);
    const [first, second] = within(results).getAllByRole("listitem");
    expect(first).toHaveTextContent(/^Ana8.34884 % de las notas/);
    expect(first).toHaveTextContent("Mejor frase: «y la luna nos viene a escuchar»");
    expect(first).toHaveTextContent("Marca nueva");
    expect(second).toHaveTextContent(/^Luis5.720/);
    expect(second).not.toHaveTextContent("Marca nueva");
    expect(sung().map((one) => one.turn?.name)).toEqual(["Ana", "Luis"]);

    press("Otra vez");
    await wait(OPENS);
    expect(stage()).toHaveTextContent(/^AnaNormal · después, Luis/);
    expect(phase()).toBe("playing");
    fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    await wait(0);
    expect(
      screen.getByRole("button", { name: /^Taller Kirie.*mejor marca 8.348/ }),
    ).toBeInTheDocument();
  });

  it("two with the same name are two turns", async () => {
    const { be } = await sing(["Ana", "Luis", "Luis"]);
    await toTheEnd(be);
    press("Saltar turno");
    const third = screen.getByRole("group", { name: "Le toca a Luis" });
    expect(within(third).getByRole("button", { name: "Empezar" })).toHaveFocus();
  });

  it("nobody wins when they are even", async () => {
    const { be } = await sing(["Sam", "Ana", "Luis"], ({ karaoke }) =>
      karaoke.setPerson({ sings: ["almost"] }),
    );
    await toTheEnd(be);
    be.karaoke.setPerson({ sings: ["perfect", "good", "almost"] });
    for (let i = 0; i < 2; i++) {
      press("Empezar");
      await wait(OPENS);
      await toTheEnd(be);
    }
    const results = screen.getByRole("group", { name: "Resultados" });
    expect(results).toHaveTextContent("Hay empate");
    const rows = within(results).getAllByRole("listitem");
    expect(rows.map((one) => one.querySelector("b")!.textContent)).toEqual(["Ana", "Luis", "Sam"]);
    expect(rows.map((one) => one.getAttribute("value"))).toEqual(["1", "1", "3"]);
    // With the focus on a button, this is what a screen reader says.
    expect(results).toHaveAccessibleDescription(/^Hay empate Ana\s*7\s477/);
    // Above there are those who share it, and not the last one who sang.
    expect(within(stage()).getByRole("banner")).toHaveTextContent("Ana y Luis");
    expect(points()).toBe(7477);
  });

  it("whoever wins is above, also when another one sang last", async () => {
    const { be } = await sing(["Ana", "Sam"]);
    await toTheEnd(be);
    be.karaoke.setPerson({ sings: ["almost"] });
    press("Empezar");
    await wait(OPENS);
    expect(within(stage()).getByRole("banner")).toHaveTextContent("Sam");
    await toTheEnd(be);
    const won = points();
    expect(screen.getByRole("group", { name: "Resultados" })).toHaveTextContent("Gana Ana");
    expect(within(stage()).getByRole("banner")).toHaveTextContent("Ana");
    expect(within(stage()).getByRole("banner")).not.toHaveTextContent("Sam");
    expect(won).toBeGreaterThan(7000);
  });

  it("a turn can be skipped, also the last one", async () => {
    const { be } = await sing(["Ana", "Luis", ""]);
    await toTheEnd(be);
    press("Saltar turno");
    const third = screen.getByRole("group", { name: "Le toca a Cantante 3" });
    expect(third).toHaveTextContent("Ana hizo");
    expect(within(third).getByRole("button", { name: "Empezar" })).toHaveFocus();
    press("Saltar turno");
    const results = screen.getByRole("group", { name: "Resultados" });
    expect(within(results).getAllByRole("listitem")).toHaveLength(1);
    expect(results).not.toHaveTextContent("Gana");
  });

  it("alone, it compares with the best mark", async () => {
    const { be } = await sing(["Sam"], ({ karaoke }) => karaoke.setPerson({ sings: ["almost"] }));
    await toTheEnd(be);
    const results = screen.getByRole("group", { name: "Resultados" });
    expect(results).toHaveTextContent(/La mejor marca en Normal es 8.169, de Ana/);
    expect(results).not.toHaveTextContent("Mejor frase");
    press("Otra canción");
    expect(screen.queryByTestId("sing")).toBeNull();
  });
});

describe("lyrics that come later than the program", () => {
  const late = () => {
    let answer = () => {};
    const real = api.karaokeNotes;
    vi.spyOn(api, "karaokeNotes").mockImplementation(async (itemId) => {
      await new Promise<void>((resolve) => (answer = resolve));
      return real(itemId);
    });
    return () => answer();
  };

  it("open nothing for somebody who left", async () => {
    const answer = late();
    const { be, plays } = await sing(["Ana"]);
    fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    await wait(0);
    answer();
    await wait(8000);
    expect(plays()).toEqual([]);
    expect(be.snapshot().karaoke.sing).toBeNull();
  });

  it("don't start a song that was asked to wait", async () => {
    const answer = late();
    const { plays } = await sing(["Ana", "Luis"]);
    answer();
    await wait(1900);
    expect(plays()).toHaveLength(1);
  });
});

describe("a microphone that fails", () => {
  it("stops the song, and it can go on with it", async () => {
    const { be, plays } = await sing(["Ana"]);
    await wait(9000);
    act(() => be.karaoke.interrupt("microphone"));
    expect(phase()).toBe("paused");
    expect(screen.getByText(/^No se puede usar el micrófono/)).toBeInTheDocument();
    const before = points();
    press("Intentar otra vez");
    await wait(1900);
    expect(phase()).toBe("playing");
    expect(points()).toBeGreaterThanOrEqual(before);
    expect(plays()).toHaveLength(2);
  });

  it("still says so after a long pause, and nothing is lost", async () => {
    const { be, sung } = await sing(["Ana"]);
    await wait(9000);
    const before = points();
    act(() => be.karaoke.interrupt("microphone"));
    await wait(31_000);
    expect(be.snapshot().karaoke.sing!.phase).toBe("ended");
    expect(screen.getByText(/^No se puede usar el micrófono/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Empezar de nuevo" })).toBeNull();
    press("Intentar otra vez");
    await wait(OPENS);
    expect(points()).toBeGreaterThanOrEqual(before);
    expect(sung().slice(-1)[0].after).not.toBeNull();
  });

  it("can be tried again after choosing to go on without it, until it plays", async () => {
    const { plays } = await sing(["Ana"], ({ karaoke }) =>
      karaoke.setMicrophoneFails("microphone"),
    );
    press("Seguir sin micrófono");
    await wait(700);
    fireEvent.keyDown(document.activeElement!, { key: " " });
    await wait(0);
    expect(phase()).toBe("paused");
    press("Intentar otra vez");
    await wait(1900);
    expect(plays().slice(-1)).toEqual([{ do: "play", microphone: true }]);
  });

  it("stays closed when the song starts again without it", async () => {
    const { plays, sung } = await sing(["Ana"], ({ karaoke }) =>
      karaoke.setMicrophoneFails("microphone"),
    );
    press("Seguir sin micrófono");
    await wait(3000);
    fireEvent.click(screen.getByTestId("sing-pause"));
    await wait(31_000);
    press("Empezar de nuevo");
    await wait(OPENS);
    expect(phase()).toBe("playing");
    expect(plays().slice(-1)).toEqual([{ do: "play", microphone: false }]);
    expect(sung().slice(-1)[0].turn).toBeNull();
  });

  it("or without it, and then there are no points for anybody", async () => {
    const { be, plays } = await sing(["Ana"], ({ karaoke }) =>
      karaoke.setMicrophoneFails("permission"),
    );
    expect(phase()).toBe("paused");
    expect(screen.getByText(/^El sistema no deja que ymd use el micrófono/)).toBeInTheDocument();
    press("Seguir sin micrófono");
    await wait(1900);
    expect(phase()).toBe("playing");
    expect(plays().slice(-1)).toEqual([{ do: "play", microphone: false }]);
    expect(screen.queryByTestId("sing-points")).toBeNull();
    await toTheEnd(be);
    expect(screen.getByRole("group", { name: "Se acabó la canción" })).toBeInTheDocument();
    // The next time it is tried again.
    be.karaoke.setMicrophoneFails(null);
    press("Otra vez");
    await wait(OPENS);
    expect(points()).toBe(0);
    expect(plays().slice(-1)).toEqual([{ do: "play", microphone: true }]);
  });
});
