// N2 inks of kpi_tile, setpoint, lang_selector and alarm_bell: a dark surface
// keeps the colours of before, a light one takes dark inks. Same values as
// `widget_inks_tests` in `hmi-lvgl-viewer/src/lvgl_render.rs`.
import { describe, expect, it } from "vitest";
import { alarmBellInks, kpiTileInks, langButtonText, langSelectorText, progressBarValueText, setpointInks } from "../src/canvas/widgetInks";

describe("kpiTileInks", () => {
  it("dark surface: the inks of before", () => {
    expect(kpiTileInks("#1e293b", false)).toEqual({ label: "#94a3b8", value: "#e2e8f0", unit: "#64748b" });
  });
  it("light surface: dark inks", () => {
    expect(kpiTileInks("#ffffff", true)).toEqual({ label: "#475569", value: "#0f172a", unit: "#475569" });
  });
});

describe("setpointInks", () => {
  it("dark page without bg_color: the expressions of before", () => {
    const d = setpointInks(undefined, true);
    expect(d.label).toBe("var(--brand-text-muted, #94a3b8)");
    expect(d.current).toBe("var(--brand-text-subtle, #64748b)");
    expect(d.fieldBg).toBe("var(--brand-bg, #0f172a)");
    expect(d.fieldText).toBe("var(--synoptic-text, var(--brand-text, #e2e8f0))");
  });
  it("light page, or a light bg_color: light field and dark inks", () => {
    const l = { label: "#475569", current: "#475569", fieldBg: "#f1f5f9", fieldBorder: "#cbd5e1",
      fieldText: "#0f172a", keyBg: "#e2e8f0", keyText: "#0f172a" };
    expect(setpointInks(undefined, false)).toEqual(l);
    expect(setpointInks("#f8fafc", true)).toEqual(l);
  });
  it("dark bg_color on a light page: the LVGL literals, not the page tone", () => {
    expect(setpointInks("#1e293b", false)).toEqual({ label: "#94a3b8", current: "#64748b", fieldBg: "#0f172a",
      fieldBorder: "#334155", fieldText: "#e2e8f0", keyBg: "#334155", keyText: "#e2e8f0" });
  });
});

describe("langSelectorText", () => {
  it("follows the box: dark default, light fill", () => {
    expect(langSelectorText(undefined, false)).toBe("#e2e8f0");
    expect(langSelectorText("#e2e8f0", true)).toBe("#0f172a");
  });
});

describe("alarmBellInks", () => {
  it("dark fill: the inks of before", () => {
    expect(alarmBellInks(undefined, false)).toEqual({ text: "#e2e8f0", mutedBg: "#334155", mutedText: "#64748b" });
  });
  it("light fill: dark text", () => {
    expect(alarmBellInks("#f8fafc", true)).toEqual({ text: "#0f172a", mutedBg: "#e2e8f0", mutedText: "#475569" });
  });
});

describe("progressBarValueText", () => {
  it("default dark track: the light ink of before", () => {
    expect(progressBarValueText(undefined)).toBe("#e2e8f0");
    expect(progressBarValueText("#1e293b")).toBe("#e2e8f0");
  });
  it("light track: dark ink", () => {
    expect(progressBarValueText("#e2e8f0")).toBe("#0f172a");
  });
});

// S3 of the object style; twin `button_style_tests` in `lvgl_render.rs`.
describe("langButtonText", () => {
  it("without fields: the inks of before", () => {
    expect(langButtonText(undefined, undefined, true)).toBe("#fff");
    expect(langButtonText(undefined, undefined, false)).toBe("var(--synoptic-text, #e2e8f0)");
  });
  it("bg_color is the inactive surface only", () => {
    expect(langButtonText(undefined, "#cbd5e1", true)).toBe("#fff");
    expect(langButtonText(undefined, "#cbd5e1", false)).toBe("#0f172a");
    expect(langButtonText(undefined, "#1b2a41", false)).toBe("#e2e8f0");
  });
  it("fill paints both states", () => {
    expect(langButtonText("#ffffff", "#334155", true)).toBe("#0f172a");
  });
});
