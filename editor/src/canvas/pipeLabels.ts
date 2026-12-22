// The values on a pipe (phase B3 of the plan
// docs/archive/2026-12-01-assistente-pipe-e-foglie.md, 02-12-2026).
//
// A pipe carries a list of labels, `pipe_labels`, each one at a `position`
// along its length (0 to 1) and at an `offset` from the pipe. The place is the
// same on the LVGL panel: `posto_etichetta` in `hmi-core/src/tubazioni.rs`,
// with the shared cases of `tests/fixtures/pipe-labels.json`.

import type { DescrizioneTag } from "@/tag/forma";
import { etichettaDelValore } from "@/tag/forma";
import { formatValue } from "@/canvas/formatValue";
import type { PipeLabel, SynopticObject } from "@/types";
import { objectTextColor } from "@/theme";

type Point = { x: number; y: number };

export const DEFAULT_LABEL_POSITION = 0.5;
export const DEFAULT_LABEL_OFFSET = 10;

/** Where the label sits: the point, and on which side of the pipe it reads.
 *  `above`: centred, with its baseline on the point; `right`: starting at the
 *  point, centred on it vertically (a vertical segment). */
export interface LabelPlace { x: number; y: number; side: "above" | "right" }

function lengths(pts: Point[]): number[] {
  const out: number[] = [];
  for (let i = 1; i < pts.length; i++) out.push(Math.hypot(pts[i].x - pts[i - 1].x, pts[i].y - pts[i - 1].y));
  return out;
}

/** The point at `t` (0 to 1) of the length of the path, and the normal there:
 *  upwards, or to the right on a vertical segment. */
export function pointAlong(pts: Point[], t: number): { x: number; y: number; nx: number; ny: number } {
  if (pts.length === 0) return { x: 0, y: 0, nx: 0, ny: -1 };
  if (pts.length === 1) return { x: pts[0].x, y: pts[0].y, nx: 0, ny: -1 };
  const ls = lengths(pts);
  const total = ls.reduce((a, b) => a + b, 0);
  let rest = Math.min(1, Math.max(0, Number.isFinite(t) ? t : DEFAULT_LABEL_POSITION)) * total;
  let i = 0;
  while (i < ls.length - 1 && rest > ls[i]) { rest -= ls[i]; i++; }
  // Skip the segments of length zero: they have no direction.
  while (i < ls.length - 1 && ls[i] === 0) i++;
  const a = pts[i], b = pts[i + 1];
  const l = ls[i] || 1;
  const f = ls[i] ? Math.min(1, rest / l) : 0;
  let nx = (b.y - a.y) / l, ny = -(b.x - a.x) / l;
  if (ny > 0 || (ny === 0 && nx < 0)) { nx = -nx; ny = -ny; }
  if (nx === 0 && ny === 0) ny = -1;
  return { x: a.x + (b.x - a.x) * f, y: a.y + (b.y - a.y) * f, nx: nx + 0, ny: ny + 0 };
}

/** The place of a label at `position` and `offset`. */
export function labelPlace(pts: Point[], position = DEFAULT_LABEL_POSITION, offset = DEFAULT_LABEL_OFFSET): LabelPlace {
  const p = pointAlong(pts, position);
  const round = (v: number) => Math.round(v * 1000) / 1000 + 0;
  return {
    x: round(p.x + p.nx * offset),
    y: round(p.y + p.ny * offset),
    side: Math.abs(p.nx) > Math.abs(p.ny) ? "right" : "above",
  };
}

/** The `position` and `offset` that put a label at `p`: the nearest point of
 *  the path, and the distance from it along the normal. For the drag on the
 *  canvas. */
export function labelFromPoint(pts: Point[], p: Point): { position: number; offset: number } {
  if (pts.length < 2) return { position: DEFAULT_LABEL_POSITION, offset: DEFAULT_LABEL_OFFSET };
  const ls = lengths(pts);
  const total = ls.reduce((a, b) => a + b, 0) || 1;
  let best = { d: Infinity, along: 0 };
  let start = 0;
  for (let i = 0; i < ls.length; i++) {
    const a = pts[i], b = pts[i + 1];
    const l2 = ls[i] * ls[i];
    const f = l2 ? Math.min(1, Math.max(0, ((p.x - a.x) * (b.x - a.x) + (p.y - a.y) * (b.y - a.y)) / l2)) : 0;
    const q = { x: a.x + (b.x - a.x) * f, y: a.y + (b.y - a.y) * f };
    const d = Math.hypot(p.x - q.x, p.y - q.y);
    if (d < best.d) best = { d, along: start + f * ls[i] };
    start += ls[i];
  }
  const position = Math.round((best.along / total) * 1000) / 1000;
  const n = pointAlong(pts, position);
  const offset = Math.round((p.x - n.x) * n.nx + (p.y - n.y) * n.ny);
  return { position, offset };
}

/** The text of a label: the value of its tag with `format`, or — when
 *  `format` is empty — with the decimals and the unit of the tag (or of the
 *  member, for a leaf); without a tag, the fixed text. The format from the tag
 *  is the rule phase C1 shares. */
export function pipeLabelText(
  label: PipeLabel,
  value: number | string | boolean | undefined,
  descrizioni?: Map<string, DescrizioneTag>,
): string {
  if (!label.tag || value === undefined) return label.text ?? "";
  const named = etichettaDelValore(descrizioni, label.tag, value);
  if (named !== undefined) return label.format ? formatValue(named, label.format) : named;
  if (label.format) return formatValue(value, label.format);
  return formatFromTag(value, descrizioni?.get(label.tag), label);
}

/** A value with the decimals and the unit of its tag. The label's own
 *  `decimals` and `unit` (the panel receives them filled by the server) win. */
export function formatFromTag(
  value: number | string | boolean,
  d: Pick<DescrizioneTag, "decimals" | "unit"> | undefined,
  own: { decimals?: number; unit?: string } = {},
): string {
  const decimals = own.decimals ?? d?.decimals;
  const unit = own.unit ?? d?.unit;
  const n = typeof value === "number" ? value : NaN;
  const body = Number.isFinite(n) && typeof decimals === "number" ? n.toFixed(Math.max(0, Math.min(10, decimals))) : String(value);
  return unit ? `${body} ${unit}` : body;
}

/** The labels a pipe shows: its list or, without one, its `label` in the
 *  middle (what a pipe did before the list; the LVGL panel does the same). */
export function pipeLabelsOf(obj: Pick<SynopticObject, "pipe_labels" | "label">): PipeLabel[] {
  if (obj.pipe_labels?.length) return obj.pipe_labels;
  return obj.label ? [{ text: obj.label }] : [];
}

/** The ink of a label (N2 of the project object style): its own `color`, else
 *  the colour of the pipe, else the text tone of the page. The label sits on
 *  the page, not on a surface of its own: on a dark page it is `#e2e8f0` as
 *  before, on a light page `#0f172a`. Twin: `colore_etichetta_tubo` in
 *  `lvgl_render.rs`. */
export function pipeLabelColor(label: Pick<PipeLabel, "color">, pipeColor: string | undefined, darkPage: boolean): string {
  return label.color ?? pipeColor ?? objectTextColor(undefined, darkPage);
}
