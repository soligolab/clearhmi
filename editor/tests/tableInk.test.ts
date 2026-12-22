// N2 of the project object style: the inner inks of the table-like objects
// (table, data_log, alarm_history, recipe_panel) follow the surface the object
// paints. The sets come from the shared fixture, which the LVGL twin
// (`tabella::inks` in tabella.rs) reads too.
import { describe, expect, it } from "vitest";
import fixture from "../../tests/fixtures/inchiostri-tabella.json";
import { tableInk, tableInkOn } from "../src/canvas/tableInk";

const KEYS = ["surface", "surface2", "bg", "text", "textMuted", "textSubtle", "text2"] as const;

describe("tableInk", () => {
  it("matches the shared fixture for both surfaces", () => {
    for (const k of KEYS) {
      expect(tableInk(false)[k], `scuro.${k}`).toBe(fixture.scuro[k]);
      expect(tableInk(true)[k], `chiaro.${k}`).toBe(fixture.chiaro[k]);
    }
  });

  it("keeps the literals of before on a dark surface", () => {
    const ink = tableInkOn("#1e293b", false);
    expect(ink.light).toBe(false);
    expect(ink.text2).toBe("#cbd5e1");
    expect(ink.textMuted).toBe("#94a3b8");
    expect(ink.surface).toBe("#1e293b");
  });

  it("takes the dark inks on a light surface", () => {
    const ink = tableInkOn("#f8fafc", true);
    expect(ink.light).toBe(true);
    expect(ink.text).toBe("#0f172a");
    expect(ink.text2).toBe("#334155");
    expect(ink.surface).toBe("#e2e8f0");
  });

  it("leaves a transparent surface to the page tone", () => {
    expect(tableInkOn("transparent", true).light).toBe(false);
    expect(tableInkOn("transparent", false).light).toBe(true);
  });
});
