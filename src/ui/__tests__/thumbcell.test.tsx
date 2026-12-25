import "./helpers";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { ThumbCell } from "../ThumbCell";

describe("ThumbCell", () => {
  it("is a checkbox named by its number and title", async () => {
    const onChange = vi.fn();
    render(
      <ThumbCell
        seq={3}
        title="Preludio"
        thumbnail={null}
        selected={false}
        onSelectedChange={onChange}
      />,
    );
    const box = screen.getByRole("checkbox", { name: /000003.*Preludio/ });
    expect(box).not.toBeChecked();
    await userEvent.click(box);
    expect(onChange).toHaveBeenCalledWith(true);
  });

  it("reads its mark with the name", () => {
    render(
      <ThumbCell
        seq={2}
        title="Preludio"
        thumbnail={null}
        mark="Ya la tienes"
        selected={false}
        onSelectedChange={() => {}}
      />,
    );
    expect(screen.getByRole("checkbox", { name: /Ya la tienes.*000002.*Preludio/ })).toBeVisible();
  });

  it("shows the selection with a check, not with colour alone", () => {
    const { container, rerender } = render(
      <ThumbCell seq={1} title="t" thumbnail={null} selected onSelectedChange={() => {}} />,
    );
    const cell = container.firstElementChild!;
    expect(cell).toHaveAttribute("data-selected", "true");
    expect(cell.querySelector(".lucide-check")).not.toBeNull();
    rerender(
      <ThumbCell seq={1} title="t" thumbnail={null} selected={false} onSelectedChange={() => {}} />,
    );
    expect(cell).not.toHaveAttribute("data-selected");
  });
});
