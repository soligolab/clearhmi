import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import {
  IDLE, LIVE_VIEW, applyView, buttonSide, isLive, legendFits, panDeltaMs, plotTop, step, viewRange,
  type GestureContext, type GestureEffect, type GestureEvent, type TimeRange, type ViewOp,
} from "@/canvas/trendGesture";

// The same cases as `hmi-core/src/trend_gesture.rs`: the two engines must
// answer a gesture in the same way.
const fx = JSON.parse(readFileSync(resolve(__dirname, "../../tests/fixtures/trend-gestures.json"), "utf8")) as {
  base: GestureContext;
  cases: {
    name: string;
    context?: Partial<GestureContext>;
    events: GestureEvent[];
    effects: GestureEffect[][];
    final: string;
  }[];
  views: {
    windowMs: number;
    cases: {
      name: string;
      steps: { now: number; op: ViewOp; range: TimeRange; live: boolean; zooms: number }[];
    }[];
  };
  panDelta: { dx: number; plotW: number; spanMs: number; deltaMs: number }[];
  buttonSide: { w: number; h: number; pct?: number; side: number }[];
  plotTop: { legend: boolean; buttons: boolean; side: number; font: number; top: number; legendY: number }[];
  legendFits: { widths: number[]; available: number; fits: boolean }[];
};

describe("trend view stack (shared fixture)", () => {
  for (const k of fx.views.cases) {
    it(k.name, () => {
      let v = LIVE_VIEW;
      k.steps.forEach((s, i) => {
        v = applyView(v, s.op, fx.views.windowMs, s.now);
        const got = { range: viewRange(v, fx.views.windowMs, s.now), live: isLive(v), zooms: v.zooms.length };
        expect(got, `step ${i}`).toEqual({ range: s.range, live: s.live, zooms: s.zooms });
      });
    });
  }
  it("pixels to milliseconds", () => {
    for (const c of fx.panDelta) expect(panDeltaMs(c.dx, c.plotW, c.spanMs)).toBe(c.deltaMs);
  });
  it("the side of the buttons", () => {
    for (const c of fx.buttonSide) expect(buttonSide(c.w, c.h, c.pct), `${c.w} x ${c.h} at ${c.pct}`).toBe(c.side);
  });
  it("a legend fits its row, or becomes the entry that opens the list", () => {
    expect(fx.legendFits.length).toBeGreaterThan(0);
    for (const c of fx.legendFits) expect(legendFits(c.widths, c.available), JSON.stringify(c)).toBe(c.fits);
  });
  it("the top of the plot: under the row of buttons when it is there", () => {
    expect(fx.plotTop.length).toBeGreaterThan(0);
    for (const c of fx.plotTop) {
      expect(plotTop(c.legend, c.buttons, c.side, c.font), JSON.stringify(c)).toEqual({ top: c.top, legendY: c.legendY });
      // The top number of the axis (centred on `top`) starts under the buttons.
      if (c.buttons) expect(c.top - c.font / 2).toBeGreaterThan(4 + c.side);
    }
  });
});

describe("trend gestures (shared fixture)", () => {
  for (const k of fx.cases) {
    it(k.name, () => {
      const ctx: GestureContext = { ...fx.base, ...k.context };
      let state = IDLE;
      const seen: GestureEffect[][] = [];
      for (const e of k.events) {
        const r = step(state, e, ctx);
        state = r.state;
        seen.push(r.effects);
      }
      expect(seen).toEqual(k.effects);
      expect(state.phase).toBe(k.final);
    });
  }
});
