import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { ScreenHeader } from "../ScreenHeader";

describe("ScreenHeader", () => {
  it("has the way out before the title, and what goes at the end after it", async () => {
    const out = vi.fn();
    render(
      <ScreenHeader
        title="Tu sala"
        back={{ label: "Volver a Karaoke", onClick: out }}
        status={<span>Abierta</span>}
        end={<button>Salir</button>}
      />,
    );
    const title = screen.getByRole("heading", { level: 1, name: "Tu sala" });
    const strip = within(title.parentElement!);
    const [back, end] = strip.getAllByRole("button");
    expect(back).toHaveAccessibleName("Volver a Karaoke");
    expect(end).toHaveAccessibleName("Salir");
    expect(title.compareDocumentPosition(back)).toBe(Node.DOCUMENT_POSITION_PRECEDING);
    expect(title.compareDocumentPosition(end)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    await userEvent.click(back);
    expect(out).toHaveBeenCalledTimes(1);
  });
});
