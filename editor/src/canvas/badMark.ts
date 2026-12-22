// The Bad mark (plan docs/archive/2026-11-24-residui-rc30-e-bad-di-default.md,
// part C, decisions B2-B4 of 24-11-2026). A Bad value shows by default on every
// object with a tag: the object goes grey, and a "?" in full colour, out of the
// grey, sits on the top left corner of its box. An object gives it up with
// `bad_value_style: "none"`. Uncertain keeps only the yellow quality dot.
//
// Twin of `badge_qualita` in `hmi-lvgl-viewer/src/effects.rs`: same rule, same
// place, same look. Change both together.
import type { SynopticObject, TagState } from "@/types";
import { objectBBox, riquadroTestoSemplice } from "@/pageLayout";

/** Radius of the mark, its fill, its border and the colour of the "?". */
export const BAD_MARK = {
  r: 7,
  fill: "#0f172a",
  stroke: "#f8fafc",
  text: "#f8fafc",
  fontSize: 11,
} as const;

/** Does the object show the Bad mark (grey and "?") for this value? */
export function badMarkShown(
  obj: Pick<SynopticObject, "bad_value_style">,
  tv: TagState | undefined,
): boolean {
  return obj.bad_value_style !== "none" && tv?.quality === "Bad";
}

/** The centre of the mark: the top left corner of the object's box. A text
 *  without wrap has its baseline in `y`: there the box is the one its letters
 *  take (`riquadroTestoSemplice`), as for the selection handles. Aligned to
 *  the start, its quality dot sits on the left of the letters (`xPallinoTesto`):
 *  there the mark goes to the top right corner, so the two do not overlap. */
export function badMarkCentre(obj: SynopticObject, content: string): { x: number; y: number } {
  if (obj.type === "text" && !obj.text_wrap) {
    const r = riquadroTestoSemplice(obj, content);
    const start = (obj.text_anchor ?? "start") === "start";
    return { x: start ? r.x + r.w : r.x, y: r.y };
  }
  if (obj.type === "text") {
    const l = wrappedLineBox(obj, content);
    if (l) return { x: l.x, y: l.y };
  }
  const bb = objectBBox(obj);
  return { x: bb.x1, y: bb.y1 };
}

/** The box the letters of a text with `text_wrap` take, when they fit on one
 *  line: placed in the box by `text_anchor` and `text_valign`, as the
 *  foreignObject places them. `null` for a text of more lines: there the box of
 *  the object is the right place. Before (collaudo of the dev.7, 28-11-2026)
 *  the "?" of a value aligned to the right of a 336 px box sat at the left
 *  corner of the box, far from its letters. Twin of `riga_del_testo_a_capo` in
 *  `hmi-lvgl-viewer/src/effects.rs`. */
export function wrappedLineBox(
  obj: Pick<SynopticObject, "x" | "y" | "width" | "height" | "font_size" | "line_height" | "text_anchor" | "text_valign">,
  content: string,
): { x: number; y: number; w: number; h: number } | null {
  const size = obj.font_size ?? 14;
  const bw = obj.width ?? 160;
  const bh = obj.height ?? 60;
  const w = content.length * size * 0.6;
  if (content.includes("\n") || w > bw) return null;
  const h = Math.min(bh, size * (obj.line_height ?? 1.25));
  const anchor = obj.text_anchor ?? "start";
  const valign = obj.text_valign ?? "top";
  const x0 = obj.x ?? 0;
  const y0 = obj.y ?? 0;
  return {
    x: anchor === "end" ? x0 + bw - w : anchor === "middle" ? x0 + (bw - w) / 2 : x0,
    y: valign === "bottom" ? y0 + bh - h : valign === "middle" ? y0 + (bh - h) / 2 : y0,
    w,
    h,
  };
}
