// The project object style (`project.object_style`): one named style for all
// the object types of a project.
//
// Precedence: the field of the object → the table of the style → the default
// of today. A style only fills the fields that the object leaves absent. A
// project without `object_style` uses `classic`.
//
// The table is `objectStyles.json`, one copy for the two engines:
// `hmi-core/src/object_style.rs` includes the same file and is the twin of
// this module. The cases of `tests/fixtures/object-styles.json` keep the two
// in step. Plan: docs/plans/2026-10-30-stile-grafico-di-progetto.md.

import tables from "./objectStyles.json";
import { isDarkPage } from "@/theme";
import type { GridCell, SubCellEntry, SynopticObject } from "@/types";

export interface ObjectStyle {
  /** One of `OBJECT_STYLE_NAMES`. An unknown name draws as `classic`. */
  name: string;
}

type Scalar = string | number | boolean;
type Rule = Scalar | { dark?: Scalar | null; light?: Scalar | null };
type StyleTable = Record<string, Record<string, Rule>>;

export const DEFAULT_OBJECT_STYLE = "classic";
export const OBJECT_STYLE_NAMES: readonly string[] = tables.names;
const STYLES = tables.styles as Record<string, StyleTable>;

function styleTable(name: string | undefined): StyleTable | undefined {
  return (name !== undefined ? STYLES[name] : undefined) ?? STYLES[DEFAULT_OBJECT_STYLE];
}

/** What the style says for one field: the value, or the member of the pair for
 *  the tone of the page. `undefined`: the style leaves the default of today. */
export function objectStyleValue(style: string | undefined, type: string, field: string, dark: boolean): Scalar | undefined {
  const rule = styleTable(style)?.[type]?.[field];
  if (rule === undefined || rule === null) return undefined;
  const v = typeof rule === "object" ? rule[dark ? "dark" : "light"] : rule;
  return v ?? undefined;
}

const GOVERNED = new Map<string, ReadonlySet<string>>();
const NONE: ReadonlySet<string> = new Set();
for (const table of Object.values(STYLES)) {
  for (const [type, fields] of Object.entries(table)) {
    const set = (GOVERNED.get(type) ?? new Set<string>()) as Set<string>;
    for (const f of Object.keys(fields)) set.add(f);
    GOVERNED.set(type, set);
  }
}

/** The fields of a type that at least one style governs. The IDE does not
 *  write their defaults into the file, so that a style can reach them. */
export function governedFields(type: string): ReadonlySet<string> {
  return GOVERNED.get(type) ?? NONE;
}

export function isGoverned(type: string, field: string): boolean {
  return governedFields(type).has(field);
}

/** Fills the absent fields of one object, not of its children. The same
 *  reference when nothing changes. The canvas calls it for every object it
 *  draws: the children of grids and faceplates pass through it by themselves. */
export function styleFields(obj: SynopticObject, style: string | undefined, dark: boolean): SynopticObject {
  const table = styleTable(style)?.[obj.type];
  if (!table) return obj;
  const rec = obj as unknown as Record<string, unknown>;
  let out: Record<string, unknown> | null = null;
  for (const field of Object.keys(table)) {
    if (rec[field] !== undefined && rec[field] !== null) continue;
    if (legacyFill(rec, field)) continue;
    const v = objectStyleValue(style, obj.type, field, dark);
    if (v === undefined) continue;
    out ??= { ...rec };
    out[field] = v;
  }
  return (out ?? obj) as SynopticObject;
}

/** The types whose engines draw `fill ?? bg_color` (rect, button, navbutton on
 *  the web and on the LVGL panel). For the others `bg_color` is a surface of
 *  its own (the track of a progress bar, the box of a gauge). Twin:
 *  `LEGACY_FILL_TYPES` in `object_style.rs`. */
export const LEGACY_FILL_TYPES: ReadonlySet<string> = new Set(["rect", "button", "navbutton"]);

/** An old object that keeps its colour in `bg_color`: the engines draw
 *  `fill ?? bg_color`, so a `fill` from the style would hide the colour of the
 *  object. The same rule as `riempiPredefiniti` for the fixed default. */
export function legacyFill(rec: Record<string, unknown>, field: string): boolean {
  return field === "fill" && LEGACY_FILL_TYPES.has(String(rec.type))
    && rec.bg_color !== undefined && rec.bg_color !== null;
}

/** `styleFields` for an object and for the objects it holds in its grid cells
 *  and sub-cells: what the server does for a viewer (`object_style::apply`). */
export function applyObjectStyle(obj: SynopticObject, style: string | undefined, dark: boolean): SynopticObject {
  const done = styleFields(obj, style, dark);
  const cells = done.grid_cells;
  if (!cells?.length) return done;
  let changed = false;
  const next = cells.map((c) => { const n = applyCell(c, style, dark); if (n !== c) changed = true; return n; });
  return changed ? { ...done, grid_cells: next } : done;
}

function applyCell<T extends GridCell | SubCellEntry>(cell: T, style: string | undefined, dark: boolean): T {
  let out = cell;
  if (cell.child) {
    const n = applyObjectStyle(cell.child, style, dark);
    if (n !== cell.child) out = { ...out, child: n };
  }
  if (cell.sub) {
    const a = cell.sub.a ? applyCell(cell.sub.a, style, dark) : cell.sub.a;
    const b = cell.sub.b ? applyCell(cell.sub.b, style, dark) : cell.sub.b;
    if (a !== cell.sub.a || b !== cell.sub.b) out = { ...out, sub: { ...cell.sub, a, b } };
  }
  return out;
}

/** The tone of a page for the pairs of the table: `isDarkPage` of the theme. */
export function darkPage(background: string | undefined | null): boolean {
  return isDarkPage(background ?? undefined);
}

/** The types whose pair member comes from the surface under them, not from
 *  the page (`tone_from_surface` of the table: the clock on a header band). */
export const TONE_FROM_SURFACE: ReadonlySet<string> = new Set(tables.tone_from_surface);
/** The types that count as a surface, and the field of their colour. */
const SURFACES = tables.surfaces as Record<string, string>;

const PLAIN_HEX = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i;
const num = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v);

/** `x`, `y`, `width`, `height` with a size above 0. The rotation is not read:
 *  a rotated object counts with its rectangle as written. */
function rectOf(o: SynopticObject): [number, number, number, number] | undefined {
  const { x, y, width: w, height: h } = o;
  return num(x) && num(y) && num(w) && num(h) && w > 0 && h > 0 ? [x, y, w, h] : undefined;
}

/** The plain colour that an object paints over its whole rectangle, or
 *  undefined (not a surface type, hidden, a gradient, `none`, `var(...)`,
 *  absent). Twin: `surface_colour` in `object_style.rs`. */
function surfaceColour(o: SynopticObject, style: string | undefined, dark: boolean): string | undefined {
  const field = SURFACES[o.type];
  if (!field) return undefined;
  const rec = o as unknown as Record<string, unknown>;
  if (rec.visible === false || (typeof rec.fill_gradient === "string" && rec.fill_gradient !== "")) return undefined;
  const present = (k: string) => (rec[k] === undefined || rec[k] === null ? undefined : rec[k]);
  // A `tone_from_surface` object carries the style of its own tone already:
  // the page tone would invent a box it does not paint.
  const v = present(field)
    ?? (field === "fill" && LEGACY_FILL_TYPES.has(o.type) && present("bg_color") !== undefined
      ? present("bg_color")
      : TONE_FROM_SURFACE.has(o.type) ? undefined : objectStyleValue(style, o.type, field, dark));
  return typeof v === "string" && PLAIN_HEX.test(v.trim()) ? v : undefined;
}

/** The tone for a `tone_from_surface` object at `index` of `objects`, in the
 *  order they are drawn: the last surface drawn before it that holds its
 *  centre decides; none, the page. The objects before `index` must carry the
 *  style already. Twin: `surface_dark` in `object_style.rs`. */
export function surfaceDarkAt(objects: readonly SynopticObject[], index: number, pageDark: boolean, style: string | undefined): boolean {
  const r = objects[index] ? rectOf(objects[index]) : undefined;
  if (!r) return pageDark;
  const cx = r[0] + r[2] / 2;
  const cy = r[1] + r[3] / 2;
  for (let j = index - 1; j >= 0; j--) {
    const s = rectOf(objects[j]);
    if (!s || cx < s[0] || cx > s[0] + s[2] || cy < s[1] || cy > s[1] + s[3]) continue;
    const c = surfaceColour(objects[j], style, pageDark);
    if (c !== undefined) return isDarkPage(c);
  }
  return pageDark;
}

const NO_TONES: ReadonlyMap<string, boolean> = new Map();

/** The tone of each `tone_from_surface` object of a page, by id: what
 *  `object_style::apply_page` does on the server. `objects` in the order of
 *  the composed page (area image, frame bands, frame objects, page objects);
 *  they are drawn stable on `z_index`, as `sortByZ`. Only the top-level
 *  objects: the children of grids and faceplates keep the page tone. */
export function surfaceTones(objects: readonly SynopticObject[], style: string | undefined, pageDark: boolean): ReadonlyMap<string, boolean> {
  if (!objects.some((o) => TONE_FROM_SURFACE.has(o.type))) return NO_TONES;
  const drawn = objects
    .map((o, i) => ({ o, i }))
    .sort((a, b) => ((a.o.z_index ?? 0) - (b.o.z_index ?? 0)) || a.i - b.i)
    .map((x) => x.o);
  const out = new Map<string, boolean>();
  for (let k = 0; k < drawn.length; k++) {
    const o = drawn[k];
    const dark = TONE_FROM_SURFACE.has(o.type) ? surfaceDarkAt(drawn, k, pageDark, style) : pageDark;
    if (TONE_FROM_SURFACE.has(o.type)) {
      out.set(o.id, dark);
      // A later clock may sit on this one: it reads its styled box.
      drawn[k] = styleFields(o, style, dark);
    }
  }
  return out;
}
