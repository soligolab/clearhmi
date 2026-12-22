// The children of a faceplate instance as anchors on the page (phase B4,
// point 4, of the plan docs/archive/2026-12-01-assistente-pipe-e-foglie.md,
// 02-12-2026).
//
// A pipe on the page can join a child of a faceplate instance: its
// `from_obj_id`/`to_obj_id` is `<instance>/<child>`. The case of CasaDemo:
// the first cable is inside the faceplate, the branch is on the page.
//
// The child is put on the page with the same steps that draw it (parameters,
// overrides, `faceplateLayout`), and gets the id `<instance>/<child>`. Then
// the code of the ends finds it as any object of the page. Twin:
// `figlio_sulla_pagina` in `hmi-lvgl-viewer/src/lvgl_render.rs`.
//
// Limit: the child is where the instance is written. A binding that moves
// the instance does not move the end.

import type { FaceplateDef, PipePoint, SynopticObject } from "@/types";
import { faceplateLayout } from "@/canvas/faceplateLayout";
import { figliDelFaceplate } from "@/canvas/parametriFaceplate";
import { faceplateDefBBox } from "@/faceplate/definizione";

export const CHILD_SEPARATOR = "/";

/** `pump1/cable` → `{ instance: "pump1", child: "cable" }`; `undefined` for
 *  an id of the page. */
export function splitChildRef(id: string | undefined): { instance: string; child: string } | undefined {
  const i = id ? id.indexOf(CHILD_SEPARATOR) : -1;
  if (!id || i <= 0 || i === id.length - 1) return undefined;
  return { instance: id.slice(0, i), child: id.slice(i + 1) };
}

/** The children of `instance` in page coordinates, with the ids
 *  `<instance>/<child>`. Empty for an unknown definition. A faceplate in a
 *  faceplate is not drawn, so it is not an anchor. */
export function childrenOnPage(instance: SynopticObject, faceplates: readonly FaceplateDef[]): SynopticObject[] {
  const defn = faceplates.find((f) => f.id === instance.faceplate_id);
  if (!defn) return [];
  const w = instance.width ?? 120;
  const h = instance.height ?? 80;
  const layout = faceplateLayout(instance, w, h, faceplateDefBBox(defn));
  const { s, dx, dy } = layout.place;
  const ox = (instance.x ?? 0) + dx;
  const oy = (instance.y ?? 0) + dy;
  const px = (v: number) => ox + s * v;
  const py = (v: number) => oy + s * v;
  return figliDelFaceplate(instance, defn)
    .filter((c) => c.id && c.type !== "faceplate")
    .map((raw) => {
      const c = layout.child(raw);
      const out: SynopticObject = { ...c, id: `${instance.id}${CHILD_SEPARATOR}${raw.id}`, x: px(c.x ?? 0), y: py(c.y ?? 0) };
      if (typeof c.width === "number") out.width = c.width * s;
      if (typeof c.height === "number") out.height = c.height * s;
      if (typeof c.x2 === "number") out.x2 = px(c.x2);
      if (typeof c.y2 === "number") out.y2 = py(c.y2);
      if (typeof c.stroke_width === "number") out.stroke_width = c.stroke_width * s;
      // On the page one unit is one pixel again.
      delete out.px_unit;
      if (Array.isArray(c.points)) out.points = c.points.map((p: PipePoint) => ({ ...p, x: px(p.x), y: py(p.y) }));
      return out;
    });
}

/** The page objects plus the children of the faceplate instances that a
 *  pipe joins (`all`: of every instance, for the magnet of the editor). The
 *  same list when no pipe joins a child: nothing to pay. */
export function withFaceplateChildren(
  objects: SynopticObject[],
  faceplates: readonly FaceplateDef[] | undefined,
  all = false,
): SynopticObject[] {
  if (!faceplates?.length) return objects;
  const wanted = new Set<string>();
  if (!all) {
    for (const o of objects) {
      if (o.type !== "pipe") continue;
      for (const id of [o.from_obj_id, o.to_obj_id]) {
        const ref = splitChildRef(id);
        if (ref) wanted.add(ref.instance);
      }
    }
    if (!wanted.size) return objects;
  }
  const extra: SynopticObject[] = [];
  for (const o of objects) {
    if (o.type === "faceplate" && (all || wanted.has(o.id))) extra.push(...childrenOnPage(o, faceplates));
  }
  return extra.length ? [...objects, ...extra] : objects;
}
