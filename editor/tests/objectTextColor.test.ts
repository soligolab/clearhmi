// N2 of the project object style: the text inside an object follows the
// background of the object. The tones come from the shared fixture, which the
// LVGL twin (`object_text_rgb` in lvgl_render.rs) reads too.
import { describe, expect, it } from "vitest";
import fixture from "../../tests/fixtures/colori-predefiniti.json";
import { objectSecondaryTextColor, objectTextColor, surfaceIsLight } from "../src/theme";

const auto = fixture.auto as Record<string, { scuro: string; chiaro: string }>;

describe("objectTextColor", () => {
  it("follows the object's own background first", () => {
    expect(objectTextColor("#ffffff", true)).toBe(auto.testo.chiaro);
    expect(objectTextColor("#1e293b", false)).toBe(auto.testo.scuro);
    expect(objectSecondaryTextColor("#e2e8f0", true)).toBe(auto.secondario.chiaro);
    expect(objectSecondaryTextColor("#0f172a", false)).toBe(auto.secondario.scuro);
  });

  it("falls back on the page tone when the background does not read", () => {
    for (const bg of [undefined, "", "transparent", "none", "var(--x)", "url(#g)"]) {
      expect(surfaceIsLight(bg, true)).toBe(false);
      expect(surfaceIsLight(bg, false)).toBe(true);
    }
    expect(objectTextColor(undefined, false)).toBe(auto.testo.chiaro);
    expect(objectTextColor(undefined, true)).toBe(auto.testo.scuro);
  });

  it("uses the same limit of 0.5 as the page", () => {
    // #bcbcbc is just above 0.5 of relative luminance (0.503), #bababa below (0.491).
    expect(surfaceIsLight("#bcbcbc", true)).toBe(true);
    expect(surfaceIsLight("#bababa", false)).toBe(false);
  });
});
