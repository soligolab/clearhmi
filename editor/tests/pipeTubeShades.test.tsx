/** The shades of a `tube` pipe without `stroke` (S3 of the project object
 *  style, plan `docs/plans/2026-10-30-stile-grafico-di-progetto.md`: `home`
 *  gives `pipe_style: tube` to every pipe).
 *
 *  Two defects made a straight tube invisible on the web, while LVGL drew it:
 *  the automatic tone is a CSS variable, and the shades of it were
 *  `#NaNNaNNaN`; and a gradient in bounding-box units paints nothing on a
 *  path with no height (or no width). */
import { render } from "@testing-library/react";
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";
import type { SynopticObject } from "@/types";

import "../src/i18n/index";
import { SvgCanvas } from "@/canvas/SvgCanvas";

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
});
afterAll(() => {
  vi.unstubAllGlobals();
});

const tube = (points: { x: number; y: number }[], extra: Partial<SynopticObject> = {}) => ({
  id: "p", type: "pipe", x: 0, y: 0, width: 200, height: 10, pipe_style: "tube",
  stroke_width: 14, points, ...extra,
}) as unknown as SynopticObject;

const drawn = (obj: SynopticObject) =>
  render(<SvgCanvas objects={[obj]} tagValues={{}} />).container;

describe("a tube pipe", () => {
  it("without stroke has hex shades, not NaN", () => {
    const c = drawn(tube([{ x: 0, y: 50 }, { x: 200, y: 50 }]));
    expect(c.innerHTML).not.toContain("NaN");
    // Dark page (the default): the shades of the subtle grey #64748b.
    const stops = [...c.querySelectorAll("#pipe-grad-p stop")].map((s) => s.getAttribute("stop-color"));
    expect(stops[0]).toMatch(/^#[0-9a-f]{6}$/);
    expect(stops[2]).toMatch(/^#[0-9a-f]{6}$/);
  });

  it("straight horizontal: the shades go across it, in user units", () => {
    const g = drawn(tube([{ x: 0, y: 50 }, { x: 200, y: 50 }])).querySelector("#pipe-grad-p")!;
    expect(g.getAttribute("gradientUnits")).toBe("userSpaceOnUse");
    expect([g.getAttribute("y1"), g.getAttribute("y2")]).toEqual(["43", "57"]);
  });

  it("straight vertical: the shades go across it, in user units", () => {
    const g = drawn(tube([{ x: 30, y: 0 }, { x: 30, y: 200 }])).querySelector("#pipe-grad-p")!;
    expect(g.getAttribute("gradientUnits")).toBe("userSpaceOnUse");
    expect([g.getAttribute("x1"), g.getAttribute("x2")]).toEqual(["23", "37"]);
  });

  it("with a bend keeps the bounding-box gradient of before", () => {
    const g = drawn(tube([{ x: 0, y: 0 }, { x: 100, y: 0 }, { x: 100, y: 80 }])).querySelector("#pipe-grad-p")!;
    expect(g.getAttribute("gradientUnits")).toBeNull();
    expect(g.getAttribute("y2")).toBe("100%");
  });
});
