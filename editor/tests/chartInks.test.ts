// N2 of the project object style: the inks of trend, bar chart, pie and
// energy follow the surface under them. On a dark surface the literals of
// before; on a light one the dark counterparts. The LVGL twins have the same
// cases (`n2_*` tests in `trend.rs`, `barre.rs`, `energia.rs`, and
// `pie_ink_tests` in `lvgl_render.rs`).
import { describe, expect, it } from "vitest";
import { barInks, energyInks, energySurfaceIsLight, pieCenterText, pieLegendText, trendInks } from "../src/canvas/chartInks";

describe("chart inks (N2)", () => {
  it("the trend keeps its inks on dark and takes dark ones on light", () => {
    expect(trendInks(false)).toMatchObject({ badQuality: "#e2e8f0", legendText: "#cbd5e1", badge: "#94a3b8", axisLabels: "#64748b" });
    expect(trendInks(true)).toMatchObject({ badQuality: "#0f172a", legendText: "#0f172a", badge: "#475569", axisLabels: "#475569" });
  });

  it("the bar chart keeps its inks on dark and takes dark ones on light", () => {
    expect(barInks(false)).toMatchObject({ value: "#e2e8f0", label: "#94a3b8", tick: "#64748b", hiddenText: "#475569" });
    expect(barInks(true)).toMatchObject({ value: "#0f172a", label: "#475569", tick: "#475569", hiddenText: "#94a3b8" });
  });

  it("the pie follows the hole for the centre and the background for the legend", () => {
    expect(pieCenterText("#0f172a", true)).toBe("#e2e8f0");
    expect(pieCenterText("#ffffff", true)).toBe("#0f172a");
    expect(pieLegendText("#0f172a", false)).toBe("#94a3b8");
    expect(pieLegendText("#ffffff", true)).toBe("#475569");
    // Without a background the page decides.
    expect(pieLegendText(undefined, true)).toBe("#94a3b8");
    expect(pieLegendText(undefined, false)).toBe("#475569");
  });

  it("the energy object follows its background, #1e293b without one", () => {
    expect(energySurfaceIsLight(undefined, false)).toBe(false);
    expect(energySurfaceIsLight("#f8fafc", true)).toBe(true);
    expect(energyInks(false)).toMatchObject({ text: "#e2e8f0", subtle: "#94a3b8", tile: "#0f172a" });
    expect(energyInks(true)).toMatchObject({ text: "#0f172a", subtle: "#475569", tile: "#f1f5f9" });
  });
});
