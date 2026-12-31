import { act, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { renderApp } from "../../../../app/__tests__/harness";
import { useNav } from "../../../../store/nav";
import { useRooms } from "../../../../store/rooms";

describe("the screen of the room", () => {
  it("shows while there is a room, and the songs when there is none", async () => {
    const { be, tick } = await renderApp({
      ...{ karaoke: "songs", route: "karaoke" },
      rooms: { server: "ready" },
    });
    act(() => useNav.getState().openOnline("room"));
    expect(screen.getByRole("heading", { level: 1, name: "Karaoke" })).toBeVisible();
    act(() => void useRooms.getState().open({ name: "Ana", character: null }));
    await tick(1000);
    expect(screen.getByTestId("room")).toHaveAttribute("data-phase", "in");
    // How it ended is told in the room, until somebody leaves it.
    act(() => be.rooms.out("over"));
    expect(screen.getByTestId("room")).toHaveAttribute("data-phase", "out");
    await act(() => useRooms.getState().leave());
    expect(screen.queryByTestId("room")).toBeNull();
  });
});
