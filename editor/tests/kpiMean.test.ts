import { describe, expect, it } from "vitest";
import { kpiMeanText, kpiWindowLabel } from "@/canvas/kpiMean";

// The same strings as `kpi_mean_tests` in sws-lvgl-viewer.
describe("the mean line of the kpi_tile", () => {
  it("is the same as on the LVGL panel", () => {
    expect(kpiWindowLabel(900)).toBe("15 min");
    expect(kpiWindowLabel(3600)).toBe("1 h");
    expect(kpiWindowLabel(5400)).toBe("1.5 h");
    expect(kpiWindowLabel(86400)).toBe("24 h");
    expect(kpiWindowLabel(10)).toBe("1 min");
    expect(kpiMeanText("media", 3600, 21.34, 1, "°C")).toBe("media 1 h: 21.3 °C");
    expect(kpiMeanText("avg", 900, 7, 0, "")).toBe("avg 15 min: 7");
  });
});
