// Objects anchored to the free area of the frame (16-12-2026, plan
// docs/plans/2026-11-11-oggetti-agganciati-all-area-della-cornice.md).
//
// The free area is the part of the page between the header and the footer of
// the frame. When the frame changes, the editor moves the objects of the pages
// that use it: the runtime does not calculate anything, `x` and `y` stay
// absolute. `area_anchor` tells which edges of the area an object follows.

import type { AreaEdge, Cornice, SynopticObject, SynopticPage } from "@/types";
import { scalaOggetto } from "@/scala/scalaPagina";

/** A rectangle in page pixels: the twin of `Area` in `cornici.rs`. */
export interface Area { x: number; y: number; w: number; h: number }

export const AREA_EDGES: readonly AreaEdge[] = ["top", "bottom", "left", "right"];

/** An object without `area_anchor` follows the top left corner of the area. */
export const DEFAULT_ANCHOR: readonly AreaEdge[] = ["top", "left"];

/** The free area of a frame: the twin of `area_libera` in `cornici.rs`. */
export function freeArea(c: Pick<Cornice, "larghezza" | "altezza" | "testata" | "piede">): Area {
  const t = Math.max(0, c.testata?.altezza ?? 0);
  const p = Math.max(0, c.piede?.altezza ?? 0);
  return { x: 0, y: t, w: Math.max(0, c.larghezza), h: Math.max(0, c.altezza - t - p) };
}

/** The free area of a frame opened as a page of the store. */
export function freeAreaOfPage(p: SynopticPage): Area {
  return freeArea({
    larghezza: p.width ?? 1280,
    altezza: p.height ?? 800,
    testata: p.cornice_testata ?? { altezza: 0 },
    piede: p.cornice_piede ?? { altezza: 0 },
  });
}

export const sameArea = (a: Area, b: Area) => a.x === b.x && a.y === b.y && a.w === b.w && a.h === b.h;

const round = (v: number) => Math.round(v * 100) / 100;

/** The valid edges of `area_anchor`, without duplicates, in the order of
 *  `AREA_EDGES`. An absent or empty list gives the default anchor. */
export function anchorEdges(o: Pick<SynopticObject, "area_anchor">): AreaEdge[] {
  const list = Array.isArray(o.area_anchor) ? o.area_anchor : [];
  const valid = AREA_EDGES.filter((e) => list.includes(e));
  return valid.length > 0 ? valid : [...DEFAULT_ANCHOR];
}

/** One axis: how much the start moves and how much the size grows. The start
 *  edge is the default when the list has no edge of this axis. */
function axis(start: boolean, end: boolean, dStart: number, dEnd: number): { move: number; grow: number } {
  if (start && end) return { move: dStart, grow: dEnd - dStart };
  if (end) return { move: dEnd, grow: 0 };
  return { move: dStart, grow: 0 };
}

/** One object moved from the area `before` to the area `after`. The object
 *  keeps its distance from the edges of `area_anchor`. With two opposite
 *  edges the object becomes longer or shorter, if it has a size; an object
 *  made of points (line, polyline, pipe) only moves. */
export function reanchorObject(o: SynopticObject, before: Area, after: Area): SynopticObject {
  const edges = anchorEdges(o);
  const has = (e: AreaEdge) => edges.includes(e);
  const h = axis(has("left"), has("right"), after.x - before.x, after.x + after.w - (before.x + before.w));
  const v = axis(has("top"), has("bottom"), after.y - before.y, after.y + after.h - (before.y + before.h));
  if (h.move === 0 && v.move === 0 && h.grow === 0 && v.grow === 0) return o;
  const moved = h.move === 0 && v.move === 0
    ? { ...o }
    : scalaOggetto(o, 1, (x, y) => ({ x: x + h.move, y: y + v.move }));
  if (h.grow !== 0 && o.width != null) moved.width = Math.max(1, round(o.width + h.grow));
  if (v.grow !== 0 && o.height != null) moved.height = Math.max(1, round(o.height + v.grow));
  return moved;
}

/** The objects of a page moved from the area `before` to the area `after`. */
export function reanchor(objects: readonly SynopticObject[], before: Area, after: Area): SynopticObject[] {
  if (sameArea(before, after)) return [...objects];
  return objects.map((o) => reanchorObject(o, before, after));
}

/** The edges of the area that are near the box of an object, for the magnet
 *  of the editor: the object that the user drops on a corner gets them. */
export function edgesTouched(box: { x: number; y: number; width: number; height: number }, area: Area, tolerance = 0.5): AreaEdge[] {
  const near = (a: number, b: number) => Math.abs(a - b) <= tolerance;
  const out: AreaEdge[] = [];
  if (near(box.y, area.y)) out.push("top");
  if (near(box.y + box.height, area.y + area.h)) out.push("bottom");
  if (near(box.x, area.x)) out.push("left");
  if (near(box.x + box.width, area.x + area.w)) out.push("right");
  return out;
}
