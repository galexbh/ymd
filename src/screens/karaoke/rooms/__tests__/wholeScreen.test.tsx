// The stage of a room in the whole screen: what it has that singing alone has not. The rest is in
// `../../__tests__/wholeScreen.test.tsx`.
import { act, fireEvent, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { useFullScreen } from "../../../../store/fullScreen";
import { REST_MS } from "../../useWholeScreen";
import { key, press, readyRoom, wait, type InRoom } from "./inRoom";

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  localStorage.clear();
});

const stage = () => screen.getByTestId("room-stage");
const phase = () => stage().dataset.phase;
const whole = () => stage().dataset.whole === "true";
const rests = () => stage().dataset.rests === "true";
const out = () => screen.getByTestId("room-out");
const said = (room: InRoom) => room.asked("full_screen").map(({ on }) => on);

/** Ana sings, with Luis and Sam after, and takes the whole screen. */
async function onstage() {
  const room = await readyRoom();
  press("Empezar");
  await wait(300);
  press("Empezar");
  await wait(300 + 3 * 600 + 100);
  expect(phase()).toBe("playing");
  key("f");
  await wait();
  expect(whole()).toBe(true);
  return room;
}

describe("the whole screen in a room", () => {
  it("Escape leaves it before pausing, and the button says which key pauses", async () => {
    const room = await onstage();
    expect(out()).toHaveTextContent(/^PausaEspacio$/);
    key("Escape");
    await wait(100);
    expect(whole()).toBe(false);
    expect(phase()).toBe("playing");
    expect(out()).toHaveTextContent(/^PausaEsc$/);
    key("Escape");
    await wait(100);
    expect(phase()).toBe("paused");
    expect(said(room)).toEqual([true, false]);
  });

  it("the bar hides while they sing, and not while they are asked something", async () => {
    await onstage();
    await wait(REST_MS + 50);
    expect(rests()).toBe(true);
    key(" ");
    await wait(100);
    expect(phase()).toBe("paused");
    await wait(3 * REST_MS);
    expect(rests()).toBe(false);
    press("Dejar mi turno");
    await wait(REST_MS + 100);
    expect(phase()).toBe("next");
    expect(rests()).toBe(false);
  });

  it("it comes back for whoever calls at the door, until they are answered", async () => {
    const { others } = await onstage();
    await wait(REST_MS + 50);
    await others((rooms) => rooms.knock({ name: "Eva", character: null, sings: ["perfect"] }));
    expect(rests()).toBe(false);
    await wait(3 * REST_MS);
    expect(rests()).toBe(false);
    press("Dejar entrar a Eva");
    await wait(REST_MS + 50);
    expect(rests()).toBe(true);
    expect(stage()).toHaveFocus();
  });

  it("it comes back for a moment when the others may not hear", async () => {
    const { others } = await onstage();
    await wait(REST_MS + 50);
    await others((rooms) => rooms.setUnheard(true));
    expect(rests()).toBe(false);
    await wait(REST_MS + 50);
    expect(rests()).toBe(true);
  });

  it("hearing somebody else is the same, and it lasts until the wings", async () => {
    const room = await onstage();
    key(" ");
    await wait(100);
    press("Dejar mi turno");
    await wait(100);
    await room.others((rooms) => rooms.begin());
    await wait(REST_MS + 1000);
    expect(phase()).toBe("playing");
    expect(rests()).toBe(true);
    await room.others((rooms) => [rooms.finish(), rooms.begin(), rooms.finish()]);
    await wait(100);
    expect(phase()).toBe("results");
    expect(whole()).toBe(true);
    press("Otra vez");
    await wait(300);
    expect(phase()).toBe("next");
    expect(whole()).toBe(true);
    expect(said(room)).toEqual([true]);
    press("Paso esta vez");
    await wait(100);
    await room.others((rooms) => [rooms.begin(), rooms.finish(), rooms.begin(), rooms.finish()]);
    await wait(100);
    fireEvent.click(out());
    await wait();
    expect(screen.getByTestId("room")).toBeVisible();
    expect(said(room)).toEqual([true, false]);
    expect(useFullScreen.getState().on).toBe(false);
  });

  it("a room that is over gives the window back", async () => {
    const room = await onstage();
    act(() => room.be.rooms.out("over"));
    await wait();
    expect(screen.queryByTestId("room-stage")).toBeNull();
    expect(said(room)).toEqual([true, false]);
  });
});
