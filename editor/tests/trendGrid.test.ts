import { describe, expect, it } from "vitest";
import { readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { trendGrid, trendOwnAxis, type TrendGrid, type TrendGridInput, type TrendOwnAxis } from "@/canvas/trendGrid";

// The same cases as `hmi-core/src/trend_grid.rs`: the browser and the panel
// draw the grid and the value axis of the trend in the same way (phase G1 of
// the trend and bar chart plan). With HMI_RIGENERA_TREND_GRID=1 the outputs
// are written again from the inputs: look at the diff before the commit.
const path = resolve(__dirname, "../../tests/fixtures/trend-grid.json");
const fx = JSON.parse(readFileSync(path, "utf8")) as {
  _comment: string;
  cases: { name: string; input: TrendGridInput; grid: TrendGrid | null }[];
  own: { name: string; lo: number; hi: number; axis: TrendOwnAxis | null }[];
};

/** The same JSON, with numbers within 1e-9. */
function same(a: unknown, b: unknown, at: string): string | null {
  if (typeof a === "number" && typeof b === "number") return Math.abs(a - b) <= 1e-9 ? null : `${at}: ${a} != ${b}`;
  if (Array.isArray(a) && Array.isArray(b)) {
    if (a.length !== b.length) return `${at}: ${a.length} items != ${b.length}`;
    for (let i = 0; i < a.length; i++) { const e = same(a[i], b[i], `${at}[${i}]`); if (e) return e; }
    return null;
  }
  if (a && b && typeof a === "object" && typeof b === "object") {
    const keys = new Set([...Object.keys(a), ...Object.keys(b)]);
    for (const k of keys) {
      const e = same((a as Record<string, unknown>)[k] ?? null, (b as Record<string, unknown>)[k] ?? null, `${at}.${k}`);
      if (e) return e;
    }
    return null;
  }
  return a === b ? null : `${at}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`;
}

describe("trend grid — the cases of the fixture", () => {
  if (process.env.HMI_RIGENERA_TREND_GRID === "1") {
    it("writes the outputs again", () => {
      for (const k of fx.cases) k.grid = trendGrid(k.input);
      for (const k of fx.own) k.axis = trendOwnAxis(k.lo, k.hi);
      writeFileSync(path, JSON.stringify(fx, null, 1) + "\n");
    });
    return;
  }

  for (const k of fx.cases) {
    it(k.name, () => {
      const got = JSON.parse(JSON.stringify(trendGrid(k.input)));
      expect(same(got, k.grid, "grid")).toBeNull();
    });
  }
  for (const k of fx.own) {
    it(`own scale: ${k.name}`, () => {
      const got = JSON.parse(JSON.stringify(trendOwnAxis(k.lo, k.hi)));
      expect(same(got, k.axis, "axis")).toBeNull();
    });
  }
});

describe("trend grid — the rules", () => {
  it("the numbers are round and the scale from the values moves out to the step", () => {
    const g = trendGrid({ lo: 21.37, hi: 23.91, exact: false, log: false, shared: true });
    // The step 2.54 / 4 = 0.635 goes up to 1: not more numbers than the 5 of before.
    expect(g.ticks.map((t) => t.text)).toEqual(["21", "22", "23", "24"]);
    expect(g.lo).toBe(21);
    expect(g.hi).toBe(24);
  });

  it("a fixed scale keeps its ends, and an end that is not round has no number", () => {
    const g = trendGrid({ lo: 3, hi: 97, exact: true, log: false, shared: true });
    expect([g.lo, g.hi]).toEqual([3, 97]);
    expect(g.ticks.map((t) => t.value)).toEqual([25, 50, 75]);
  });

  it("without fields the grid is the lines at the ticks, 1 px, solid, without zero line", () => {
    const g = trendGrid({ lo: -10, hi: 30, exact: false, log: false, shared: true });
    expect(g.width).toBe(1);
    expect(g.dash).toEqual([]);
    expect(g.horizontal.every((l) => !l.minor)).toBe(true);
    expect(g.vertical.map((l) => l.f)).toEqual([0.25, 0.5, 0.75]);
    expect(g.zero).toBeNull();
  });

  it("the zero line comes with zero_line, only when zero is inside the scale", () => {
    expect(trendGrid({ lo: -10, hi: 30, exact: false, log: false, shared: true, zeroLine: true }).zero).toBeCloseTo(0.25);
    expect(trendGrid({ lo: 5, hi: 30, exact: false, log: false, shared: true, zeroLine: true }).zero).toBeNull();
  });

  it("no style draws no lines, but the numbers stay", () => {
    const g = trendGrid({ lo: 0, hi: 100, exact: true, log: false, shared: true, gridStyle: "none" });
    expect(g.horizontal).toEqual([]);
    expect(g.vertical).toEqual([]);
    expect(g.ticks.length).toBe(5);
  });

  it("without a shared trace there are no numbers, and the lines stay at the 4 divisions", () => {
    const g = trendGrid({ lo: 0, hi: 1, exact: false, log: false, shared: false });
    expect(g.ticks).toEqual([]);
    expect(g.horizontal.map((l) => l.f)).toEqual([0.25, 0.5, 0.75]);
  });
});
