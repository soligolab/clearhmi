/** The mappings table of a Modbus device (plan
 *  docs/plans/2026-12-05-valori-live-dei-dispositivi.md, phase 0): the column
 *  «Variable (tag ID)» is as wide as the longest name, and the field fills it. */
import { render, screen } from "@testing-library/react";
import { describe, it, expect } from "vitest";
import "../src/i18n/index";
import { TabellaRegistriModbus, tagColumnWidth } from "../src/config/sorgenti/TabellaRegistriModbus";
import type { RegisterMapping } from "../src/types";

const row = (tag: string): RegisterMapping => ({ tag, address: 0, scale: 1 });

describe("tagColumnWidth", () => {
  it("grows with the longest name, between 180 and 560 px", () => {
    expect(tagColumnWidth([])).toBe(180);
    expect(tagColumnWidth(["a.b"])).toBe(180);
    const long = "mcm260x_5ad_1.identificazione.versione_firmware";
    expect(tagColumnWidth([long, "x"])).toBe(Math.round(long.length * 7.2) + 76);
    expect(tagColumnWidth(["x".repeat(200)])).toBe(560);
  });
});

describe("TabellaRegistriModbus", () => {
  it("the column takes the width of the longest name; the field fills the cell and shows the whole name on hover", () => {
    const long = "mcm260x_5ad_1.diagnostica.errore_sensore_ai1";
    render(<TabellaRegistriModbus registri={[row(long), row("a.b")]} setRegister={() => {}} removeRegister={() => {}}
      onQuickCreate={() => {}} />);
    expect(screen.getByTestId("modbus-col-tag").style.width).toBe(`${tagColumnWidth([long])}px`);
    const field = screen.getByDisplayValue(long);
    const wrapper = field.closest("[title]") as HTMLElement;
    expect(wrapper.getAttribute("title")).toBe(long);
    expect(wrapper.style.flex).toContain("1");
  });
});
