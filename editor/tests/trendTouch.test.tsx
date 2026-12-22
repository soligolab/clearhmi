/** The drag-to-zoom of the trend with a finger (collaudo of the dev.9 on the
 *  TC620, 29-11-2026): a finger drag selected nothing and the page swipe
 *  changed page; a redraw during the selection lost it. The trend now uses
 *  pointer events with capture, as the slider. */
import { act, fireEvent, render } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

vi.mock("@/api/client", async () => {
  const real = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  return {
    ...real,
    api: {
      getHistory: async () => [],
      getHistoryBuckets: async () => [],
      getAlarmHistory: async () => [],
      exportHistoryCsv: () => {},
    },
  };
});

import "../src/i18n/index";
import { TrendCanvas } from "@/canvas/TrendCanvas";
import { partitoSuUnGestoProprio } from "@/runtime-view/scorrimentoPagine";

// jsdom has no PointerEvent: a MouseEvent with the pointer fields keeps clientX.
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
  () => new Proxy({}, {
    get: (_t, p) => (p === "measureText" ? (s: string) => ({ width: s.length * 6 }) : () => {}),
    set: () => true,
  }) as unknown as CanvasRenderingContext2D,
);

function trend(onRangeSelect: (a: number, b: number) => void, tags = ["a"]) {
  return <TrendCanvas tags={tags} windowS={3600} width={400} height={200} onRangeSelect={onRangeSelect} />;
}

describe("the trend with a finger", () => {
  const rect = () => ({ left: 0, top: 0, width: 400, height: 200, right: 400, bottom: 200, x: 0, y: 0, toJSON: () => ({}) });

  it("a finger drag reads the values, it does not zoom (29-11-2026)", async () => {
    const onRangeSelect = vi.fn();
    const { container } = render(trend(onRangeSelect));
    const canvas = container.querySelector("canvas")!;
    canvas.getBoundingClientRect = rect;
    await act(async () => {
      fireEvent.pointerDown(canvas, { pointerId: 3, pointerType: "touch", button: 0, clientX: 100, clientY: 100 });
      fireEvent.pointerMove(canvas, { pointerId: 3, pointerType: "touch", clientX: 200, clientY: 100 });
      fireEvent.pointerMove(canvas, { pointerId: 3, pointerType: "touch", clientX: 300, clientY: 100 });
      fireEvent.pointerUp(canvas, { pointerId: 3, pointerType: "touch", clientX: 300, clientY: 100 });
    });
    expect(onRangeSelect).not.toHaveBeenCalled();
  });

  it("held still for half a second, the finger selects a zoom, also across a redraw", async () => {
    vi.useFakeTimers();
    try {
      const onRangeSelect = vi.fn();
      const { container, rerender } = render(trend(onRangeSelect));
      const canvas = container.querySelector("canvas")!;
      canvas.getBoundingClientRect = rect;
      await act(async () => {
        fireEvent.pointerDown(canvas, { pointerId: 7, pointerType: "touch", button: 0, clientX: 100, clientY: 100 });
      });
      await act(async () => { vi.advanceTimersByTime(600); });
      await act(async () => {
        fireEvent.pointerMove(canvas, { pointerId: 7, pointerType: "touch", clientX: 200, clientY: 102 });
      });
      // New data arrive while the finger is down: the selection stays.
      rerender(trend(onRangeSelect, ["a"]));
      await act(async () => {
        fireEvent.pointerMove(canvas, { pointerId: 7, pointerType: "touch", clientX: 300, clientY: 103 });
        fireEvent.pointerUp(canvas, { pointerId: 7, pointerType: "touch", clientX: 300, clientY: 103 });
      });
      expect(onRangeSelect).toHaveBeenCalledTimes(1);
      const [from, to] = onRangeSelect.mock.calls[0];
      expect(to).toBeGreaterThan(from);
    } finally {
      vi.useRealTimers();
    }
  });

  it("the mouse drag still selects a zoom at once", async () => {
    const onRangeSelect = vi.fn();
    const { container } = render(trend(onRangeSelect));
    const canvas = container.querySelector("canvas")!;
    canvas.getBoundingClientRect = rect;
    await act(async () => {
      fireEvent.pointerDown(canvas, { pointerId: 1, pointerType: "mouse", button: 0, clientX: 100, clientY: 100 });
    });
    await act(async () => {
      fireEvent.pointerMove(canvas, { pointerId: 1, pointerType: "mouse", clientX: 300, clientY: 100 });
    });
    await act(async () => {
      fireEvent.pointerUp(canvas, { pointerId: 1, pointerType: "mouse", clientX: 300, clientY: 100 });
    });
    expect(onRangeSelect).toHaveBeenCalledTimes(1);
  });

  it("the page swipe leaves the trend alone", () => {
    const { container } = render(trend(() => {}));
    expect(partitoSuUnGestoProprio(container.querySelector("canvas"))).toBe(true);
    expect((container.querySelector("canvas") as HTMLCanvasElement).style.touchAction).toBe("none");
  });
});
