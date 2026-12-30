import "./helpers";
import { useState } from "react";
import { act, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Captions, Download, Trash2 } from "lucide-react";
import { describe, expect, it, vi } from "vitest";
import { Dialog } from "../Dialog";
import { Button } from "../Button";
import { Menu, MenuOf } from "../Menu";

function setup(onSelect = vi.fn()) {
  const item = (label: string, icon = Captions) => ({
    label,
    icon,
    onSelect: () => onSelect(label),
  });
  render(
    <>
      <Menu
        label="Más acciones de Canción"
        tooltip="Más acciones"
        items={[item("Transcribir"), item("Descargar", Download), item("Borrar", Trash2)]}
      />
      <button>Después</button>
    </>,
  );
  const button = screen.getByRole("button", { name: "Más acciones de Canción" });
  const at = (name: string) => screen.getByRole("menuitem", { name });
  return { user: userEvent.setup(), onSelect, button, at };
}

describe("Menu", () => {
  it("an action that can't be chosen says why, and can be read with the keyboard", async () => {
    const chosen = vi.fn();
    const items = [
      { label: "Abrir", icon: Captions, onSelect: chosen, hint: "En dos partes" },
      { label: "Enviar", icon: Download, onSelect: chosen, hint: "Es muy grande", disabled: true },
    ];
    render(<Menu label="Más" tooltip="Más" items={items} />);
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Más" }));
    await user.keyboard("{ArrowDown}");
    const send = screen.getByRole("menuitem", { name: "Enviar Es muy grande" });
    expect(send).toHaveFocus();
    expect(send).toHaveAttribute("aria-disabled", "true");
    await user.keyboard("{Enter}");
    expect(chosen).not.toHaveBeenCalled();
    expect(screen.getByRole("menu")).toBeInTheDocument();
    await user.click(screen.getByRole("menuitem", { name: /^Abrir/ }));
    expect(chosen).toHaveBeenCalledTimes(1);
  });

  it("opens on its first action, and gives the focus back before doing it", async () => {
    const { user, button, at, onSelect } = setup();
    expect(button).toHaveAttribute("aria-haspopup", "menu");
    expect(button).toHaveAttribute("aria-expanded", "false");
    onSelect.mockImplementation(() => expect(button).toHaveFocus());
    await user.click(button);
    expect(button).toHaveAttribute("aria-expanded", "true");
    // The hint would lie over the rows for as long as the menu is open.
    expect(screen.getByRole("tooltip").parentElement).toHaveAttribute("data-dismissed", "true");
    expect(screen.getByRole("menu", { name: "Más acciones de Canción" })).toBeInTheDocument();
    expect(at("Transcribir")).toHaveFocus();
    await user.click(at("Descargar"));
    expect(onSelect.mock.calls).toEqual([["Descargar"]]);
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("moves with the arrows, Home, End and the first letter", async () => {
    const { user, button, at, onSelect } = setup();
    button.focus();
    await user.keyboard("{ArrowUp}");
    expect(at("Borrar")).toHaveFocus();
    await user.keyboard("{ArrowDown}");
    expect(at("Transcribir")).toHaveFocus();
    await user.keyboard("{ArrowUp}{ArrowUp}");
    expect(at("Descargar")).toHaveFocus();
    await user.keyboard("{Home}");
    expect(at("Transcribir")).toHaveFocus();
    await user.keyboard("{End}");
    expect(at("Borrar")).toHaveFocus();
    await user.keyboard("d");
    expect(at("Descargar")).toHaveFocus();
    await user.keyboard("x");
    expect(at("Descargar")).toHaveFocus();
    await user.keyboard("{Enter}");
    expect(onSelect).toHaveBeenCalledWith("Descargar");
    expect(button).toHaveFocus();
  });

  it("closes without doing anything", async () => {
    const { user, button, onSelect } = setup();
    const closed = () => expect(screen.queryByRole("menu")).toBeNull();
    const shortcuts = vi.fn();
    window.addEventListener("keydown", shortcuts);
    await user.click(button);
    await user.keyboard("{Escape}");
    closed();
    expect(button).toHaveFocus();
    // What the window does with Escape is not for the menu.
    expect(shortcuts).not.toHaveBeenCalled();
    window.removeEventListener("keydown", shortcuts);

    await user.click(button);
    await user.click(button);
    closed();

    await user.click(button);
    await user.tab();
    closed();
    expect(screen.getByRole("button", { name: "Después" })).toHaveFocus();

    await user.click(button);
    await user.click(document.body);
    closed();

    await user.click(button);
    fireEvent.scroll(document);
    closed();

    await user.click(button);
    act(() => void window.dispatchEvent(new Event("resize")));
    closed();
    expect(onSelect).not.toHaveBeenCalled();
  });

  it("keeps the keyboard when the action that had it goes away", async () => {
    const item = (label: string) => ({ label, icon: Captions, onSelect: () => {} });
    const menu = (...labels: string[]) => (
      <Menu label="Más" tooltip="Más" items={labels.map(item)} />
    );
    const user = userEvent.setup();
    const { rerender } = render(menu("Cancelar", "Borrar"));
    rerender(menu("Cancelar", "Borrar"));
    expect(document.body).toHaveFocus();
    await user.click(screen.getByRole("button", { name: "Más" }));
    expect(screen.getByRole("menuitem", { name: "Cancelar" })).toHaveFocus();
    rerender(menu("Descargar", "Borrar"));
    expect(screen.getByRole("menuitem", { name: "Descargar" })).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("menu")).toBeNull();
    expect(screen.getByRole("button", { name: "Más" })).toHaveFocus();
  });

  it("the dialog it opens gives the focus back to its button", async () => {
    function Row() {
      const [open, setOpen] = useState(false);
      const items = [{ label: "Separar", icon: Captions, onSelect: () => setOpen(true) }];
      return (
        <>
          <Menu label="Más" tooltip="Más" items={items} />
          <Dialog open={open} onClose={() => setOpen(false)} title="Separar">
            <button>Sí</button>
          </Dialog>
        </>
      );
    }
    render(<Row />);
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Más" }));
    await user.keyboard("{Enter}");
    expect(screen.getByRole("button", { name: "Sí" })).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(screen.getByRole("button", { name: "Más" })).toHaveFocus();
  });
});

describe("MenuOf", () => {
  const boxOf = (left: number, width: number) =>
    ({ left, right: left + width, top: 10, bottom: 40, width, height: 30 }) as DOMRect;

  it("opens from any button, which keeps its own name", async () => {
    const chosen = vi.fn();
    render(
      <MenuOf label="En línea" items={[{ label: "Crear", icon: Captions, onSelect: chosen }]}>
        {(trigger) => <Button {...trigger}>Cantar en línea</Button>}
      </MenuOf>,
    );
    const user = userEvent.setup();
    const button = screen.getByRole("button", { name: "Cantar en línea" });
    expect(button).toHaveAttribute("aria-haspopup", "menu");
    button.focus();
    await user.keyboard("{ArrowDown}");
    expect(button).toHaveAttribute("aria-expanded", "true");
    const menu = screen.getByRole("menu", { name: "En línea" });
    expect(button).toHaveAttribute("aria-controls", menu.id);
    await user.keyboard("{Enter}");
    expect(chosen).toHaveBeenCalledTimes(1);
    expect(button).toHaveFocus();
  });

  it("lines up with one side of its button, inside the window", async () => {
    const width = vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(200);
    const user = userEvent.setup();
    const items = [{ label: "Crear", icon: Captions, onSelect: () => {} }];
    const leftOf = async (at: number, align?: "start" | "end") => {
      const { unmount } = render(
        <MenuOf label="Más" items={items} align={align}>
          {(trigger) => <Button {...trigger}>Más</Button>}
        </MenuOf>,
      );
      const button = screen.getByRole("button", { name: "Más" });
      button.getBoundingClientRect = () => boxOf(at, 100);
      await user.click(button);
      const { left } = screen.getByRole("menu").style;
      unmount();
      return left;
    };
    expect(await leftOf(300)).toBe("300px");
    expect(await leftOf(300, "end")).toBe("200px");
    expect(await leftOf(window.innerWidth - 100)).toBe(`${window.innerWidth - 208}px`);
    width.mockRestore();
  });
});
