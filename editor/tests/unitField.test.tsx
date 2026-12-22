/**
 * The field of a unit of measure (plan
 * docs/plans/2026-12-13-quattro-semi-in-una-sessione.md, part 3): the list
 * with the search, «from the tag», «Custom…», a `{{tNNNN}}` key as custom.
 */
import { fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import "../src/i18n";
import i18n from "../src/i18n";
import { UnitField, unitFieldMode } from "@/components/UnitField";

function Harness({ start, inherited, hasTag, spy }: {
  start: string | undefined; inherited?: string; hasTag?: boolean; spy: (v: string | undefined) => void;
}) {
  const [v, setV] = useState<string | undefined>(start);
  return <UnitField value={v} inherited={inherited} hasTag={hasTag}
    onChange={(n) => { spy(n); setV(n); }} />;
}

describe("unitFieldMode", () => {
  it("tells the four cases", () => {
    expect(unitFieldMode(undefined)).toBe("inherit");
    expect(unitFieldMode("")).toBe("none");
    expect(unitFieldMode("kW")).toBe("listed");
    expect(unitFieldMode("{{t0004}}")).toBe("custom");
    expect(unitFieldMode("pz/min")).toBe("custom");
  });
});

describe("UnitField", () => {
  it("writes a unit of the list as plain text", async () => {
    await i18n.changeLanguage("it");
    const spy = vi.fn();
    render(<Harness start={undefined} spy={spy} />);
    fireEvent.click(screen.getByTestId("unit-field"));
    fireEvent.mouseDown(screen.getByTestId("unit-field-opt-kW"));
    expect(spy).toHaveBeenLastCalledWith("kW");
    expect(screen.getByTestId("unit-field-value").textContent).toBe("kW");
  });

  it("searches, and Enter takes the first unit found", () => {
    const spy = vi.fn();
    render(<Harness start={undefined} spy={spy} />);
    fireEvent.click(screen.getByTestId("unit-field"));
    const search = screen.getByTestId("unit-field-search");
    fireEvent.change(search, { target: { value: "m3/h" } });
    expect(screen.queryByTestId("unit-field-opt-kW")).toBeNull();
    fireEvent.keyDown(search, { key: "Enter" });
    expect(spy).toHaveBeenLastCalledWith("m³/h");
  });

  it("with a search that finds nothing, Enter writes the text as custom", () => {
    const spy = vi.fn();
    render(<Harness start={undefined} spy={spy} />);
    fireEvent.click(screen.getByTestId("unit-field"));
    const search = screen.getByTestId("unit-field-search");
    fireEvent.change(search, { target: { value: " colpi/min " } });
    fireEvent.keyDown(search, { key: "Enter" });
    expect(spy).toHaveBeenLastCalledWith("colpi/min");
    expect(screen.getByTestId("unit-field-custom")).toBeTruthy();
  });

  it("«from the tag» removes the field: an empty unit does not hide the unit of the tag", () => {
    const spy = vi.fn();
    render(<Harness start="" inherited="kW" hasTag spy={spy} />);
    expect(screen.getByTestId("unit-field-value").textContent).toBe("Nessuna unità");
    fireEvent.click(screen.getByTestId("unit-field"));
    fireEvent.mouseDown(screen.getByTestId("unit-field-opt-inherit"));
    expect(spy).toHaveBeenLastCalledWith(undefined);
    expect(screen.getByTestId("unit-field-value").textContent).toBe("dal tag: kW");
  });

  it("without a tag there is no «from the tag» and no «no unit»", () => {
    render(<Harness start={undefined} spy={vi.fn()} />);
    fireEvent.click(screen.getByTestId("unit-field"));
    expect(screen.queryByTestId("unit-field-opt-inherit")).toBeNull();
    expect(screen.queryByTestId("unit-field-opt-none")).toBeNull();
  });

  it("a value out of the list opens as custom, and the spaces around go away", () => {
    const spy = vi.fn();
    render(<Harness start="pz/min" spy={spy} />);
    const input = screen.getByTestId("unit-field-input") as HTMLInputElement;
    expect(input.value).toBe("pz/min");
    fireEvent.change(input, { target: { value: "  pz/h " } });
    fireEvent.blur(input);
    expect(spy).toHaveBeenLastCalledWith("pz/h");
  });

  it("«Custom…» opens the text field; empty without a tag removes the field", () => {
    const spy = vi.fn();
    render(<Harness start="kW" spy={spy} />);
    fireEvent.click(screen.getByTestId("unit-field"));
    fireEvent.mouseDown(screen.getByTestId("unit-field-opt-custom"));
    const input = screen.getByTestId("unit-field-input") as HTMLInputElement;
    fireEvent.change(input, { target: { value: "" } });
    fireEvent.blur(input);
    expect(spy).toHaveBeenLastCalledWith(undefined);
  });
});
