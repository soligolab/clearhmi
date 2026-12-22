/** The view of the trend (plan `docs/plans/2026-12-10-grafici-trend-e-barre.md`,
 *  T2; the maintainer, 10-12-2026: «se faccio zoom in un punto e poi nuovamente
 *  zoom non posso più tornare allo zoom precedente»). The stack rules are
 *  tested on the shared fixture (`trendGesture.test.ts`); here the canvas: ↶,
 *  ⟲, ◀/▶ and the pan, through the ranges it asks the history for. */
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { afterAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { Sample } from "@/types";

const history = vi.hoisted(() => ({ ranges: [] as [number, number][], samples: [] as Sample[] }));

vi.mock("@/api/client", async () => {
  const real = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  return {
    ...real,
    api: {
      getHistory: async (_tag: string, o: { fromMs: number; toMs: number }) => {
        history.ranges.push([o.fromMs, o.toMs]);
        return history.samples;
      },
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

vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(
  (() => new Proxy({} as Record<string, unknown>, {
    get(target, prop: string) {
      if (prop === "measureText") return (s: string) => ({ width: s.length * 6 });
      if (prop in target) return target[prop];
      return () => {};
    },
    set(target, prop: string, v) { target[prop] = v; return true; },
  })) as unknown as HTMLCanvasElement["getContext"],
);
afterAll(() => { vi.restoreAllMocks(); });

const NOW = Date.now();
beforeEach(() => {
  history.ranges = [];
  history.samples = Array.from({ length: 7 }, (_, i) => ({
    ts_ms: NOW - 600_000 + i * 100_000, value: 10 + i, quality: "Good" as const,
  }));
});

const rect = () => ({ left: 0, top: 0, width: 400, height: 200, right: 400, bottom: 200, x: 0, y: 0, toJSON: () => ({}) });

async function mount() {
  const r = render(<TrendCanvas tags={["a"]} windowS={600} width={400} height={200} zoomable />);
  const canvas = r.container.querySelector("canvas")!;
  canvas.getBoundingClientRect = rect;
  await waitFor(() => expect(history.ranges.length).toBeGreaterThan(0));
  await act(async () => { await Promise.resolve(); });
  const button = (text: string) => Array.from(r.container.querySelectorAll("button")).find((b) => b.textContent?.trim() === text);
  return { canvas, button, container: r.container };
}

const mouse = (x: number, y = 100, shiftKey = false) => ({ pointerId: 1, pointerType: "mouse", button: 0, clientX: x, clientY: y, shiftKey });

/** A mouse drag from x0 to x1 (Shift: a zoom box inside a zoom). */
async function drag(canvas: HTMLCanvasElement, x0: number, x1: number, shiftKey = false) {
  await act(async () => {
    fireEvent.pointerDown(canvas, mouse(x0, 100, shiftKey));
    fireEvent.pointerMove(canvas, mouse(x1, 104, shiftKey));
    fireEvent.pointerUp(canvas, mouse(x1, 104, shiftKey));
  });
  await act(async () => { await Promise.resolve(); });
}

const last = () => history.ranges[history.ranges.length - 1];

describe("the view of the trend", () => {
  it("two zooms and two ↶: back to the zoom before, then to live", async () => {
    const { canvas, button } = await mount();
    expect(button("↶")).toBeUndefined();
    expect(button("⟲")).toBeUndefined();
    await drag(canvas, 100, 200);
    const first = last();
    expect(first[1]).toBeLessThan(Date.now());
    expect(button("↶")).toBeDefined();
    expect(button("⟲")).toBeDefined();
    // Inside a zoom a plain drag pans: Shift draws the second zoom box.
    await drag(canvas, 150, 250, true);
    const second = last();
    expect(second[0]).toBeGreaterThan(first[0]);
    expect(second[1]).toBeLessThan(first[1]);
    await act(async () => { fireEvent.click(button("↶")!); });
    await waitFor(() => expect(last()).toEqual(first));
    await act(async () => { fireEvent.click(button("↶")!); });
    await waitFor(() => expect(button("↶")).toBeUndefined());
    expect(button("⟲")).toBeUndefined();
    await waitFor(() => expect(last()[1]).toBeGreaterThanOrEqual(NOW));
  });

  it("a drag inside a zoom pans it, and stops at now", async () => {
    const { canvas } = await mount();
    await drag(canvas, 100, 200);
    const zoom = last();
    const span = zoom[1] - zoom[0];
    // To the left: a later time, the same span.
    await drag(canvas, 200, 150);
    const moved = last();
    expect(moved[0]).toBeGreaterThan(zoom[0]);
    expect(moved[1] - moved[0]).toBe(span);
    // Far to the left, twice: never past now.
    await drag(canvas, 340, 10);
    await drag(canvas, 340, 10);
    expect(last()[1]).toBeLessThanOrEqual(Date.now());
    expect(last()[1] - last()[0]).toBe(span);
  });

  it("◀ ◀ moves back, ⟲ comes back to the present and clears ◀", async () => {
    const { button, container } = await mount();
    await act(async () => { fireEvent.click(button("◀")!); });
    await act(async () => { fireEvent.click(button("◀")!); });
    await waitFor(() => expect(container.textContent).toContain("-5m"));
    expect(last()[1]).toBeLessThan(Date.now() - 290_000);
    await act(async () => { fireEvent.click(button("⟲")!); });
    await waitFor(() => expect(container.textContent).not.toContain("-5m"));
    expect(button("⟲")).toBeUndefined();
    await waitFor(() => expect(last()[1]).toBeGreaterThanOrEqual(NOW));
  });
});
