import { cleanup, render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { calls, renderApp } from "../../../app/__tests__/harness";
import type { DepStatus } from "../../../ipc/types";
import { COPIED_MS, DepsLedger } from "../DepsLedger";

describe("Dependencias", () => {
  it("lists every tool with level, state and verification", async () => {
    await renderApp({ route: "deps" });
    for (const id of ["ytdlp", "ffmpeg", "node", "aria2c", "atomicparsley"]) {
      expect(screen.getByTestId(`deps-row-${id}`)).toBeInTheDocument();
    }
    // it has a section of its own
    expect(screen.queryByTestId("deps-row-transcriber")).toBeNull();
    const ytdlp = screen.getByTestId("deps-row-ytdlp");
    expect(within(ytdlp).getByText("requerida")).toBeInTheDocument();
    expect(within(ytdlp).getByText("Instalado")).toBeInTheDocument();
    expect(within(ytdlp).getByText("verificado SHA-256")).toBeInTheDocument();
    expect(within(screen.getByTestId("deps-row-aria2c")).getByText("Falta")).toBeInTheDocument();
    // Node.js found on PATH: the row says "Del sistema" and yt-dlp uses it
    const node = screen.getByTestId("deps-row-node");
    expect(within(node).getByText("Node.js")).toBeInTheDocument();
    expect(within(node).getByText("Del sistema")).toBeInTheDocument();
    expect(screen.getAllByText("Node.js").length).toBeGreaterThan(1);
    // ymd did not download it, so it says nothing of its verification
    expect(within(node).queryByText(/verifica/)).toBeNull();
    expect(screen.queryByRole("button", { name: "Instalar Node.js" })).toBeNull();
    expect(screen.getByTestId("deps-bindir")).toHaveTextContent(
      "C:\\Users\\ana\\AppData\\Local\\ymd\\bin",
    );
  });

  it("says that a tool is not verified only when ymd had nothing to compare it with", async () => {
    const { be } = await renderApp({ scenario: "complete", route: "deps" });
    for (const id of ["ytdlp", "ffmpeg", "aria2c", "atomicparsley"]) {
      const row = screen.getByTestId(`deps-row-${id}`);
      expect(within(row).getByText("verificado SHA-256")).toBeInTheDocument();
    }
    const report = (await be.invoke("deps_report", { checkLatest: false })) as {
      deps: DepStatus[];
    };
    cleanup();
    const aria2c = report.deps.find((dep) => dep.id === "aria2c")!;
    render(<DepsLedger deps={[{ ...aria2c, verified: false }]} caption="x" />);
    expect(screen.getByText("sin verificación")).toBeInTheDocument();
  });

  it("install drives an exact progress span from deps://progress, then stamps it installed", async () => {
    const { user, tick } = await renderApp({ scenario: "first-run", route: "deps" });
    const row = () => screen.getByTestId("deps-row-ffmpeg");
    expect(within(row()).getByText("Falta")).toBeInTheDocument();
    await user.click(screen.getByTestId("deps-install-ffmpeg"));
    await tick(600);
    const bar = screen.getByRole("progressbar", { name: "Descargando ffmpeg" });
    const pct = Number(bar.getAttribute("aria-valuenow"));
    expect(pct).toBeGreaterThan(0);
    expect(pct).toBeLessThan(100);
    expect(within(row()).getByText("Instalando")).toBeInTheDocument();
    await tick(2000);
    expect(within(row()).getByText("Instalado")).toBeInTheDocument();
    expect(screen.queryByRole("progressbar", { name: "Descargando ffmpeg" })).toBeNull();
  });

  it("shows a failed install with the reason and a retry", async () => {
    const { be, user, tick } = await renderApp({
      scenario: "first-run",
      route: "deps",
      failDeps: ["ffmpeg"],
    });
    await user.click(screen.getByTestId("deps-install-ffmpeg"));
    await tick(2500);
    expect(screen.getByText("No se pudo instalar ffmpeg")).toBeInTheDocument();
    expect(screen.getByText(/SHA-256 mismatch/)).toBeInTheDocument();
    be.setDepFails("ffmpeg", false);
    await user.click(within(screen.getByRole("alert")).getByRole("button", { name: "Reintentar" }));
    await tick(2500);
    expect(
      within(screen.getByTestId("deps-row-ffmpeg")).getByText("Instalado"),
    ).toBeInTheDocument();
  });

  it("offers Node.js when no JS runtime is detected", async () => {
    const { be, user, tick } = await renderApp({ scenario: "first-run", route: "deps" });
    expect(screen.getByText("No hay entorno JavaScript")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Instalar Node.js" }));
    await tick(2500);
    expect(calls(be, "deps_install").map((c) => c.args!.id)).toEqual(["node"]);
    expect(screen.getByText("instalado por ymd")).toBeInTheDocument();
  });

  it("checks for updates and offers Actualizar; blocked while downloads are queued", async () => {
    const { be, user, tick } = await renderApp({ scenario: "outdated", route: "deps" });
    await user.click(screen.getByTestId("deps-check"));
    await tick(0);
    expect(calls(be, "deps_report").some((c) => c.args!.checkLatest === true)).toBe(true);
    const update = screen.getByTestId("deps-update-ytdlp");
    expect(update).toBeEnabled();

    await be.invoke("enqueue", {
      req: {
        url: "https://www.youtube.com/watch?v=abcdef12345",
        presetId: "best",
        playlistItems: null,
        outputDir: null,
        videoPassword: null,
        twofactor: null,
        clip: null,
        album: null,
        title: null,
        thumbnail: null,
      },
    });
    await tick(0);
    expect(screen.getByTestId("deps-update-ytdlp")).toBeDisabled();
    expect(screen.getByText(/no se puede cambiar mientras haya descargas/)).toBeInTheDocument();
  });

  it("shows the manual command with a copy button when the tool can't be installed here", async () => {
    await renderApp({ platform: "linux", route: "deps" });
    expect(screen.getByText("sudo apt install aria2")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Copiar" })).toBeInTheDocument();
  });

  it("the «Copiado» timer is cleared when the screen goes away", async () => {
    const { user, tick } = await renderApp({ platform: "linux", route: "deps" });
    const set = vi.spyOn(globalThis, "setTimeout");
    const clear = vi.spyOn(globalThis, "clearTimeout");
    await user.click(screen.getByRole("button", { name: "Copiar" }));
    await tick(0);
    const i = set.mock.calls.findIndex(([, ms]) => ms === COPIED_MS);
    expect(i).toBeGreaterThanOrEqual(0);
    const timer = set.mock.results[i].value as unknown;
    cleanup();
    expect(clear).toHaveBeenCalledWith(timer);
    set.mockRestore();
    clear.mockRestore();
  });

  it("an install can be canceled, and says so by going back to what it was", async () => {
    const { be, user, tick } = await renderApp({ scenario: "first-run", route: "deps" });
    const row = () => screen.getByTestId("deps-row-ffmpeg");
    await user.click(screen.getByTestId("deps-install-ffmpeg"));
    await tick(600);
    await user.click(within(row()).getByRole("button", { name: "Cancelar: ffmpeg" }));
    await tick(0);
    expect(calls(be, "deps_cancel")[0].args).toEqual({ id: "ffmpeg" });
    expect(within(row()).getByText("Falta")).toBeInTheDocument();
    expect(within(row()).queryByRole("button", { name: /^Cancelar/ })).toBeNull();
    expect(screen.queryByRole("progressbar")).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByTestId("deps-install-ffmpeg")).toBeEnabled();
  });

  it("keeps the explanations of the cards a click away", async () => {
    const { user } = await renderApp({ route: "deps" });
    for (const [card, text] of [
      ["Entorno JavaScript", /YouTube exige ejecutar JavaScript/],
      ["Carpeta de herramientas", /borrarlos no afecta tus descargas/],
    ] as const) {
      expect(screen.queryByText(text)).toBeNull();
      const more = screen.getByRole("button", { name: `Más información: ${card}` });
      // only an icon: its name is for the tooltip and the screen reader
      expect(more).toHaveTextContent("");
      await user.click(more);
      const dialog = await screen.findByRole("dialog", { name: card });
      expect(dialog).toHaveAccessibleDescription(text);
      await user.click(within(dialog).getByRole("button", { name: "Cerrar diálogo" }));
      expect(screen.queryByText(text)).toBeNull();
      expect(more).toHaveFocus();
    }
  });

  it("the rail flags Dependencias when something required is missing", async () => {
    await renderApp({ scenario: "first-run", route: "deps" });
    expect(
      screen.getByRole("img", { name: "Hay dependencias que requieren atención" }),
    ).toBeInTheDocument();
  });

  it("an outdated system yt-dlp offers a managed copy that takes precedence", async () => {
    const { be, user, tick } = await renderApp({ scenario: "system-outdated", route: "deps" });
    const row = () => screen.getByTestId("deps-row-ytdlp");
    expect(within(row()).getByText("Del sistema")).toBeInTheDocument();
    expect(within(row()).getByText("C:\\yt-dlp\\yt-dlp.exe")).toBeInTheDocument();
    expect(screen.getByText(/está desactualizado/)).toBeInTheDocument();
    await user.click(screen.getByTestId("deps-install-managed-ytdlp"));
    await tick(2500);
    expect(calls(be, "deps_install").map((c) => c.args!.id)).toEqual(["ytdlp"]);
    expect(within(row()).getByText("Instalado")).toBeInTheDocument();
  });
});
