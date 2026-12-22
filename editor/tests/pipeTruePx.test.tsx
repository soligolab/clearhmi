/** A pipe in a scaled faceplate keeps the pixel size of its ends, outline,
 *  flow, dashes and default width, as on LVGL (collaudo of sws-validator,
 *  page v_p1, defects 1-5, 02-12-2026). `trueStrokeChild` gives the child
 *  `px_unit = 1 / s`; here the child is drawn as it comes out of it. */
import { render } from "@testing-library/react";
import { describe, it, expect } from "vitest";
import "../src/i18n/index";
import { SvgObject } from "../src/canvas/SvgCanvas";
import { stileTubo, svgTubo } from "../src/canvas/stiliTubo";
import { trueStrokeChild } from "../src/canvas/faceplateLayout";
import type { SynopticObject } from "../src/types";

const base = {
  id: "p", type: "pipe", x: 0, y: 0,
  points: [{ x: 0, y: 0 }, { x: 200, y: 0 }],
} as unknown as SynopticObject;

const draw = (o: SynopticObject) => render(
  <svg>
    <SvgObject obj={o} objects={[o]} tagValues={{}} selected={false} isEditMode={false}
      customSymbols={[]} faceplates={[]} />
  </svg>,
).container;

/** On screen: user units times the faceplate factor. */
const screen = (v: string | null, s: number) => Number(v) * s;

describe("pipe in a scaled faceplate: pixel constants in true pixels", () => {
  for (const s of [0.6, 1, 1.5, 2]) {
    it(`the end arrow is 25 px for stroke_width 5, factor ${s} (defect 1)`, () => {
      const c = draw(trueStrokeChild({ ...base, stroke_width: 5, end_marker: "arrow" } as SynopticObject, s));
      const m = c.querySelector("marker")!;
      expect(m.getAttribute("markerUnits")).toBe("userSpaceOnUse");
      expect(screen(m.getAttribute("markerWidth"), s)).toBeCloseTo(25, 6);
    });

    it(`the flow dashes are 6/14 px and the stripe 2 px minimum, factor ${s} (defect 3)`, () => {
      const c = draw(trueStrokeChild({ ...base, stroke_width: 4, pipe_flow: true } as SynopticObject, s));
      const flow = c.querySelector('path[data-anim="1"]')!;
      const [a, b] = flow.getAttribute("stroke-dasharray")!.split(" ").map(Number);
      expect(a * s).toBeCloseTo(6, 3);
      expect(b * s).toBeCloseTo(14, 3);
      expect(screen(flow.getAttribute("stroke-width"), s)).toBeCloseTo(2, 6);
      const style = flow.getAttribute("style") ?? "";
      if (s === 1) expect(style).not.toContain("--flow-px");
      else expect(style).toContain(`--flow-px: ${1 / s}`);
    });

    it(`a pipe without stroke_width is 8 px wide, factor ${s} (defect 4)`, () => {
      const c = draw(trueStrokeChild({ ...base } as SynopticObject, s));
      const body = c.querySelectorAll("path")[0];
      expect(screen(body.getAttribute("stroke-width"), s)).toBeCloseTo(8, 6);
    });

    it(`the outline of the tube style is 1 px each side, factor ${s} (defect 5)`, () => {
      const c = draw(trueStrokeChild({ ...base, stroke_width: 6, pipe_style: "tube" } as SynopticObject, s));
      const outer = c.querySelectorAll("path")[0];
      expect(screen(outer.getAttribute("stroke-width"), s)).toBeCloseTo(8, 6);
    });

    it(`stroke_dasharray of a pipe, a line and a polyline is in pixels, factor ${s}`, () => {
      for (const type of ["pipe", "line", "polyline"]) {
        const o = { ...base, type, x2: 200, y2: 0, stroke_width: 2, stroke_dasharray: "6,3" } as unknown as SynopticObject;
        const c = draw(trueStrokeChild(o, s));
        const el = c.querySelector("[stroke-dasharray]")!;
        const [a, b] = el.getAttribute("stroke-dasharray")!.split(/[ ,]/).map(Number);
        expect(a * s).toBeCloseTo(6, 3);
        expect(b * s).toBeCloseTo(3, 3);
      }
    });
  }
});

describe("svgTubo with px: the 2.5D outline and the arrow minimum (defects 2 and 5)", () => {
  const metallo = stileTubo("metallo")!;
  const tubo = (k: number, estremita: [string | undefined, string | undefined] = [undefined, undefined]) => svgTubo({
    id: "t", punti: [{ x: 0, y: 0 }, { x: 100 * k, y: 0 }], stile: metallo, d: 2 * k,
    materiali: {}, volume: 1, contorno: ["#000", 1], estremita, bocche: [undefined, undefined], px: k,
  });

  it("the outline is w + 2 px, in units of the drawing", () => {
    expect(tubo(1)).toContain('stroke="#000" stroke-width="4"');
    expect(tubo(2)).toContain('stroke="#000" stroke-width="8"');
  });

  it("the arrow has a minimum of 6 px, not 6 units", () => {
    // w = 2 px: the minimum decides. Tip at x 100k, base at 100k − 1.1·6k.
    expect(tubo(1, [undefined, "arrow"])).toContain("93.4,");
    expect(tubo(2, [undefined, "arrow"])).toContain("186.8,");
  });
});
