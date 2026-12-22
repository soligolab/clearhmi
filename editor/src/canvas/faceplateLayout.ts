// How a faceplate's content follows its instance box (25-11-2026, plan
// docs/archive/2026-11-25-correzioni-collaudo-dev3.md, part B).
//
// Until the collaudo of 2.27.0-dev.3 the web stretched the content with one
// SVG transform, axis by axis: a text in a box wider than its definition came
// out wide. The LVGL viewer already did otherwise (positions and sizes per
// axis, fonts by the smaller factor), so the two engines differed. Now:
// - no fit: the content at its own size, times `faceplate_zoom` (written by
//   «Change resolution» with the page factor);
// - "stretch" (and `true` of the older projects): the children moved and
//   sized per axis, the fonts by the smaller factor — `scala_figlio` of
//   `lvgl_render.rs`, the same fields;
// - "fit": one factor, the smaller of the two, centred in the box.
//
// The uniform cases stay an SVG transform: one factor does not deform, and
// points follow too. The thickness of a pipe, line or polyline does not: it
// is a true pixel width (`trueStrokeChild`, 02-12-2026).

import type { PipePoint, SynopticObject } from "@/types";
import { puntiMovimento } from "@/canvas/percorsoMovimento";
import { DEFAULT_LABEL_OFFSET, pipeLabelsOf } from "@/canvas/pipeLabels";

export type FaceplateFit = "none" | "stretch" | "fit";

export function faceplateFit(obj: Pick<SynopticObject, "faceplate_scale">): FaceplateFit {
  const v = obj.faceplate_scale;
  if (v === true || v === "stretch") return "stretch";
  if (v === "fit") return "fit";
  return "none";
}

/** The fonts that follow the smaller factor: the same three of `scala_figlio`. */
const BODY_FIELDS = ["font_size", "label_font_size", "unit_font_size"] as const;

/** A child stretched per axis, its fonts by the smaller factor (twin of
 *  `scala_figlio` in `lvgl_render.rs`: who changes one changes the other).
 *  The ends of a line (`x2`, `y2`), the points of a polyline or pipe and the
 *  motion path follow the axes too: without them a horizontal line became a
 *  diagonal (review of 25-11-2026). */
export function stretchChild(c: SynopticObject, sx: number, sy: number): SynopticObject {
  const body = Math.min(sx, sy);
  const out: SynopticObject = { ...c };
  if (typeof c.x === "number") out.x = c.x * sx;
  if (typeof c.y === "number") out.y = c.y * sy;
  if (typeof c.width === "number") out.width = c.width * sx;
  if (typeof c.height === "number") out.height = c.height * sy;
  if (typeof c.x2 === "number") out.x2 = c.x2 * sx;
  if (typeof c.y2 === "number") out.y2 = c.y2 * sy;
  const stretchPoints = (ps: PipePoint[]) => ps.map((p) => ({ ...p, x: p.x * sx, y: p.y * sy }));
  if (Array.isArray(c.points)) out.points = stretchPoints(c.points);
  // `puntiMovimento` also reads the older `[x, y]` pairs, as LVGL does.
  if (Array.isArray(c.motion_path)) out.motion_path = stretchPoints(puntiMovimento(c.motion_path));
  for (const f of BODY_FIELDS) {
    const v = c[f];
    if (typeof v === "number") out[f] = v * body;
  }
  // The labels along a pipe follow the text, with their defaults made
  // explicit first (defect 13 of sws-validator, 02-12-2026).
  if (c.type === "pipe") {
    const labels = pipeLabelsOf(c);
    if (labels.length) {
      out.pipe_labels = labels.map((l) => ({
        ...l,
        font_size: (l.font_size ?? c.font_size ?? 12) * body,
        offset: (l.offset ?? DEFAULT_LABEL_OFFSET) * body,
      }));
    }
  }
  return out;
}

export interface FaceplateLayout {
  /** Added after `translate(x, y)` of the instance; "" = none. */
  transform: string;
  /** The background, in the units of the content group: it covers the box. */
  background: { x: number; y: number; w: number; h: number };
  /** What happens to each child before it is drawn. */
  child: (c: SynopticObject) => SynopticObject;
  /** The uniform part of `transform` as numbers: a point `(x, y)` of a child
   *  after `child` is at `(dx + s·x, dy + s·y)` from the instance corner.
   *  Phase B4 point 4 reads it to put a child on the page. */
  place: { s: number; dx: number; dy: number };
}

const same = (c: SynopticObject) => c;

/** The types whose thickness is a true pixel width (phase B1 of the plan
 *  docs/archive/2026-12-01-assistente-pipe-e-foglie.md, 02-12-2026). */
const TRUE_PX_TYPES = new Set(["pipe", "line", "polyline"]);

/** Under a uniform SVG `scale(s)` the stroke grows with the content: a pipe
 *  of 8 px in a faceplate at 0.5 came out at 4 px, so the cable in the
 *  faceplate and the cable on the page differed with the same number. This
 *  divides the declared `stroke_width` by `s`, so after the transform it is
 *  the declared value again. LVGL already does so: `scala_figlio` does not
 *  touch `stroke_width`. A pipe without `stroke_width` takes its diameter from
 *  the ports it joins: that is geometry, and it follows the scale.
 *
 *  The other pixel measures (the ends, the outline, the flow, the dashes, the
 *  default width) are constants of the drawing, not fields. The child gets
 *  `px_unit = 1 / s`, and the drawing multiplies them by it (collaudo of
 *  sws-validator, defects 1-5, 02-12-2026). */
export function trueStrokeChild(c: SynopticObject, s: number): SynopticObject {
  if (s === 1 || !(s > 0) || !TRUE_PX_TYPES.has(c.type)) return c;
  const out: SynopticObject = { ...c, px_unit: 1 / s };
  if (typeof c.stroke_width === "number") out.stroke_width = c.stroke_width / s;
  return out;
}

/** A `stroke-dasharray` with each length times `k` (one pixel in the units
 *  of the object). `undefined` and `"none"` stay as they are. */
export function scaledDash(v: string | undefined, k: number): string | undefined {
  if (!v || k === 1 || v.trim() === "none") return v;
  const parts = v.trim().split(/[\s,]+/).map(Number);
  if (parts.some((n) => !Number.isFinite(n))) return v;
  return parts.map((n) => f4(n * k)).join(" ");
}

const f4 = (n: number) => Number(n.toFixed(4));

/** The layout of an instance `w × h` over a definition `box`. */
export function faceplateLayout(
  obj: Pick<SynopticObject, "faceplate_scale" | "faceplate_zoom">,
  w: number,
  h: number,
  box: { w: number; h: number },
): FaceplateLayout {
  const dw = box.w > 0 ? box.w : w;
  const dh = box.h > 0 ? box.h : h;
  const fit = faceplateFit(obj);
  if (fit === "stretch") {
    const sx = w / dw;
    const sy = h / dh;
    return {
      transform: "", background: { x: 0, y: 0, w, h }, child: (c) => stretchChild(c, sx, sy),
      place: { s: 1, dx: 0, dy: 0 },
    };
  }
  if (fit === "fit") {
    const s = Math.min(w / dw, h / dh);
    const dx = (w - dw * s) / 2;
    const dy = (h - dh * s) / 2;
    return {
      transform: ` translate(${f4(dx)}, ${f4(dy)}) scale(${f4(s)})`,
      // `+ 0`: no negative zero when the content fills that axis.
      background: { x: -dx / s + 0, y: -dy / s + 0, w: w / s, h: h / s },
      child: (c) => trueStrokeChild(c, s),
      place: { s, dx, dy },
    };
  }
  const z = typeof obj.faceplate_zoom === "number" && obj.faceplate_zoom > 0 ? obj.faceplate_zoom : 1;
  if (z === 1) return { transform: "", background: { x: 0, y: 0, w, h }, child: same, place: { s: 1, dx: 0, dy: 0 } };
  return {
    transform: ` scale(${f4(z)})`,
    background: { x: 0, y: 0, w: w / z, h: h / z },
    child: (c) => trueStrokeChild(c, z),
    place: { s: z, dx: 0, dy: 0 },
  };
}
