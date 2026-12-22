// Phase B3 (02-12-2026): where a pipe label sits — the shared cases with the
// LVGL panel — the drag on the canvas, and the text of a label.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { formatFromTag, labelFromPoint, labelPlace, pipeLabelColor, pipeLabelsOf, pipeLabelText } from "@/canvas/pipeLabels";
import { nextLabelPosition } from "@/editor/proprieta/PipeLabelsEditor";
import { scalaOggetto } from "@/scala/scalaPagina";
import type { SynopticObject } from "@/types";

const fx = JSON.parse(readFileSync(resolve(__dirname, "../../tests/fixtures/pipe-labels.json"), "utf8")) as {
  cases: { name: string; points: [number, number][]; position: number; offset: number;
    expect: { x: number; y: number; side: "above" | "right" } }[];
};

describe("labelPlace: the shared cases with hmi-core", () => {
  for (const c of fx.cases) {
    it(c.name, () => {
      const pts = c.points.map(([x, y]) => ({ x, y }));
      expect(labelPlace(pts, c.position, c.offset)).toEqual(c.expect);
    });
  }
});

describe("labelFromPoint", () => {
  it("gives back the position and the offset of a place", () => {
    const pts = [{ x: 0, y: 0 }, { x: 100, y: 0 }, { x: 100, y: 100 }];
    const place = labelPlace(pts, 0.25, 14);
    expect(labelFromPoint(pts, place)).toEqual({ position: 0.25, offset: 14 });
    const below = labelPlace(pts, 0.25, -6);
    expect(labelFromPoint(pts, below)).toEqual({ position: 0.25, offset: -6 });
  });
});

describe("the text of a label", () => {
  const d = new Map([["p", { decimals: 1, unit: "kW" }], ["s", { value_labels: { "2": "BLUE" } }]]);
  it("the fixed text without a tag, or before the value arrives", () => {
    expect(pipeLabelText({ text: "P-101" }, undefined, d)).toBe("P-101");
    expect(pipeLabelText({ text: "P-101", tag: "p" }, undefined, d)).toBe("P-101");
  });
  it("without a format: the decimals and the unit of the tag", () => {
    expect(pipeLabelText({ tag: "p" }, 1.234, d)).toBe("1.2 kW");
  });
  it("with a format: the format", () => {
    expect(pipeLabelText({ tag: "p", format: "{value:.2f} W" }, 1.234, d)).toBe("1.23 W");
  });
  it("the label of the value, when the tag has one", () => {
    expect(pipeLabelText({ tag: "s" }, 2, d)).toBe("BLUE");
  });
  it("the label's own decimals and unit win (filled by the server for the panel)", () => {
    expect(formatFromTag(3, { decimals: 1, unit: "kW" }, { decimals: 0, unit: "W" })).toBe("3 W");
  });
});

describe("the list", () => {
  it("without a list, the pipe's label in the middle, as before", () => {
    expect(pipeLabelsOf({ label: "L" })).toEqual([{ text: "L" }]);
    expect(pipeLabelsOf({})).toEqual([]);
    expect(pipeLabelsOf({ label: "L", pipe_labels: [{ text: "A" }] })).toEqual([{ text: "A" }]);
  });
  it("a new label does not start on the last one", () => {
    expect(nextLabelPosition([])).toBe(0.5);
    expect(nextLabelPosition([{ position: 0.5 }])).toBe(0.75);
    expect(nextLabelPosition([{ position: 0.9 }])).toBe(0.45);
  });
  it("«Change resolution» scales the offset and the size, not the position", () => {
    const pipe = { id: "p", type: "pipe", x: 0, y: 0, pipe_labels: [{ position: 0.3, offset: 10, font_size: 20 }] } as SynopticObject;
    const out = scalaOggetto(pipe, 0.5, (x, y) => ({ x: x * 0.5, y: y * 0.5 }));
    expect(out.pipe_labels).toEqual([{ position: 0.3, offset: 5, font_size: 10 }]);
  });
});

describe("pipeLabelColor: N2, the label follows the page tone", () => {
  it("dark page: the ink of before", () => {
    expect(pipeLabelColor({}, undefined, true)).toBe("#e2e8f0");
  });
  it("light page: the dark ink", () => {
    expect(pipeLabelColor({}, undefined, false)).toBe("#0f172a");
  });
  it("an explicit colour still wins: the label's, then the pipe's", () => {
    expect(pipeLabelColor({ color: "#ff0000" }, "#00ff00", false)).toBe("#ff0000");
    expect(pipeLabelColor({}, "#00ff00", false)).toBe("#00ff00");
  });
});
