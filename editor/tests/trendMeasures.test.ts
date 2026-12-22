import { describe, expect, it, vi, afterEach } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import {
  formatDuration, formatIntegral, formatOn, formatReading, formatSlope, formatValue, measureTexts,
  type MeasureTexts,
} from "@/canvas/trendMeasures";
import { api } from "@/api/client";
import type { TraceMeasures } from "@/types";

// The same cases as `hmi-core/src/trend_measures.rs`: the browser and the
// panel write the same texts for the readings and the measures (phase T3).
const fx = JSON.parse(readFileSync(resolve(__dirname, "../../tests/fixtures/trend-measures.json"), "utf8")) as {
  format: {
    reading: { value: number; decimals?: number; unit?: string; text: string }[];
    duration: { ms: number; text: string }[];
    integral: { integral_h: number; unit: string; text: string }[];
    slope: { slope_per_h: number; decimals?: number; unit?: string; text: string }[];
    on: { on_ms: number; covered_ms: number; text: string }[];
    texts: { name: string; measures: TraceMeasures; unit?: string; decimals?: number; dt_ms: number; texts: MeasureTexts }[];
  };
};

describe("trend measures — the texts of the fixture", () => {
  it("the readings", () => {
    for (const k of fx.format.reading) {
      expect(formatReading(k.value, k.decimals, k.unit), `${k.value} ${k.decimals} ${k.unit}`).toBe(k.text);
    }
  });

  it("the durations", () => {
    for (const k of fx.format.duration) expect(formatDuration(k.ms), `${k.ms} ms`).toBe(k.text);
  });

  it("the integrals", () => {
    for (const k of fx.format.integral) {
      expect(formatIntegral(k.integral_h, k.unit), `${k.integral_h} ${k.unit}`).toBe(k.text);
    }
  });

  it("the slopes", () => {
    for (const k of fx.format.slope) {
      expect(formatSlope(k.slope_per_h, k.decimals, k.unit), `${k.slope_per_h} ${k.unit}`).toBe(k.text);
    }
  });

  it("the times on", () => {
    for (const k of fx.format.on) expect(formatOn(k.on_ms, k.covered_ms)).toBe(k.text);
  });

  it("all the texts of a trace", () => {
    for (const k of fx.format.texts) {
      expect(measureTexts(k.measures, k.unit, k.decimals, k.dt_ms), k.name).toEqual(k.texts);
    }
  });

  it("formatValue is the fmtValue of the trend", () => {
    expect(formatValue(5)).toBe("5");
    expect(formatValue(-12)).toBe("-12");
    expect(formatValue(0.375)).toBe("0.38");
    expect(formatValue(1234.56)).toBe("1235");
  });
});

describe("api.getHistoryMeasures", () => {
  afterEach(() => vi.restoreAllMocks());

  const answer = (status: number, body: unknown) =>
    vi.spyOn(globalThis, "fetch").mockResolvedValue(
      new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } }),
    );

  it("asks the route with the tags and the interval", async () => {
    const spy = answer(200, { from_ms: 1, to_ms: 2, measures: [] });
    const r = await api.getHistoryMeasures(["a", "b"], 1000, 2000);
    expect(r).toEqual({ from_ms: 1, to_ms: 2, measures: [] });
    const url = String(spy.mock.calls[0][0]);
    expect(url).toContain("/api/history/measures?");
    expect(url).toContain("tags=a%2Cb");
    expect(url).toContain("from_ms=1000");
    expect(url).toContain("to_ms=2000");
  });

  it("gives null from a runtime without the route", async () => {
    answer(404, "not found");
    expect(await api.getHistoryMeasures(["a"], 1000, 2000)).toBeNull();
  });

  it("gives null from an older runtime that reads «measures» as a tag", async () => {
    answer(200, []);
    expect(await api.getHistoryMeasures(["a"], 1000, 2000)).toBeNull();
  });
});
