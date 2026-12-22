/** The pipe flow and the expanded trend do not repaint the page at every frame
 *  (plan `docs/plans/2026-12-12-pannello-lento-sui-grafici.md`, C2; the TC620 at
 *  100 % of the GPU process with the 24 h trend of the Energy page expanded).
 *
 *  - The dashes of a flowing pipe move in 10 steps a period, about 12 times a
 *    second: the page is repainted at each step, not at every frame. A flow
 *    starts in phase with the clock of the page, so the pipes step together
 *    (bench: 55-60 Paint a second, against 74-100 out of phase). (One clock
 *    on the root, a registered CSS property, was measured and dropped: every
 *    element inherited it, and the style recalc went from 16 to 56 ms/s.)
 *  - With the expanded trend open, the animations of the page stop. */
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";
import type { SynopticObject } from "@/types";

vi.mock("@/api/client", async () => {
  const real = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  return {
    ...real,
    api: {
      ...real.api,
      getHistory: async () => [{ ts_ms: Date.now() - 1000, value: 1, quality: "Good" }, { ts_ms: Date.now(), value: 2, quality: "Good" }],
      getHistoryBuckets: async () => [],
      getAlarmHistory: async () => [],
      getHistoryMeasures: async () => ({ traces: [] }),
      exportHistoryCsv: () => {},
    },
  };
});

import "../src/i18n/index";
import i18n from "../src/i18n/index";
import { SvgCanvas } from "@/canvas/SvgCanvas";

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
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
});
afterAll(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const pipe = (extra: Partial<SynopticObject> = {}) => ({
  id: "p", type: "pipe", x: 0, y: 0, width: 200, height: 10,
  points: [{ x: 0, y: 0 }, { x: 200, y: 0 }], ...extra,
}) as unknown as SynopticObject;
const trend = { id: "tr", type: "trend", x: 0, y: 40, width: 300, height: 160, window_s: 60, trend_tags: [{ tag: "t" }] } as unknown as SynopticObject;

const root = (c: HTMLElement) => c.querySelector("svg")!;

describe("the pipe flow in steps", () => {
  it("the dashes move in 10 steps a period, and the sign of the flow tag gives the way", () => {
    const fwd = render(<SvgCanvas objects={[pipe({ pipe_flow: true })]} tagValues={{}} />).container;
    const flow = fwd.querySelector('path[data-anim="1"]')!;
    expect(flow.getAttribute("style")).toContain("hmi-flow 0.8s steps(10, end) infinite");
    const back = render(
      <SvgCanvas objects={[pipe({ pipe_flow: true, pipe_flow_tag: "q" })]} tagValues={{ q: { value: -3, quality: "Good", timestamp_ms: 0 } }} />,
    ).container;
    expect(back.querySelector('path[data-anim="1"]')!.getAttribute("style")).toContain("hmi-flow-rev 0.8s steps(10, end) infinite");
  });

  it("a flow starts in phase with the clock of the page, and again when it changes way", () => {
    const page = (v: number) => <SvgCanvas objects={[pipe({ pipe_flow: true, pipe_flow_tag: "q" })]} tagValues={{ q: { value: v, quality: "Good", timestamp_ms: 0 } }} />;
    const r = render(page(2));
    const flow = () => r.container.querySelector('path[data-anim="1"]') as SVGPathElement;
    const delay = () => Number(flow().style.animationDelay.replace("ms", ""));
    expect(flow().style.animationDelay).toMatch(/^-?\d+(\.\d+)?ms$/);
    expect(delay()).toBeLessThanOrEqual(0);
    expect(delay()).toBeGreaterThan(-800);
    expect(flow().dataset.flowWay).toBe("fwd");
    r.rerender(page(-2));
    expect(flow().dataset.flowWay).toBe("rev");
    expect(delay()).toBeGreaterThan(-800);
  });

  it("a flow that starts later steps with a flow already on the page, not with the clock", () => {
    // After a pause under the expanded trend the running flows are no longer
    // in phase with the clock of the page (test of the dev.47 on the TC620).
    const page = (q: number) => (
      <SvgCanvas
        objects={[pipe({ id: "a", pipe_flow: true }), pipe({ id: "b", y: 20, pipe_flow: true, pipe_flow_tag: "q" })]}
        tagValues={{ q: { value: q, quality: "Good", timestamp_ms: 0 } }} />
    );
    const r = render(page(0));
    const flows = () => [...r.container.querySelectorAll<SVGPathElement>('path[data-anim="1"]')];
    expect(flows()).toHaveLength(1);
    const running = flows()[0];
    // 1000 ms of local time with a delay of −300 ms: 500 ms into its period.
    Object.assign(running, {
      getAnimations: () => [{ effect: { getComputedTiming: () => ({ localTime: 1000, delay: -300 }) } }],
    });
    r.rerender(page(2));
    const started = flows().find((f) => f !== running);
    expect(started).toBeTruthy();
    expect(started!.style.animationDelay).toBe("-500ms");
  });

  it("the root does not animate", () => {
    const { container } = render(<SvgCanvas objects={[pipe({ pipe_flow: true })]} tagValues={{}} />);
    expect(root(container).style.animation).toBe("");
  });
});

describe("the expanded trend stops the animations of the page", () => {
  it("open: the root is paused; closed: it runs again", async () => {
    const { container } = render(<SvgCanvas objects={[pipe({ pipe_flow: true }), trend]} tagValues={{}} />);
    expect(root(container).hasAttribute("data-sws-paused")).toBe(false);
    const expand = await waitFor(() => {
      const b = [...container.querySelectorAll("button")].find((x) => x.title === i18n.t("canvas.espandiTrend"));
      expect(b).toBeTruthy();
      return b!;
    });
    await act(async () => { fireEvent.click(expand); });
    expect(root(container).getAttribute("data-sws-paused")).toBe("1");
    // The rule that pauses: the root and every animated object under it.
    const css = [...container.querySelectorAll("style")].map((s) => s.textContent).join("\n");
    expect(css).toMatch(/\[data-sws-paused\] \[data-anim\],\s*\[data-sws-paused\] \[data-blink\]\s*\{\s*animation-play-state: paused/);
    // Closed again: the page moves again.
    const close = [...container.querySelectorAll("button")].find((x) => x.textContent?.trim() === "✕");
    expect(close).toBeTruthy();
    await act(async () => { fireEvent.click(close!); });
    expect(root(container).hasAttribute("data-sws-paused")).toBe(false);
  });
});
