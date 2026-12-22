import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { ScegliEstremita } from "@/editor/ScegliEstremita";
import { ESTREMITA_TUBO, stileTubo } from "@/canvas/stiliTubo";

describe("the end piece picker with previews (03-12-2026)", () => {
  it("shows the chosen piece and every option with its drawing", () => {
    const onChange = vi.fn();
    render(
      <ScegliEstremita id="t" testId="est" stile={stileTubo("metallo")!} valore="flange"
        opzioni={["auto", "none", ...ESTREMITA_TUBO]} onChange={onChange} />,
    );
    const bottone = screen.getByTestId("est");
    expect(bottone.querySelector("svg g[data-tubo]")).not.toBeNull();
    fireEvent.click(bottone);
    const unione = screen.getByTestId("est-union");
    expect(unione.querySelector("svg g[data-tubo]")?.innerHTML).toContain("polygon");
    expect(screen.getAllByRole("option")).toHaveLength(2 + ESTREMITA_TUBO.length);
    fireEvent.mouseDown(unione);
    expect(onChange).toHaveBeenCalledWith("union");
    expect(screen.queryByRole("listbox")).toBeNull();
  });
});
