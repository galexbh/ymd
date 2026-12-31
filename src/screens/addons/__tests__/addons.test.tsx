import { act, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { calls, renderApp, type Harness } from "../../../app/__tests__/harness";
import { api } from "../../../ipc/commands";
import { useDeps } from "../../../store/deps";
import { useNav } from "../../../store/nav";

const card = () => screen.getByTestId("addon-transcriber");
const dialog = () => screen.getByRole("dialog", { name: "Transcriptor" });

async function open(user: Harness["user"]) {
  await user.click(card());
  return dialog();
}

describe("Add-ons", () => {
  it("a card says what it is, and opening it what it does", async () => {
    const { user } = await renderApp({ route: "addons" });
    expect(card()).toHaveTextContent("Convierte en texto lo que se dice");
    expect(within(card()).getByText("Sin instalar")).toBeInTheDocument();
    // the size is for when it is opened, not for the shelf
    expect(card()).not.toHaveTextContent("MiB");

    const about = await open(user);
    expect(about).toHaveAccessibleDescription(/escribe lo que se dice en él/);
    expect(within(about).getByText("Subtítulos y texto")).toBeInTheDocument();
    expect(within(about).getByText("Todo en tu equipo")).toBeInTheDocument();
    expect(within(about).getByText(/709,1\sMiB/)).toBeInTheDocument();
    expect(within(about).getByText(/Moondream.*NVIDIA.*CC BY 4\.0/)).toBeInTheDocument();
    expect(screen.getByTestId("addon-install-transcriber")).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog", { name: "Transcriptor" })).toBeNull();
    expect(card()).toHaveFocus();
  });

  it("installs it with its progress in both places, and then leads to the Catálogo", async () => {
    const { be, user, tick } = await renderApp({ route: "addons" });
    await open(user);
    await user.click(screen.getByTestId("addon-install-transcriber"));
    await tick(600);
    expect(calls(be, "deps_install").map((c) => c.args!.id)).toEqual(["transcriber"]);
    const bar = { name: "Descargando Transcriptor" };
    expect(within(dialog()).getByRole("progressbar", bar)).toBeInTheDocument();
    expect(within(card()).getByRole("progressbar", { ...bar, hidden: true })).toBeInTheDocument();
    expect(screen.getByTestId("addon-install-transcriber")).toBeDisabled();
    await tick(10_000);
    expect(within(card()).getByText("Instalado")).toBeInTheDocument();
    expect(screen.queryByTestId("addon-install-transcriber")).toBeNull();
    await user.click(within(dialog()).getByRole("button", { name: "Ir al Catálogo" }));
    expect(useNav.getState().route).toBe("catalog");
  });

  it("an install can be canceled, and says so by going back to what it was", async () => {
    const { be, user, tick } = await renderApp({ route: "addons" });
    await open(user);
    await user.click(screen.getByTestId("addon-install-transcriber"));
    await tick(600);
    await user.click(screen.getByTestId("addon-cancel-transcriber"));
    await tick(0);
    expect(calls(be, "deps_cancel")[0].args).toEqual({ id: "transcriber" });
    expect(within(card()).getByText("Sin instalar")).toBeInTheDocument();
    expect(screen.queryByRole("progressbar")).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByTestId("addon-install-transcriber")).toBeEnabled();
  });

  it("a failed install says why and can be tried again", async () => {
    const { be, user, tick } = await renderApp({ route: "addons", failDeps: ["transcriber"] });
    await open(user);
    await user.click(screen.getByTestId("addon-install-transcriber"));
    await tick(10_000);
    expect(within(dialog()).getByText("No se pudo instalar Transcriptor")).toBeInTheDocument();
    be.setDepFails("transcriber", false);
    await user.click(screen.getByTestId("addon-install-transcriber"));
    await tick(10_000);
    expect(screen.queryByText("No se pudo instalar Transcriptor")).toBeNull();
    expect(within(card()).getByText("Instalado")).toBeInTheDocument();
  });

  it("removing it says how much it frees and asks first", async () => {
    const { be, user, tick } = await renderApp({ scenario: "complete", route: "addons" });
    await open(user);
    await user.click(screen.getByTestId("addon-remove-transcriber"));
    let ask = await screen.findByRole("dialog", { name: "Quitar Transcriptor" });
    expect(ask).toHaveAccessibleDescription(/se liberan 709,1\sMiB/);
    await user.click(within(ask).getByRole("button", { name: "Cancelar" }));
    expect(calls(be, "deps_remove")).toHaveLength(0);

    await user.click(screen.getByTestId("addon-remove-transcriber"));
    ask = await screen.findByRole("dialog", { name: "Quitar Transcriptor" });
    await user.click(within(ask).getByRole("button", { name: "Quitar" }));
    await tick(0);
    expect(calls(be, "deps_remove")[0].args).toEqual({ id: "transcriber" });
    expect(within(card()).getByText("Sin instalar")).toBeInTheDocument();
  });

  it("can't be changed while it is in use", async () => {
    const { be, user, tick } = await renderApp({ scenario: "complete", route: "addons" });
    await open(user);
    const item = be.snapshot().history.find((h) => h.exists && !h.transcript)!;
    await api.transcriptStart({
      itemId: item.id,
      language: null,
      useCaptions: false,
      translateTo: null,
      video: false,
    });
    await tick(0);
    // Since it is asked for: it could find the tool gone when its turn comes.
    expect(screen.getByTestId("addon-remove-transcriber")).toBeDisabled();
    await expect(api.depsRemove("transcriber")).rejects.toMatchObject({ code: "unknown" });
    await tick(500);
    expect(screen.getByTestId("addon-remove-transcriber")).toBeDisabled();
    expect(
      screen.getByText(/mientras haya transcripciones o canciones de Karaoke en curso/),
    ).toBeInTheDocument();
    await tick(6000);
    expect(screen.getByTestId("addon-remove-transcriber")).toBeEnabled();
  });

  it("none that a song needs can be changed while it is prepared", async () => {
    const { be, user, tick } = await renderApp({ scenario: "complete", route: "addons" });
    await open(user);
    expect(screen.getByTestId("addon-remove-transcriber")).toBeEnabled();
    const item = be.snapshot().history.find((h) => h.exists)!;
    await api.karaokePrepare({ itemId: item.id, lyrics: { kind: "draft" } });
    await tick(0);
    expect(screen.getByTestId("addon-remove-transcriber")).toBeDisabled();
    await expect(api.depsRemove("transcriber")).rejects.toMatchObject({ code: "unknown" });
  });

  it("says that there is none for this system", async () => {
    const { user } = await renderApp({ route: "addons", noAddons: true });
    expect(within(card()).getByText("No disponible")).toBeInTheDocument();
    await open(user);
    expect(screen.getByText("No está disponible para este sistema.")).toBeInTheDocument();
    expect(screen.queryByTestId("addon-install-transcriber")).toBeNull();
  });

  it("a new version is announced on its own section, not on Dependencias", async () => {
    const { be, user, tick } = await renderApp({ scenario: "complete", route: "addons" });
    const report = await api.depsReport(false);
    const deps = report.deps.map((d) =>
      d.id === "transcriber" ? { ...d, latest: "9.0.0", updateAvailable: true } : d,
    );
    act(() => useDeps.getState().setReport({ ...report, deps }));
    const flag = "Hay un add-on con una versión nueva";
    expect(within(screen.getByTestId("nav-addons")).getByLabelText(flag)).toBeInTheDocument();
    expect(within(screen.getByTestId("nav-deps")).queryByRole("img")).toBeNull();
    expect(screen.getByTestId("nav-addons").title).toContain(flag);
    // the card says which one it is
    expect(screen.getByTestId("addon-transcriber")).toHaveTextContent("Versión nueva");
    expect(screen.getByTestId("addon-separator")).not.toHaveTextContent("Versión nueva");
    await open(user);
    await user.click(screen.getByTestId("addon-update-transcriber"));
    await tick(0);
    expect(calls(be, "deps_install").map((c) => c.args!.id)).toEqual(["transcriber"]);
  });

  it("the translator says what each language takes, and which ones it has", async () => {
    const { be, user, tick } = await renderApp({ route: "addons" });
    const translator = screen.getByTestId("addon-translator");
    expect(translator).toHaveTextContent("Pasa a otro idioma el texto");
    await user.click(translator);
    const sheet = screen.getByRole("dialog", { name: "Traductor" });
    expect(within(sheet).getByText(/de 14 a 48 MiB/)).toBeInTheDocument();
    expect(within(sheet).getByText(/MPL 2.0/)).toBeInTheDocument();
    expect(within(sheet).queryByText("Idiomas descargados")).toBeNull();
    await user.click(screen.getByTestId("addon-install-translator"));
    await tick(2500);
    // From here only the program is installed.
    expect(calls(be, "deps_install").map((c) => c.args!.id)).toEqual(["translator"]);
    expect(within(sheet).getByText("Ninguno todavía")).toBeInTheDocument();
  });

  it("removing the translator takes its languages, unless it is translating", async () => {
    const { be, user, tick } = await renderApp({ scenario: "complete", route: "addons" });
    await user.click(screen.getByTestId("addon-translator"));
    const sheet = screen.getByRole("dialog", { name: "Traductor" });
    expect(within(sheet).getByText("Inglés → Español, Español → Inglés")).toBeInTheDocument();

    const item = be.snapshot().history.find((h) => h.exists && h.transcript)!;
    const ask = { itemId: item.id, language: null, useCaptions: true, video: false };
    await api.transcriptStart({ ...ask, translateTo: "en" });
    await tick(100);
    expect(screen.getByTestId("addon-remove-translator")).toBeDisabled();
    expect(screen.getByText(/mientras haya traducciones en curso/)).toBeInTheDocument();
    await expect(api.depsRemove("translator")).rejects.toMatchObject({ code: "unknown" });
    await tick(5000);

    await user.click(screen.getByTestId("addon-remove-translator"));
    const sure = await screen.findByRole("dialog", { name: "Quitar Traductor" });
    expect(sure).toHaveAccessibleDescription(/se liberan 48,0\sMiB/);
    await user.click(within(sure).getByRole("button", { name: "Quitar" }));
    await tick(0);
    const { deps } = await api.depsReport(false);
    expect(deps.find((d) => d.id === "translator")!.languages).toEqual([]);
  });

  it("the separator says what it does, and can't be removed while it works", async () => {
    const { be, user, tick } = await renderApp({ scenario: "complete", route: "addons" });
    await user.click(screen.getByTestId("addon-separator"));
    const sheet = screen.getByRole("dialog", { name: "Separador" });
    expect(sheet).toHaveAccessibleDescription(/Guarda el instrumental, solo la voz/);
    expect(within(sheet).getByText(/Es para uso personal/)).toBeInTheDocument();
    expect(within(sheet).getByText(/Kimberley Jensen \(MIT\)/)).toBeInTheDocument();
    expect(within(sheet).queryByText("Idiomas")).toBeNull();

    const item = be.snapshot().history.find((h) => h.exists)!;
    await api.separationStart({ itemId: item.id, outputs: ["vocals"], quality: "fast" });
    await tick(100);
    expect(screen.getByTestId("addon-remove-separator")).toBeDisabled();
    expect(
      screen.getByText(/mientras haya separaciones o canciones de Karaoke/),
    ).toBeInTheDocument();
    await expect(api.depsRemove("separator")).rejects.toMatchObject({ code: "unknown" });
    await tick(6000);

    await user.click(screen.getByTestId("addon-remove-separator"));
    const sure = await screen.findByRole("dialog", { name: "Quitar Separador" });
    expect(sure).toHaveAccessibleDescription(/Los archivos que ya guardaste no se tocan/);
    await user.click(within(sure).getByRole("button", { name: "Quitar" }));
    await tick(0);
    expect(within(screen.getByTestId("addon-separator")).getByText("Sin instalar")).toBeVisible();
  });

  it("Karaoke says what it needs, and once installed leads to its section", async () => {
    const { user, tick } = await renderApp({ route: "addons" });
    expect(screen.queryByTestId("nav-karaoke")).toBeNull();
    await user.click(screen.getByTestId("addon-karaoke"));
    const about = screen.getByRole("dialog", { name: "Karaoke" });
    expect(about).toHaveAccessibleDescription(/separa la voz de la música.*se canta en línea/);
    // In an online room not everything stays in the computer.
    expect(within(about).getByText(/Tu voz solo sale si cantas en línea\./)).toBeInTheDocument();
    expect(within(about).queryByText("Todo en tu equipo")).toBeNull();
    expect(within(about).getByText(/Es para uso personal/)).toBeInTheDocument();
    expect(within(about).getByText("También necesita")).toBeInTheDocument();
    // It has no model of its own to give credit for.
    expect(within(about).queryByText("Modelo")).toBeNull();
    await user.click(screen.getByTestId("addon-install-karaoke"));
    await tick(10_000);
    expect(screen.getByTestId("nav-karaoke")).toBeInTheDocument();
    await user.click(within(about).getByRole("button", { name: "Abrir Karaoke" }));
    expect(useNav.getState().route).toBe("karaoke");
  });

  it("Karaoke can't be removed while somebody sings", async () => {
    const { be, tick } = await renderApp({ route: "addons", karaoke: "songs" });
    const { itemId } = be.snapshot().karaoke.songs[1];
    await act(() =>
      api.karaokeSing({ itemId, music: 1, voice: 0, turn: null, after: null }).then(() => {}),
    );
    await tick(400);
    await expect(api.depsRemove("karaoke")).rejects.toMatchObject({ code: "unknown" });
  });
});
