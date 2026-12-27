import { act, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { RESIZE_SETTLE_MS } from "../WindowControls";
import { calls, renderApp } from "./harness";

const WINDOW = "plugin:window|";

/** Makes the fake window answer `is_maximized` with whatever `state.maximized` says. */
function trackMaximized(be: Awaited<ReturnType<typeof renderApp>>["be"]) {
  const state = { maximized: false };
  const invoke = be.invoke.bind(be);
  vi.spyOn(be, "invoke").mockImplementation((cmd, args) =>
    cmd === `${WINDOW}is_maximized` ? Promise.resolve(state.maximized) : invoke(cmd, args),
  );
  return state;
}

afterEach(() => vi.restoreAllMocks());

describe("window controls", () => {
  it("minimize, maximize and close the window on Windows", async () => {
    const { be, user } = await renderApp({ platform: "windows" });
    const controls = within(screen.getByRole("group", { name: "Ventana" }));
    await user.click(controls.getByRole("button", { name: "Minimizar" }));
    await user.click(controls.getByRole("button", { name: "Maximizar" }));
    await user.click(controls.getByRole("button", { name: "Cerrar" }));
    for (const cmd of ["minimize", "toggle_maximize", "close"]) {
      expect(calls(be, WINDOW + cmd), cmd).toHaveLength(1);
    }
  });

  it("offers Restaurar while maximized, asking once per resize", async () => {
    const { be } = await renderApp({ platform: "windows" });
    const state = trackMaximized(be);
    const asked = () =>
      vi.mocked(be.invoke).mock.calls.filter(([cmd]) => cmd === `${WINDOW}is_maximized`).length;
    const resize = async () => {
      await act(async () => {
        for (let i = 0; i < 5; i++) window.dispatchEvent(new Event("resize"));
        await new Promise((done) => setTimeout(done, RESIZE_SETTLE_MS + 60));
      });
    };
    state.maximized = true;
    await resize();
    expect(screen.getByRole("button", { name: "Restaurar" })).toBeInTheDocument();
    expect(asked()).toBe(1);
    state.maximized = false;
    await resize();
    expect(screen.getByRole("button", { name: "Maximizar" })).toBeInTheDocument();
  });

  it("stay out of the Tab order, like the system's own", async () => {
    await renderApp({ platform: "windows" });
    for (const button of within(screen.getByTestId("window-controls")).getAllByRole("button")) {
      expect(button).toHaveAttribute("tabindex", "-1");
    }
  });

  it.each(["macos", "linux"] as const)("leave the window to the system on %s", async (platform) => {
    await renderApp({ platform });
    expect(screen.queryByTestId("window-controls")).toBeNull();
    expect(document.querySelector(`[data-os="${platform}"]`)).not.toBeNull();
  });
});

describe("title strip", () => {
  it.each([
    ["receive", "Recibir"],
    ["queue", "Registro"],
    ["catalog", "Catálogo"],
    ["deps", "Dependencias"],
    ["addons", "Add-ons"],
    ["settings", "Ajustes"],
  ] as const)("names the screen and drags the window in %s", async (route, title) => {
    await renderApp({ route });
    const h1 = screen.getByRole("heading", { level: 1, name: title });
    expect(h1.closest('[data-tauri-drag-region="deep"]')).not.toBeNull();
    expect(h1.closest("main")).not.toBeNull();
  });

  it("turns to glass only once content is under it", async () => {
    await renderApp();
    const main = screen.getByRole("main");
    const scrollTo = (top: number) =>
      act(() => {
        main.scrollTop = top;
        main.dispatchEvent(new Event("scroll"));
      });
    expect(main).not.toHaveAttribute("data-scrolled");
    scrollTo(40);
    expect(main).toHaveAttribute("data-scrolled");
    scrollTo(0);
    expect(main).not.toHaveAttribute("data-scrolled");
  });
});
