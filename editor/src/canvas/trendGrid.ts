// The grid and the value axis of the trend (plan
// docs/plans/2026-12-10-grafici-trend-e-barre.md, phase G1). The trend takes
// the grid fields of the bar chart (phase B3): `grid_style`, `grid_line_width`,
// `grid_major_every`, `zero_line`.
//
// The decisions of the maintainer (12-12-2026):
// - the numbers of the shared axis are always round (`niceAxis`, about 5
//   ticks, the 5 numbers of before). A scale from the values moves out to a
//   multiple of the step; a fixed scale (`y_min`/`y_max`, a Y zoom) stays
//   exact. The horizontal lines go on the ticks;
// - the time axis keeps its 4 divisions. Style, width and minor lines apply
//   to its lines too;
// - `zero_line` is off when the field is absent (on the bar chart it is on).
//
// The log scale keeps the 4 divisions of before: its numbers are not round.
// Without a trace on the shared scale there are no numbers at the right, and
// the horizontal lines stay at the 4 divisions. A trace with its own scale
// has round numbers on its own column (`trendOwnAxis`).
//
// Twin: `hmi-core/src/trend_grid.rs`. Both run the cases of
// tests/fixtures/trend-grid.json.
import { niceAxis } from "@/canvas/niceTicks";

export type TrendGridStyle = "lines" | "dashed" | "dots" | "none";

export interface TrendGridInput {
  /** The shared scale from the values, or the fixed scale. */
  lo: number;
  hi: number;
  /** A fixed scale (`y_min`/`y_max`, or a Y zoom): the ends do not move. */
  exact: boolean;
  /** The log scale (shared scale only, with `lo` > 0). */
  log: boolean;
  /** At least one visible trace on the shared scale. */
  shared: boolean;
  gridStyle?: TrendGridStyle | string | null;
  gridWidth?: number | null;
  gridMajorEvery?: number | null;
  zeroLine?: boolean | null;
}

/** A number of an axis: `f` from the bottom (0) to the top (1) of the plot.
 *  No text on the log scale: the engine writes it as before G1. */
export interface TrendTick { f: number; value: number; text: string | null }
/** A line of the grid: `f` from the bottom (horizontal lines) or from the
 *  left (vertical lines). A minor line has the grid colour at 50 %. */
export interface TrendGridLine { f: number; minor: boolean }

export interface TrendGrid {
  /** The shared scale to draw: rounded out, or as it came. */
  lo: number;
  hi: number;
  /** The numbers at the right, from the bottom. Empty without a shared trace. */
  ticks: TrendTick[];
  /** The minor lines first, then the lines at the ticks. Never on the frame. */
  horizontal: TrendGridLine[];
  vertical: TrendGridLine[];
  /** The width of the lines, and the dash pattern (empty: solid). */
  width: number;
  dash: number[];
  /** `f` of the zero line, when there is one. */
  zero: number | null;
}

export interface TrendOwnAxis { lo: number; hi: number; ticks: TrendTick[] }

/** The numbers of an axis, about: the 5 of before G1. */
export const TREND_TICKS = 5;
/** The colour of the zero line: the axis lines of the bar chart. */
export const TREND_ZERO_COLOR = "#334155";
const EPS = 1e-9;

/** The lines at the ticks inside the plot, and the minor lines between them
 *  (`every` − 1 between two ticks), over all the plot. */
function gridLines(majors: number[], f0: number, stepF: number, every: number): TrendGridLine[] {
  const out: TrendGridLine[] = [];
  const inside = (f: number) => f > EPS && f < 1 - EPS;
  if (every > 1 && stepF > 0) {
    const sub = stepF / every;
    const last = Math.floor((1 - f0) / sub + EPS);
    for (let j = Math.ceil((0 - f0) / sub - EPS); j <= last; j++) {
      if (((j % every) + every) % every === 0) continue;
      const f = f0 + j * sub;
      if (inside(f)) out.push({ f, minor: true });
    }
  }
  for (const f of majors) if (inside(f)) out.push({ f, minor: false });
  return out;
}

const QUARTERS = [0, 0.25, 0.5, 0.75, 1];

export function trendGrid(c: TrendGridInput): TrendGrid {
  let lo = Number.isFinite(c.lo) ? c.lo : 0;
  let hi = Number.isFinite(c.hi) ? c.hi : lo + 1;
  if (!(hi > lo)) hi = lo + 1;
  const style = c.gridStyle ?? "lines";
  const width = typeof c.gridWidth === "number" && c.gridWidth > 0 ? c.gridWidth : 1;
  const every = Math.max(1, Math.round(typeof c.gridMajorEvery === "number" && Number.isFinite(c.gridMajorEvery)
    ? c.gridMajorEvery : 1));
  const show = style !== "none";

  let ticks: TrendTick[] = [];
  let majors = QUARTERS;
  let f0 = 0;
  let stepF = 0.25;
  if (c.shared && c.log && lo > 0) {
    const lLo = Math.log10(lo);
    const lSpan = Math.max(1e-9, Math.log10(hi) - lLo);
    ticks = QUARTERS.map((f) => ({ f, value: Math.pow(10, lLo + lSpan * f), text: null }));
  } else if (c.shared) {
    const axis = niceAxis(lo, hi, TREND_TICKS, !c.exact, !c.exact);
    lo = axis.lo;
    hi = axis.hi;
    const span = hi - lo;
    ticks = axis.ticks.map((t) => ({ f: (t.value - lo) / span, value: t.value, text: t.text }));
    majors = ticks.map((t) => t.f);
    f0 = ticks.length > 0 ? ticks[0].f : 0;
    stepF = axis.step / span;
  }

  const zero = c.zeroLine === true && c.shared && !c.log && lo < 0 && hi > 0 ? (0 - lo) / (hi - lo) : null;
  return {
    lo,
    hi,
    ticks,
    horizontal: show ? gridLines(majors, f0, stepF, every) : [],
    vertical: show ? gridLines(QUARTERS, 0, 0.25, every) : [],
    width,
    dash: style === "dashed" ? [4 * width, 3 * width] : style === "dots" ? [width, 2 * width] : [],
    zero,
  };
}

/** The scale and the round numbers of a trace with its own scale: always
 *  from its values, so the ends move out to the step. */
export function trendOwnAxis(lo: number, hi: number): TrendOwnAxis {
  const axis = niceAxis(lo, hi, TREND_TICKS, true, true);
  const span = axis.hi - axis.lo;
  return {
    lo: axis.lo,
    hi: axis.hi,
    ticks: axis.ticks.map((t) => ({ f: (t.value - axis.lo) / span, value: t.value, text: t.text })),
  };
}
