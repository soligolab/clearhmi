/** The colour of the pipe flow without `fill_color` (S3 of the project object
 *  style, plan `docs/plans/2026-10-30-stile-grafico-di-progetto.md`).
 *
 *  The IDE wrote the default fill (`#3b82f6`) into every pipe, and now drops it
 *  on open when it equals the default: an absent `fill_color` must draw the
 *  flow as before, in the default fill, not in the old light grey `#e2e8f0`.
 *  Twin: `colore_flusso` in `lvgl_render.rs` (`colore_campo`). */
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

const pipe = (extra: Partial<SynopticObject> = {}) => ({
  id: "p", type: "pipe", x: 0, y: 0, width: 200, height: 10,
  points: [{ x: 0, y: 0 }, { x: 200, y: 0 }], pipe_flow: true, ...extra,
}) as unknown as SynopticObject;

const flowStroke = (obj: SynopticObject) =>
  render(<SvgCanvas objects={[obj]} tagValues={{}} />).container
    .querySelector('path[data-anim="1"]')!.getAttribute("stroke");

describe("the colour of the pipe flow", () => {
  it("without fill_color is the default fill, as a pipe with the default written", () => {
    expect(flowStroke(pipe())).toBe("#3b82f6");
    expect(flowStroke(pipe({ fill_color: "#3b82f6" }))).toBe("#3b82f6");
  });

  it("a fill_color of the object wins", () => {
    expect(flowStroke(pipe({ fill_color: "#e2e8f0" }))).toBe("#e2e8f0");
    expect(flowStroke(pipe({ fill_color: "#facc15" }))).toBe("#facc15");
  });
});
