import { describe, expect, it } from "vitest";
import { readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { autoTicks, barLayout, fitText, type BarLayout, type BarLayoutInput } from "@/canvas/barChart/barLayout";
import { estimateTextWidth } from "@/canvas/textWidth";

// The same cases as `hmi-core/src/bar_layout.rs`: the browser and the panel
// draw the bar chart with the same layout (phases B1 and B2 of the trend and
// bar chart plan). The cases measure the texts with the estimate. With HMI_RIGENERA_BAR_LAYOUT=1 the layouts are written again
// from the inputs: look at the diff before the commit.
const path = resolve(__dirname, "../../tests/fixtures/bar-layout.json");
const fx = JSON.parse(readFileSync(path, "utf8")) as {
  _comment: string;
  cases: { name: string; input: BarLayoutInput; layout: BarLayout }[];
};

/** The same JSON, with numbers within 1e-6. */
function same(a: unknown, b: unknown, at: string): string | null {
  if (typeof a === "number" && typeof b === "number") return Math.abs(a - b) <= 1e-6 ? null : `${at}: ${a} != ${b}`;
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

describe("bar chart layout — the cases of the fixture", () => {
  if (process.env.HMI_RIGENERA_BAR_LAYOUT === "1") {
    it("writes the layouts again", () => {
      for (const k of fx.cases) k.layout = barLayout(k.input);
      writeFileSync(path, JSON.stringify(fx, null, 1) + "\n");
    });
    return;
  }

  for (const k of fx.cases) {
    it(k.name, () => {
      // Through JSON, as Rust reads it: an absent field is null.
      const got = JSON.parse(JSON.stringify(barLayout(k.input)));
      expect(same(got, k.layout, "layout")).toBeNull();
    });
  }

  it("a value that is not a number counts as 0", () => {
    const base = fx.cases[0].input;
    const zero = barLayout({ ...base, values: base.values.map((v, i) => (i === 0 ? 0 : v)) });
    expect(barLayout({ ...base, values: base.values.map((v, i) => (i === 0 ? Number.NaN : v)) })).toEqual(zero);
  });

  it("with the font size 10 the bands are the numbers of the web before B1", () => {
    const k = fx.cases[0];
    // 220 high: 20 above, 28 for the names under the columns.
    expect(k.layout.plot).toEqual({ x: 8, y: 20, w: 274, h: 172 });
  });
});

describe("bar chart layout — a text is never cut (phase B2)", () => {
  // 0.6 × 10 = 6 px for each character, as in `bar_layout.rs`.
  const m = estimateTextWidth;
  it("a text is whole, shortened with «…», or absent", () => {
    expect(fitText("Pump", 10, 24, m)).toBe("Pump");
    expect(fitText("Heat pump", 10, 30, m)).toBe("Heat…");
    // The space before «…» goes away.
    expect(fitText("Heat pump", 10, 36, m)).toBe("Heat…");
    expect(fitText("Heat pump", 10, 11, m)).toBeNull();
    expect(fitText("", 10, 100, m)).toBeNull();
  });

  it("the layout takes the measure of the renderer", () => {
    const input = fx.cases[0].input;
    // A font three times as wide: 18 px a character, «Tank A» 108 px in a
    // column of 91 px.
    const wide = barLayout(input, (t, size) => m(t, size) * 3);
    expect(wide.bars.map((b) => b.label?.text)).toEqual(["Tan…", "Tan…", "Tan…"]);
  });
});

describe("bar chart layout — the shared scale and the grid (phase B3)", () => {
  it("without bar_ticks, about one tick every four lines of text, from 3 to 11", () => {
    expect(autoTicks(172, 10)).toBe(5);
    expect(autoTicks(40, 10)).toBe(3);
    expect(autoTicks(1000, 10)).toBe(11);
    expect(autoTicks(168, 14)).toBe(4);
  });

  it("the grid fields do nothing when they are absent", () => {
    const input = fx.cases[0].input;
    const set = barLayout({ ...input, gridStyle: "lines", gridWidth: 1, gridMajorEvery: 1, zeroLine: true });
    expect(set).toEqual(barLayout(input));
  });

  it("a minor line is never on a tick", () => {
    const k = fx.cases.find((c) => c.name.startsWith("B3: dashed grid"));
    expect(k).toBeDefined();
    const majors = new Set(k!.layout.grid.filter((g) => !g.minor).map((g) => g.line.y0.toFixed(6)));
    for (const g of k!.layout.grid.filter((x) => x.minor)) expect(majors.has(g.line.y0.toFixed(6))).toBe(false);
  });
});
