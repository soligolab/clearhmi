/** The pinned values window of the trend (10-12-2026, the maintainer: «se premo
 *  in un punto per vedere i valori delle tracce appena rilascio spariscono […]
 *  se premo in un punto si mostra la finestra e rimane in quel punto»). Plan
 *  `docs/plans/2026-12-10-grafici-trend-e-barre.md`, T1. The gesture rules are
 *  tested on the shared fixture (`trendGesture.test.ts`); here the drawing. */
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { afterAll, beforeEach, describe, expect, it, vi } from "vitest";
import { trendScene } from "./trendScene";
import type { Sample } from "@/types";

const history = vi.hoisted(() => ({ served: 0, samples: [] as Sample[] }));

vi.mock("@/api/client", async () => {
  const real = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  return {
    ...real,
    api: {
      getHistory: async () => { history.served++; return history.samples; },
      getHistoryBuckets: async () => [],
      getAlarmHistory: async () => [],
      exportHistoryCsv: () => {},
    },
  };
});

import "../src/i18n/index";
import { TrendCanvas } from "@/canvas/TrendCanvas";

if (typeof window.PointerEvent === "undefined") {
  class PointerEventShim extends MouseEvent {
    pointerId: number;
    pointerType: string;
    constructor(type: string, init: PointerEventInit = {}) {
      super(type, init);
      this.pointerId = init.pointerId ?? 1;
      this.pointerType = init.pointerType ?? "mouse";
    }
  }
  (window as unknown as { PointerEvent: unknown }).PointerEvent = PointerEventShim;
}

/** A 2D context that records the texts drawn. */
type Call = { fn: string; args: unknown[] };
const calls: Call[] = [];
vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(
  (() => new Proxy({} as Record<string, unknown>, {
    get(target, prop: string) {
      if (prop === "measureText") return (s: string) => ({ width: s.length * 6 });
      if (prop in target) return target[prop];
      return (...args: unknown[]) => { calls.push({ fn: prop, args }); };
    },
    set(target, prop: string, v) { target[prop] = v; return true; },
  })) as unknown as HTMLCanvasElement["getContext"],
);
afterAll(() => { vi.restoreAllMocks(); });

/** The texts on the chart now: the last background pass and the last reading pass. */
function lastTexts(): string[] {
  return trendScene(calls).filter((c) => c.fn === "fillText").map((c) => String(c.args[0]));
}
/** The reading window prints «label: value» for each trace. */
const readingShown = () => lastTexts().some((t) => t.startsWith("a: "));

const NOW = Date.now();
beforeEach(() => {
  calls.length = 0;
  history.served = 0;
  history.samples = Array.from({ length: 7 }, (_, i) => ({
    ts_ms: NOW - 600_000 + i * 100_000, value: 10 + i, quality: "Good" as const,
  }));
});

const rect = () => ({ left: 0, top: 0, width: 400, height: 200, right: 400, bottom: 200, x: 0, y: 0, toJSON: () => ({}) });

async function mount(onRangeSelect = vi.fn()) {
  const r = render(<TrendCanvas tags={["a"]} windowS={600} width={400} height={200} onRangeSelect={onRangeSelect} />);
  const canvas = r.container.querySelector("canvas")!;
  canvas.getBoundingClientRect = rect;
  await waitFor(() => expect(history.served).toBeGreaterThan(0));
  await act(async () => { await Promise.resolve(); });
  return { canvas, onRangeSelect };
}

const finger = (id: number, x: number, y = 100) => ({ pointerId: id, pointerType: "touch", button: 0, clientX: x, clientY: y });

describe("the pinned values window", () => {
  it("a tap pins it, and it stays after the release", async () => {
    const { canvas } = await mount();
    expect(readingShown()).toBe(false);
    await act(async () => {
      fireEvent.pointerDown(canvas, finger(1, 200));
      fireEvent.pointerUp(canvas, finger(1, 200));
    });
    expect(readingShown()).toBe(true);
  });

  it("a drag reads, and the window stays where the finger lifts", async () => {
    const { canvas } = await mount();
    await act(async () => {
      fireEvent.pointerDown(canvas, finger(2, 100));
      fireEvent.pointerMove(canvas, finger(2, 180));
      fireEvent.pointerMove(canvas, finger(2, 260));
      fireEvent.pointerUp(canvas, finger(2, 260));
    });
    expect(readingShown()).toBe(true);
  });

  it("a tap on the pinned line closes it", async () => {
    const { canvas } = await mount();
    await act(async () => {
      fireEvent.pointerDown(canvas, finger(3, 200));
      fireEvent.pointerUp(canvas, finger(3, 200));
    });
    expect(readingShown()).toBe(true);
    await act(async () => {
      fireEvent.pointerDown(canvas, finger(4, 205));
      fireEvent.pointerUp(canvas, finger(4, 205));
    });
    expect(readingShown()).toBe(false);
  });

  it("the window stays while a hold-and-drag selects a zoom", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const { canvas, onRangeSelect } = await mount();
      await act(async () => {
        fireEvent.pointerDown(canvas, finger(5, 300));
        fireEvent.pointerUp(canvas, finger(5, 300));
      });
      expect(readingShown()).toBe(true);
      await act(async () => { fireEvent.pointerDown(canvas, finger(6, 80)); });
      await act(async () => { vi.advanceTimersByTime(600); });
      await act(async () => { fireEvent.pointerMove(canvas, finger(6, 160)); });
      // During the selection the pinned window is still drawn.
      expect(readingShown()).toBe(true);
      await act(async () => { fireEvent.pointerUp(canvas, finger(6, 160)); });
      expect(onRangeSelect).toHaveBeenCalledTimes(1);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("the readings with the unit and the decimals of the tag (phase T3)", () => {
  it("the current value and the pinned window use them", async () => {
    history.samples = history.samples.map((s, i) => ({ ...s, value: 10.24 + i }));
    const r = render(
      <TrendCanvas tags={["a"]} windowS={600} width={400} height={200} seriesUnits={["°C"]} seriesDecimals={[1]} />,
    );
    const canvas = r.container.querySelector("canvas")!;
    canvas.getBoundingClientRect = rect;
    await waitFor(() => expect(history.served).toBeGreaterThan(0));
    await act(async () => { await Promise.resolve(); });
    expect(lastTexts()).toContain("16.2 °C");
    await act(async () => {
      fireEvent.pointerDown(canvas, finger(9, 200));
      fireEvent.pointerUp(canvas, finger(9, 200));
    });
    const reading = lastTexts().find((t) => t.startsWith("a: "));
    expect(reading).toMatch(/^a: \d+\.\d °C$/);
  });
});

/** The panel slow on the charts (plan 2026-12-12): a move of the pointer draws
 *  only the reading over a copy of the background; the traces are drawn again
 *  only when the data or the view change. */
describe("a move redraws only the reading", () => {
  const traceSegments = () => calls.filter((c) => c.fn === "lineTo").length;

  it("a mouse moving over the chart draws no trace segment", async () => {
    const { canvas } = await mount();
    const before = traceSegments();
    expect(before).toBeGreaterThan(0);
    let moves = 0;
    for (let x = 60; x < 340; x += 20) {
      // One act per move: one render, one reading pass each.
      await act(async () => { fireEvent.pointerMove(canvas, { pointerId: 9, pointerType: "mouse", clientX: x, clientY: 100 }); });
      moves++;
    }
    // The crosshair is one segment for each move; the traces add none.
    expect(traceSegments() - before).toBeLessThanOrEqual(moves);
    expect(readingShown()).toBe(true);
    expect(calls.filter((c) => c.fn === "drawImage").length).toBeGreaterThanOrEqual(moves);
  });

  it("the traces are clipped to the plot, as on the LVGL panel", async () => {
    // A pan moves only the pixels of the plot: a piece of a trace in the
    // margins stayed still under the finger (test of the dev.47 on the TC620).
    await mount();
    const scene = trendScene(calls);
    const clipAt = scene.findIndex((c, i) => c.fn === "clip" && scene[i - 1]?.fn === "rect");
    expect(clipAt).toBeGreaterThan(0);
    // The plot of a 400×200 trace with one tag: 6 px on the left, 48 px on the right; on top it
    // starts under the row of buttons (4 + 28 + 2 + 5 = 39 px, «⬇ CSV» over the axis, 13-12-2026).
    expect(scene[clipAt - 1].args.slice(0, 3)).toEqual([6, 39, 346]);
    const restoreAt = scene.findIndex((c, i) => i > clipAt && c.fn === "restore");
    expect(restoreAt).toBeGreaterThan(clipAt);
    expect(scene.slice(clipAt, restoreAt).filter((c) => c.fn === "stroke").length).toBeGreaterThan(0);
  });

  it("a change of the traces draws them again", async () => {
    const r = render(<TrendCanvas tags={["a"]} windowS={600} width={400} height={200} lineColor="#ff0000" />);
    await waitFor(() => expect(history.served).toBeGreaterThan(0));
    await act(async () => { await Promise.resolve(); });
    const before = traceSegments();
    await act(async () => { r.rerender(<TrendCanvas tags={["a"]} windowS={600} width={400} height={200} lineColor="#00ff00" />); });
    expect(traceSegments()).toBeGreaterThan(before + 3);
  });
});
