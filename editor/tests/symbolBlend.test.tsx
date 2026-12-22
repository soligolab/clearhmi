/** A signal with `blend` on the web (plan docs/plans/2026-12-02-dissolvenza-fra-le-foto-del-simbolo.md):
 *  between two ranges the look of the next entry is drawn over the layer, with the opacity of the
 *  position in the range. The calculation has its cases in `tests/fixtures/symbol-pieces.json`. */
import { render, cleanup } from "@testing-library/react";
import { describe, it, expect, afterEach } from "vitest";
import { SimboloLibSvg } from "../src/symbols/lib/SimboloLib";
import { signalValue, valoriParti } from "../src/symbols/lib/libreria";
import type { ManifestLib, SignalEntry, SimboloLib } from "../src/symbols/lib/manifest";
import type { DescrizioneSimbolo } from "../src/types";
import { blendSpan, tryPartValues } from "../src/symbols/editor/tryValues";

afterEach(cleanup);

const SVG = [
  `<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100" viewBox="0 0 100 100">`,
  `  <defs>`,
  `  </defs>`,
  `  <g id="sky" data-layer="part" fill="#64748b" stroke="#1c2329">\n    <rect x="0" y="0" width="100" height="100"/>\n  </g>`,
  `</svg>`,
  "",
].join("\n");

const entries: SignalEntry[] = [
  { value_min: 0, value_max: 10, color: "#000011" },
  { value_min: 10, value_max: 50, color: "#ff8800" },
  { value_min: 50, value_max: 101, color: "#88ccff" },
];

function draw(blend: boolean, value: unknown, list = entries) {
  const sim: SimboloLib = {
    id: "prj:sky", file: "prj/sky.svg", family: "project", kind: "project", label: "x",
    viewBox: [100, 100], body: "body-pump", materials: [],
    parts: [{ id: "sky", kind: "signal", color: "#64748b", entries: list, blend: blend || undefined }],
  };
  const manifesto: ManifestLib = { version: "t", materials: { "body-pump": "#2f6fa8" }, symbols: [sim] };
  const parti = valoriParti(sim.parts, { sky: { value: value as number } }, () => undefined);
  const { container } = render(
    <svg><SimboloLibSvg sim={sim} svg={SVG} manifesto={manifesto} prefisso="t" x={0} y={0} w={100} h={100}
      valori={{ corpo: null, gira: false, periodoS: 2, parti }} /></svg>,
  );
  return {
    base: container.querySelector(`[data-strato="sky"]`) as SVGGElement,
    over: container.querySelector(`[data-blend="sky"]`) as SVGGElement | null,
  };
}

describe("a signal with blend, on the web", () => {
  it("draws the next entry over the layer, with the opacity of the position in the range", () => {
    const { base, over } = draw(true, 20);
    expect(base.innerHTML).toContain(`fill="#ff8800"`);
    expect(over).not.toBeNull();
    expect(over!.innerHTML).toContain(`fill="#88ccff"`);
    expect(Number(over!.getAttribute("opacity"))).toBeCloseTo(0.25, 9);
  });

  it("without blend the same value draws one layer only", () => {
    const { base, over } = draw(false, 20);
    expect(base.innerHTML).toContain(`fill="#ff8800"`);
    expect(over).toBeNull();
  });

  it("the last range has nothing over it", () => {
    expect(draw(true, 75).over).toBeNull();
  });

  it("a next entry that is hidden is not drawn over", () => {
    const list: SignalEntry[] = [entries[0], { value_min: 10, value_max: 50, hidden: true }];
    expect(draw(true, 5, list).over).toBeNull();
  });
});

describe("signalValue", () => {
  it("no value: as drawn, with or without blend", () => {
    expect(signalValue(entries, true, undefined)).toEqual({ entry: null });
  });
  it("blend adds the next entry only between two ranges", () => {
    expect(signalValue(entries, true, 5)).toEqual({ entry: 0, blend: { next: 1, t: 0.5 } });
    expect(signalValue(entries, false, 5)).toEqual({ entry: 0 });
    expect(signalValue(entries, true, 75)).toEqual({ entry: 2 });
  });
});

describe("the «Try» tab with a blend", () => {
  const d = {
    slug: "sky", w: 100, h: 100, tipo: "project", body: "body-pump", it: "x", en: "x",
    ops: [{ op: "parte", id: "sky", kind: "signal", geo: { blend: true, entries } }, { op: "rect", geo: { x: 0, y: 0, width: 100, height: 100 } }],
  } as unknown as DescrizioneSimbolo;

  it("the slider goes from the lowest minimum to the highest maximum", () => {
    expect(blendSpan(entries)).toEqual([0, 101]);
    expect(blendSpan([{ value: 1 }])).toBeNull();
  });

  it("the value of the slider wins over the entry of the list", () => {
    const s = { state: "drawn" as const, level: 0, spin: false, parts: { sky: 1 }, values: { sky: 30 } };
    expect(tryPartValues(d, undefined, s).sky).toEqual({ entry: 1, blend: { next: 2, t: 0.5 } });
  });

  it("without a value of the slider, the entry of the list as before", () => {
    const s = { state: "drawn" as const, level: 0, spin: false, parts: { sky: 1 } };
    expect(tryPartValues(d, undefined, s).sky).toEqual({ entry: 1 });
  });
});
