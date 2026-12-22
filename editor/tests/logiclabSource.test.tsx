/** The LogicLab source card (plan docs/plans/2026-11-23-logiclab-memoria-diretta.md, phase 1). */
import { render, screen, fireEvent } from "@testing-library/react";
import { describe, it, expect, vi } from "vitest";
import "../src/i18n/index";
import { LogicLabSourceCard, emptyLogicLab } from "../src/config/sorgenti/LogicLabSourceCard";

describe("the LogicLab source card", () => {
  it("adds a variable and writes the symbol", () => {
    const onChange = vi.fn();
    const src = { ...emptyLogicLab(), points: [{ tag: "plc.cnt", symbol: "cnt" }] };
    const { rerender } = render(<LogicLabSourceCard source={src} onChange={onChange} onDelete={() => {}} onCreateTag={() => {}} />);
    expect(screen.getAllByTestId("logiclab-point")).toHaveLength(1);
    fireEvent.click(screen.getByTestId("logiclab-add-point"));
    const next = onChange.mock.calls.at(-1)![0];
    expect(next.points).toHaveLength(2);
    rerender(<LogicLabSourceCard source={next} onChange={onChange} onDelete={() => {}} onCreateTag={() => {}} />);
    fireEvent.change(screen.getAllByPlaceholderText(/main.swsReal/)[1], { target: { value: "main.swsReal" } });
    expect(onChange.mock.calls.at(-1)![0].points[1].symbol).toBe("main.swsReal");
  });
});
