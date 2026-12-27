import { cleanup, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { calls, renderApp } from "../../../app/__tests__/harness";
import { api } from "../../../ipc/commands";
import { COPIED_MS } from "../DepsLedger";

describe("Dependencias", () => {
  it("lists every tool with level, state and verification", async () => {
    await renderApp({ route: "deps" });
    for (const id of ["ytdlp", "ffmpeg", "node", "aria2c", "atomicparsley", "transcriber"]) {
      expect(screen.getByTestId(`deps-row-${id}`)).toBeInTheDocument();
    }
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
    expect(screen.queryByRole("button", { name: "Instalar Node.js" })).toBeNull();
    expect(screen.getByTestId("deps-bindir")).toHaveTextContent(
      "C:\\Users\\ana\\AppData\\Local\\ymd\\bin",
    );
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
    const { be, user, tick } = await renderApp({ route: "deps" });
    const row = () => screen.getByTestId("deps-row-transcriber");
    expect(within(row()).getByText(/Ocupa 709,1 MiB/)).toBeInTheDocument();
    await user.click(screen.getByTestId("deps-install-transcriber"));
    await tick(600);
    await user.click(within(row()).getByRole("button", { name: "Cancelar: Transcriptor" }));
    await tick(0);
    expect(calls(be, "deps_cancel")[0].args).toEqual({ id: "transcriber" });
    expect(within(row()).getByText("Falta")).toBeInTheDocument();
    expect(within(row()).queryByRole("button", { name: /^Cancelar/ })).toBeNull();
    expect(screen.queryByRole("progressbar")).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByTestId("deps-install-transcriber")).toBeEnabled();
  });

  it("removing the transcriber says how much it frees and asks first", async () => {
    const { be, user, tick } = await renderApp({ scenario: "complete", route: "deps" });
    await user.click(screen.getByTestId("deps-remove-transcriber"));
    let dialog = await screen.findByRole("dialog", { name: "Quitar Transcriptor" });
    expect(dialog).toHaveAccessibleDescription(/se liberan 709,1\sMiB/);
    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    expect(calls(be, "deps_remove")).toHaveLength(0);

    await user.click(screen.getByTestId("deps-remove-transcriber"));
    dialog = await screen.findByRole("dialog", { name: "Quitar Transcriptor" });
    await user.click(within(dialog).getByRole("button", { name: "Quitar" }));
    await tick(0);
    expect(calls(be, "deps_remove")[0].args).toEqual({ id: "transcriber" });
    expect(
      within(screen.getByTestId("deps-row-transcriber")).getByText("Falta"),
    ).toBeInTheDocument();
  });

  it("the transcriber can't be changed while it is in use", async () => {
    const { be, tick } = await renderApp({ scenario: "complete", route: "deps" });
    const item = be.snapshot().history.find((h) => h.exists && !h.transcript)!;
    await api.transcriptStart({ itemId: item.id, language: null, useCaptions: false });
    await tick(0);
    // Since it is asked for: it could find the tool gone when its turn comes.
    expect(screen.getByTestId("deps-remove-transcriber")).toBeDisabled();
    await expect(api.depsRemove("transcriber")).rejects.toMatchObject({ code: "unknown" });
    await tick(500);
    expect(screen.getByTestId("deps-remove-transcriber")).toBeDisabled();
    expect(screen.getByText(/mientras haya transcripciones en curso/)).toBeInTheDocument();
    await tick(6000);
    expect(screen.getByTestId("deps-remove-transcriber")).toBeEnabled();
  });

  it("says that there is no transcriber for this system", async () => {
    await renderApp({ route: "deps", noTranscriber: true });
    expect(screen.getByText("No está disponible para este sistema.")).toBeInTheDocument();
    expect(screen.queryByTestId("deps-install-transcriber")).toBeNull();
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
