// The width of a text, for the layouts that must not cut a text (plan
// docs/plans/2026-12-10-grafici-trend-e-barre.md, phase B2).
//
// A layout gets the measure as a function: the browser measures with a
// canvas, the LVGL panel with its own font (`misura_trend` in
// `lvgl_render.rs`). The shared cases in tests/fixtures/ use the estimate,
// the same in TS and in Rust (`hmi-core/src/bar_layout.rs`, `estimate_width`).
import { SYNOPTIC_INHERITED_FONT } from "@/font/famiglie";

/** The width in px of `text` at `size` px. */
export type MeasureText = (text: string, size: number) => number;

/** The estimate: 0.6 × the size for each character. The shared cases use it,
 *  and the browser when it has no canvas (the tests in jsdom). */
export function estimateTextWidth(text: string, size: number): number {
  return [...text].length * size * 0.6;
}

let context: CanvasRenderingContext2D | null | undefined;

function canvasContext(): CanvasRenderingContext2D | null {
  if (context !== undefined) return context;
  context = null;
  // jsdom has no canvas: it writes an error for each call. Use the estimate.
  if (typeof document === "undefined" || typeof navigator === "undefined" || /jsdom/i.test(navigator.userAgent)) {
    return context;
  }
  try {
    context = document.createElement("canvas").getContext("2d");
  } catch {
    context = null;
  }
  return context;
}

const widths = new Map<string, number>();

/** The width of a synoptic text without `font_family` (the font the page
 *  gives, `SYNOPTIC_INHERITED_FONT`), measured by the browser. */
export function measureSynopticText(text: string, size: number, family?: string): number {
  const c = canvasContext();
  if (!c) return estimateTextWidth(text, size);
  // `family` (13-12-2026, the gauge): a CSS family of `cssFamiglia`.
  const key = `${size}|${family ?? ""}|${text}`;
  const known = widths.get(key);
  if (known !== undefined) return known;
  c.font = `${size}px ${family ?? SYNOPTIC_INHERITED_FONT}`;
  const w = c.measureText(text).width;
  if (widths.size > 4000) widths.clear();
  widths.set(key, w);
  return w;
}
