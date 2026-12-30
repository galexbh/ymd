// How a room ends in the running app, and what can be done then.
import { act, fireEvent, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { RoomOut } from "../../../../ipc/types";
import { useSinging } from "../../../../store/singing";
import { button, enterRoom, none, press, wait } from "./inRoom";

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  localStorage.clear();
});

const why = () => screen.getByTestId("room").dataset.why;

describe("the end of a room", () => {
  it.each<[RoomOut, string, string]>([
    [
      "put_out",
      "Ya no estás en la sala",
      "Ana te sacó. Para volver hace falta una invitación nueva.",
    ],
    ["over", "La sala terminó", "Ana la cerró o perdió la conexión."],
    ["replaced", "Entraste desde otra computadora", "La sala sigue allá."],
    ["rude", "El servidor cortó la conexión", "Recibió algo que ymd no manda."],
  ])("tells a guest that it is over: %s", async (out, title, body) => {
    const { others } = await enterRoom({ host: false });
    await others((rooms) => rooms.out(out));
    expect(screen.getByRole("heading", { level: 2, name: title })).toBeVisible();
    expect(screen.getByRole("status")).toHaveTextContent(body);
    expect(screen.getAllByRole("button", { name: "Volver a Karaoke" })).toHaveLength(2);
    expect(none("Tocar otra vez")).toBe(true);
  });

  it("knows that it was the time, and not somebody", async () => {
    const { others } = await enterRoom({ host: false });
    await others((rooms) => rooms.setLeft(500));
    await wait(600);
    await others((rooms) => rooms.out("over"));
    expect(why()).toBe("time");
    expect(screen.getByRole("status")).toHaveTextContent("Ana puede crear otra.");
  });

  it("opens another one for who opened it", async () => {
    const { others, be } = await enterRoom({
      before: () => act(() => useSinging.setState({ cast: ["Ana"] })),
    });
    await others((rooms) => rooms.setLeft(1));
    await wait(100);
    expect(why()).toBe("time");
    press("Crear otra");
    await wait();
    // Before it, what is always said before opening one.
    expect(be.snapshot().rooms.room).toBeNull();
    press("Crear sala");
    await wait(800);
    expect(be.snapshot().rooms.room?.phase.kind).toBe("in");
    expect(screen.getByRole("heading", { level: 1, name: "Tu sala" })).toBeVisible();
  });

  it("calls again after losing the connection for too long", async () => {
    const { others, be } = await enterRoom({ host: false });
    await others((rooms) => rooms.lose());
    await wait(120_100);
    expect(why()).toBe("lost");
    expect(button("Tocar otra vez")).toBeEnabled();
    press("Tocar otra vez");
    await wait(800);
    expect(be.snapshot().rooms.room?.phase.kind).toBe("waiting");
    expect(screen.getByRole("heading", { level: 1, name: "Entrar a una sala" })).toBeVisible();
    await others((rooms) => rooms.letIn());
    expect(screen.getByRole("heading", { level: 1, name: "La sala de Ana" })).toBeVisible();
  });

  it("goes back to Karaoke without a room", async () => {
    const { others, be } = await enterRoom({ host: false });
    await others((rooms) => rooms.out("put_out"));
    fireEvent.click(screen.getAllByRole("button", { name: "Volver a Karaoke" })[1]);
    await wait();
    expect(be.snapshot().rooms.room).toBeNull();
    expect(screen.getByRole("heading", { level: 1, name: "Karaoke" })).toBeVisible();
  });
});
