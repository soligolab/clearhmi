// The layout of the bar chart, shared by the web and the LVGL panel (plan
// docs/plans/2026-12-10-grafici-trend-e-barre.md, phases B1 to B5).
//
// Pure geometry, no React: the plot area, the axes, the ticks, the bars, the
// texts, the thresholds and the legend, relative to the corner of the object.
// The panel has the same function in Rust (`hmi-core/src/bar_layout.rs`), and
// both run the cases of tests/fixtures/bar-layout.json. The two renderers
// (`BarChart.tsx`, LVGL `barre.rs`) only draw what this gives.
//
// The bands that hold text follow the font size, with the formulas the panel
// already used (22-10-2026): 18 + font under the columns, 25 + minor font for
// the ticks, minor font + 4 for a legend row. With the font size 10 they are
// the numbers the web had (28, 34, 13).
//
// A text is never cut (phase B2): it fits, it is shortened with «…», or it is
// not drawn. A number is never shortened. The width of a text comes from the
// `measure` function: the browser and the panel measure with their fonts, the
// shared cases use the estimate (`estimateTextWidth`).
//
// Scales (decision Q28, 12-09-2026): side by side, each series has its own
// scale (`min`/`max`, default 0..100); stacked, one shared scale. Ticks, the
// zero line and the thresholds show only when one scale describes all bars.
// Since phase B3 `bar_scale: shared` gives one round scale to all the bars
// (`niceTicks.ts`): the object `min`/`max` stay exact, otherwise the union of
// the series (a series without them counts as 0..100), otherwise the values.
// Without `bar_ticks` the ticks come from the length of the axis.
//
// The legend (phase B5) goes under the chart, over it or at its right, in
// rows or in columns, with the value of each series when asked. A tap on an
// entry hides the bar (`hidden`, not saved): a hidden bar keeps its place
// without length and value; in a stacked bar its segment leaves the total.
//
// Phase B6: a series whose value is not known (`bad`: Bad, never received,
// older than `stale_after_s`) has a grey dashed bar as long as its track, with
// «?» for its value; in a stacked bar it has no segment, and «?» stands over
// the column, because the total is not true any more. `bar_sort` orders the
// bars side by side on their drawn length, the bad ones last. `bar_track`
// draws the track of each bar side by side. A bar knows when its value is
// negative, for `negative_color`.
import { corpoSecondario } from "@/canvas/geometriaTesto";
import { niceAxis } from "@/canvas/niceTicks";
import { toFixed } from "@/canvas/trendMeasures";
import { estimateTextWidth, type MeasureText } from "@/canvas/textWidth";

/** The unit after a value: a space and the unit without the spaces around
 *  it (13-12-2026). Before, the unit came with no space, and the templates
 *  wrote « W» to have one; the unit field of the IDE now removes the spaces. */
export function unitSuffix(unit: string): string {
  const u = unit.trim();
  return u ? ` ${u}` : "";
}

export interface BarLayoutSeries {
  label: string;
  min?: number | null;
  max?: number | null;
}

export interface BarLayoutInput {
  w: number;
  h: number;
  series: BarLayoutSeries[];
  /** One per series. A missing or non-numeric value counts as 0. */
  values: number[];
  horizontal: boolean;
  stacked: boolean;
  /** Fraction of the slot left empty, kept in 0..0.9. */
  gap: number;
  showValues: boolean;
  showLabels: boolean;
  showThresholds: boolean;
  showLegend: boolean;
  /** Number of ticks on the value axis; below 2, no ticks. Absent (null):
   *  none with the scale per series, from the length of the axis with the
   *  shared scale. */
  ticks?: number | null;
  /** `bar_scale: shared` (phase B3): one round scale for all the bars. */
  sharedScale?: boolean;
  /** The grid (phase B3): `grid_style` (default lines), `grid_line_width`
   *  (px, default 1), `grid_major_every` (default 1: the ticks only),
   *  `zero_line` (default true). */
  gridStyle?: "lines" | "dashed" | "dots" | "none";
  gridWidth?: number | null;
  gridMajorEvery?: number | null;
  zeroLine?: boolean;
  decimals: number;
  unit: string;
  min?: number | null;
  max?: number | null;
  warnLow?: number | null;
  warnHigh?: number | null;
  alarmLow?: number | null;
  alarmHigh?: number | null;
  /** The title of the value axis (`bar_y_label`); empty, no title. */
  yTitle: string;
  fontSize: number;
  /** The angle of the names under the columns (`bar_label_angle`, phase B4):
   *  45 or 90 degrees, counterclockwise; any other value is 0. Vertical
   *  charts with the bars side by side only. */
  labelAngle?: number | null;
  /** `bar_values_vertical` (phase B4): the values turned by 90°, side by side
   *  and in the segments of a stacked bar. Vertical charts only. */
  valuesVertical?: boolean;
  /** The legend (phase B5): `bar_legend_position` (default bottom),
   *  `bar_legend_order` (default rows), `bar_legend_columns` (absent: 2 under
   *  and over the chart, 1 at its right; 0: as many as fit, at most 6),
   *  `bar_legend_values` (default false). */
  legendPosition?: "bottom" | "right" | "top" | null;
  legendOrder?: "rows" | "columns" | null;
  legendColumns?: number | null;
  legendValues?: boolean;
  /** The series hidden with a tap on the legend (phase B5, not saved). */
  hidden?: number[];
  /** Phase B6: the series whose value is not known (Bad, never received,
   *  older than `stale_after_s`). They count as 0 for the scale and the
   *  total. A hidden series stays hidden. */
  bad?: number[];
  /** `bar_sort` (phase B6), side by side only: on the drawn length, the bad
   *  bars last. A hidden series keeps the place of its true value. */
  sort?: "none" | "desc" | "asc" | null;
  /** `bar_track` (phase B6), side by side only: the track of each bar, from
   *  the min to the max of its scale. */
  track?: boolean;
}

export interface Rect { x: number; y: number; w: number; h: number }
export interface Line { x0: number; y0: number; x1: number; y1: number }
/** What a text is: it gives the colour. */
export type BarTextRole = "value" | "onBar" | "label" | "tick" | "legend" | "legendHidden" | "unknown";
export interface BarText {
  x: number;
  /** The baseline. */
  y: number;
  text: string;
  anchor: "start" | "middle" | "end";
  size: number;
  role: BarTextRole;
  /** A turned text (phase B4): (x, y) is its centre, and the text turns
   *  around it by this angle in degrees, counterclockwise. Absent: not
   *  turned, and y is the baseline. */
  angle?: number;
}
/** A bar (a segment, when stacked), with its value and its name under it.
 *  Phase B6: `bad`, a value not known (a grey dashed bar as long as the
 *  track); `negative`, a value under 0 (`negative_color`); `track`, the track
 *  of the bar (`bar_track`). */
export interface Bar {
  index: number;
  rect: Rect;
  radius: number;
  value: BarText | null;
  label: BarText | null;
  bad: boolean;
  negative: boolean;
  track: Rect | null;
}
export interface BarThreshold { kind: "warn" | "alarm"; line: Line }
/** A line of the grid: at a tick, or a minor line between two ticks
 *  (`grid_major_every`), drawn with the grid colour at 50 %. */
export interface BarGridLine { line: Line; minor: boolean }
/** A legend entry. No text when not even one letter and «…» fit. The value
 *  (`bar_legend_values`) is at the right of the cell, never shortened: when
 *  it does not fit, there is none. `hit` is the cell, for a tap. */
export interface BarLegendItem {
  index: number;
  swatch: Rect;
  text: BarText | null;
  value: BarText | null;
  hit: Rect;
  hidden: boolean;
}

export interface BarLayout {
  plot: Rect;
  /** The value axis, then the zero line when there is one scale. */
  axes: Line[];
  /** The minor lines first, then the lines at the ticks. */
  grid: BarGridLine[];
  /** The width of the grid lines, and the dash pattern (empty: solid). */
  gridWidth: number;
  gridDash: number[];
  ticks: BarText[];
  bars: Bar[];
  thresholds: BarThreshold[];
  legend: BarLegendItem[];
  /** «+k»: the k series the legend has no room for. */
  legendMore: BarText | null;
  /** The Y title (`bar_y_label`): its centre, turned by −90°, and its text,
   *  shortened to the height of the plot. */
  yTitle: { x: number; y: number; size: number; text: string } | null;
  /** «?» over a stacked column with a segment not known (phase B6). */
  unknownMark: BarText | null;
}

interface Scale { lo: number; hi: number }

/** Where a text sits around its baseline, as a part of its size: above the
 *  baseline 0.8, under it 0.2. The centre of a line is 0.4 under the middle. */
const ASCENT = 0.8;
const DESCENT = 0.2;
const CENTRE = 0.4;
/** The legend under or over the chart takes at most this part of the height. */
const LEGEND_MAX = 0.35;
/** The legend at the right and the names column of a horizontal chart take
 *  at most this part of the width. */
const NAMES_MAX = 0.4;
/** The margin of the floor and the ceil of the minor lines. */
const EPS = 1e-9;

/** The ticks of a shared scale without `bar_ticks`: about one every four
 *  lines of text (40 px at the font 10), from 3 to 11 (decision of the
 *  maintainer, 12-12-2026). */
export function autoTicks(axisLength: number, fontSize: number): number {
  return clamp(Math.floor(axisLength / (4 * fontSize)) + 1, 3, 11);
}

/** The sine and the cosine of a turn of the names (phase B4), written out so
 *  that the two engines give the same numbers. Null: not turned. */
function turnOf(angle: number | null | undefined): { deg: number; s: number; c: number } | null {
  if (angle === 45) return { deg: 45, s: Math.SQRT1_2, c: Math.SQRT1_2 };
  if (angle === 90) return { deg: 90, s: 1, c: 0 };
  return null;
}

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
const frac = (sc: Scale, v: number) => clamp((v - sc.lo) / ((sc.hi - sc.lo) || 1), 0, 1);

/** The scale of one series side by side: its `min`/`max`, default 0..100. */
function seriesScale(s: BarLayoutSeries): Scale {
  const lo = s.min ?? 0;
  const hi = s.max ?? 100;
  return hi > lo ? { lo, hi } : { lo: 0, hi: 100 };
}

/** `text` as it fits in `maxW` px: whole, shortened with «…», or null when
 *  not even one character and «…» fit. */
export function fitText(text: string, size: number, maxW: number, measure: MeasureText): string | null {
  if (text === "" || maxW <= 0) return null;
  if (measure(text, size) <= maxW) return text;
  const chars = [...text];
  for (let k = chars.length - 1; k >= 1; k--) {
    const head = chars.slice(0, k).join("").trimEnd();
    if (head === "") continue;
    const t = `${head}…`;
    if (measure(t, size) <= maxW) return t;
  }
  return null;
}

export function barLayout(c: BarLayoutInput, measure: MeasureText = estimateTextWidth): BarLayout {
  const corpo = c.fontSize;
  const minor = corpoSecondario(corpo);
  const n = c.series.length;
  const vals = c.series.map((_, i) => {
    const v = c.values[i];
    return typeof v === "number" && Number.isFinite(v) ? v : 0;
  });
  // A hidden series counts as 0 for the scale and the stack (phase B5), and a
  // series whose value is not known too (phase B6).
  const hidden = new Set(c.hidden ?? []);
  const bad = new Set((c.bad ?? []).filter((i) => i >= 0 && i < n && !hidden.has(i)));
  const eff = vals.map((v, i) => (hidden.has(i) || bad.has(i) ? 0 : v));
  const total = eff.reduce((a, b) => a + b, 0);
  const dataLo = eff.reduce((a, b) => Math.min(a, b), 0);
  const dataHi = eff.reduce((a, b) => Math.max(a, b), 0);
  const shared = c.sharedScale === true;
  const ticksSet = c.ticks ?? null;
  // With the scale per series, the shared scale is there only when stacked or
  // when all the series have the same scale. The round shared scale comes
  // after the bands, because its ticks depend on the length of the axis.
  let common: Scale | null = null;
  if (!shared) {
    if (c.stacked) common = { lo: c.min ?? Math.min(0, dataLo), hi: c.max ?? Math.max(total, 1) };
    else if (n > 0) {
      const first = seriesScale(c.series[0]);
      if (c.series.every((s) => { const sc = seriesScale(s); return sc.lo === first.lo && sc.hi === first.hi; })) common = first;
    }
  }
  const ticksVisible = shared ? ticksSet === null || ticksSet >= 2 : (ticksSet ?? 0) > 1 && common !== null;

  // The legend (phase B5). Under or over the chart: 2 columns as wide as
  // half the frame, at most LEGEND_MAX of the height. At the right: 1 column
  // as wide as the widest entry, at most NAMES_MAX of the width, as high as
  // the frame under the band of the values. What has no room becomes the
  // last entry, «+k».
  const legendPos = c.legendPosition === "right" || c.legendPosition === "top" ? c.legendPosition : "bottom";
  const legendRow = minor + 4;
  const padTop = 20;
  const valueTexts = vals.map((v, i) => (bad.has(i) ? "?" : `${toFixed(v, c.decimals)}${unitSuffix(c.unit)}`));
  const legendValues = c.legendValues === true;
  const entryW = 22 + c.series.reduce((m, s) => Math.max(m, measure(s.label, minor)), 0)
    + (legendValues ? 6 + valueTexts.reduce((m, t) => Math.max(m, measure(t, minor)), 0) : 0);
  const colsSet = typeof c.legendColumns === "number" && Number.isFinite(c.legendColumns) ? Math.round(c.legendColumns) : null;
  const rowsFit = Math.max(0, Math.floor(legendPos === "right"
    ? (c.h - padTop - 4) / legendRow
    : (c.h * LEGEND_MAX - 4) / legendRow));
  let legendCols: number;
  if (colsSet !== null && colsSet > 0) legendCols = Math.min(colsSet, 6);
  else if (colsSet === null) legendCols = legendPos === "right" ? 1 : 2;
  else if (legendPos === "right") {
    // As few columns as hold all the entries, as many as the width allows.
    const byWidth = Math.max(1, Math.floor((c.w * NAMES_MAX) / entryW));
    legendCols = clamp(Math.ceil(n / Math.max(rowsFit, 1)), 1, Math.min(6, byWidth));
  } else legendCols = clamp(Math.min(Math.floor(c.w / entryW), n), 1, 6);
  const legendRows = c.showLegend ? Math.min(Math.ceil(n / legendCols), rowsFit) : 0;
  const legendH = legendRows > 0 && legendPos !== "right" ? legendRows * legendRow + 4 : 0;
  const legendW = legendRows > 0 && legendPos === "right" ? Math.min(legendCols * entryW, c.w * NAMES_MAX) : 0;
  // The legend over the chart pushes down the plot and the band of the values.
  const topBand = legendPos === "top" ? legendH : 0;
  // The texts right of the plot (the values of a horizontal chart, the last
  // tick number) stop at the legend at the right, or at the frame.
  const rightEdge = c.w - 2 - legendW;

  // The bands. From the left: the Y title, then the ticks (vertical) or the
  // names (horizontal). Under the plot: the names (vertical) or the ticks
  // (horizontal), then the legend. The names band holds the widest name, up
  // to NAMES_MAX.
  const titleBand = c.yTitle !== "" ? corpo + 4 : 0;
  const namesBand = c.horizontal && c.showLabels
    ? Math.min(Math.max(42, c.series.reduce((m, s) => Math.max(m, measure(s.label, corpo)), 0) + 6), c.w * NAMES_MAX)
    : 0;
  // Phase B4, vertical charts only: the turned names (side by side) and the
  // values turned by 90°. The band of the turned names holds the widest
  // name, up to NAMES_MAX of the height.
  const nameTurn = !c.horizontal && !c.stacked && c.showLabels ? turnOf(c.labelAngle) : null;
  const vertValues = !c.horizontal && c.valuesVertical === true;
  const widestName = nameTurn ? c.series.reduce((m, s) => Math.max(m, measure(s.label, corpo)), 0) : 0;
  const padT = padTop + topBand;
  const bottomBand = !c.horizontal && c.showLabels
    ? (nameTurn ? Math.min(widestName * nameTurn.s + corpo * nameTurn.c + 8, c.h * NAMES_MAX) : 18 + corpo)
    : c.horizontal && ticksVisible ? Math.max(8, minor + 6) : 8;
  const padB = bottomBand + (legendPos === "bottom" ? legendH : 0);
  const padR = 8 + legendW;
  const plotH = Math.max(10, c.h - padT - padB);
  // Horizontal, the band on the left does not depend on the ticks.
  const axisLength = c.horizontal ? Math.max(10, c.w - (titleBand + 8 + namesBand) - padR) : plotH;

  // The scale and its ticks, as parts of the scale. `stepF` is the distance
  // between two ticks, for the minor lines.
  let tickValues: { f: number; text: string }[] = [];
  let stepF = 0;
  if (shared) {
    let lo: number;
    let hi: number;
    if (c.stacked) { lo = Math.min(0, dataLo); hi = Math.max(total, 1); }
    else if (c.series.some((s) => s.min != null || s.max != null)) {
      lo = c.series.reduce((m, s) => Math.min(m, seriesScale(s).lo), Infinity);
      hi = c.series.reduce((m, s) => Math.max(m, seriesScale(s).hi), -Infinity);
    } else { lo = Math.min(0, dataLo); hi = Math.max(0, dataHi); }
    const count = ticksSet !== null && ticksSet >= 2 ? ticksSet : autoTicks(axisLength, corpo);
    const axis = niceAxis(c.min ?? lo, c.max ?? hi, count, c.min == null, c.max == null);
    common = { lo: axis.lo, hi: axis.hi };
    if (ticksVisible) {
      const span = axis.hi - axis.lo;
      tickValues = axis.ticks.map((t) => ({ f: (t.value - axis.lo) / span, text: t.text }));
      stepF = axis.step / span;
    }
  } else if (ticksVisible && common) {
    const nt = ticksSet ?? 0;
    for (let i = 0; i < nt; i++) {
      const f = i / (nt - 1);
      const v = common.lo + f * (common.hi - common.lo);
      tickValues.push({ f, text: toFixed(v, Math.abs(v) < 10 ? c.decimals : 0) });
    }
    stepF = 1 / (nt - 1);
  }
  // Stacked, the segments use the shared scale: there is always one.
  const stackScale: Scale = common ?? { lo: 0, hi: 1 };

  // The tick band (vertical): the widest number, never narrower than before B2.
  const tickBand = !c.horizontal && ticksVisible
    ? Math.max(25 + minor, tickValues.reduce((m, t) => Math.max(m, measure(t.text, minor)), 0) + 8)
    : 8;
  const padL = titleBand + tickBand + namesBand;
  const plotW = Math.max(10, c.w - padL - padR);
  const slot = (c.horizontal ? plotH : plotW) / (c.stacked ? 1 : Math.max(n, 1));
  const barW = slot * (1 - clamp(c.gap, 0, 0.9));
  const baseX = padL;
  const baseY = padT;
  const axisY = baseY + plotH;

  const title = c.yTitle !== "" ? fitText(c.yTitle, corpo, plotH, measure) : null;
  const out: BarLayout = {
    plot: { x: baseX, y: baseY, w: plotW, h: plotH },
    axes: [{ x0: baseX, y0: baseY, x1: baseX, y1: axisY }],
    grid: [], gridWidth: 1, gridDash: [], ticks: [], bars: [], thresholds: [], legend: [], legendMore: null,
    yTitle: title !== null ? { x: titleBand / 2, y: baseY + plotH / 2, size: corpo, text: title } : null,
    unknownMark: null,
  };

  if (common && c.zeroLine !== false) {
    const zf = frac(common, 0);
    out.axes.push(c.horizontal
      ? { x0: baseX + plotW * zf, y0: baseY, x1: baseX + plotW * zf, y1: axisY }
      : { x0: baseX, y0: axisY - plotH * zf, x1: baseX + plotW, y1: axisY - plotH * zf });
  }

  // The grid: style, width, minor lines between the ticks.
  const gridStyle = c.gridStyle ?? "lines";
  const gw = typeof c.gridWidth === "number" && c.gridWidth > 0 ? c.gridWidth : 1;
  out.gridWidth = gw;
  out.gridDash = gridStyle === "dashed" ? [4 * gw, 3 * gw] : gridStyle === "dots" ? [gw, 2 * gw] : [];
  const showGrid = gridStyle !== "none";
  const every = Math.max(1, Math.round(typeof c.gridMajorEvery === "number" ? c.gridMajorEvery : 1));
  if (showGrid && every > 1 && tickValues.length > 0 && stepF > 0) {
    const sub = stepF / every;
    const f0 = tickValues[0].f;
    const last = Math.floor((1 - f0) / sub + EPS);
    for (let j = Math.ceil((0 - f0) / sub - EPS); j <= last; j++) {
      if (((j % every) + every) % every === 0) continue;
      const f = f0 + j * sub;
      out.grid.push({
        minor: true,
        line: c.horizontal
          ? { x0: baseX + plotW * f, y0: baseY, x1: baseX + plotW * f, y1: axisY }
          : { x0: baseX, y0: axisY - plotH * f, x1: baseX + plotW, y1: axisY - plotH * f },
      });
    }
  }

  for (const { f, text } of tickValues) {
    if (c.horizontal) {
      const tx = baseX + plotW * f;
      if (showGrid) out.grid.push({ minor: false, line: { x0: tx, y0: baseY, x1: tx, y1: axisY + 3 } });
      // Under the axis, centred on the tick, but inside the frame.
      const half = measure(text, minor) / 2;
      const [x, anchor]: [number, BarText["anchor"]] =
        tx + half > rightEdge ? [rightEdge, "end"] : tx - half < 2 ? [2, "start"] : [tx, "middle"];
      out.ticks.push({ x, y: axisY + minor + 3, text, anchor, size: minor, role: "tick" });
    } else {
      const ty = axisY - plotH * f;
      if (showGrid) out.grid.push({ minor: false, line: { x0: baseX - 3, y0: ty, x1: baseX + plotW, y1: ty } });
      out.ticks.push({ x: baseX - 5, y: ty + 3, text, anchor: "end", size: minor, role: "tick" });
    }
  }

  // `bar_sort` (phase B6): the slot of each bar side by side. The key is the
  // drawn length, signed: with the shared scale it goes as the value. The bad
  // bars go last, in their order; the ties keep the order of the series.
  const sort = !c.stacked && (c.sort === "desc" || c.sort === "asc") ? c.sort : null;
  const order = c.series.map((_, i) => i);
  if (sort) {
    const key = (i: number) => {
      const sc = shared && common ? common : seriesScale(c.series[i]);
      return frac(sc, vals[i]) - frac(sc, 0);
    };
    order.sort((a, b) => {
      const ba = bad.has(a);
      const bb = bad.has(b);
      if (ba !== bb) return ba ? 1 : -1;
      const d = ba ? 0 : sort === "desc" ? key(b) - key(a) : key(a) - key(b);
      return d !== 0 ? d : a - b;
    });
  }
  const slotOf: number[] = [];
  order.forEach((i, k) => { slotOf[i] = k; });

  c.series.forEach((s, i) => {
    // A hidden series (phase B5) has no length and no value; in a stacked
    // bar it has no segment. A series not known (phase B6) has no segment
    // either; side by side it is the grey track with «?».
    if (c.stacked && (hidden.has(i) || bad.has(i))) return;
    const v = eff[i];
    const isBad = bad.has(i);
    const showValue = isBad || (c.showValues && !hidden.has(i));
    const valText = isBad ? "?" : `${toFixed(v, c.decimals)}${unitSuffix(c.unit)}`;
    const tw = showValue ? measure(valText, corpo) : 0;
    const value = (x: number, y: number, anchor: BarText["anchor"], role: BarTextRole): BarText =>
      ({ x, y, text: valText, anchor, size: corpo, role: isBad ? "unknown" : role });
    // A value turned by 90° (phase B4): its centre; its length goes along
    // the bar, its size across.
    const upright = (x: number, y: number, role: BarTextRole): BarText =>
      ({ x, y, text: valText, anchor: "middle", size: corpo, role, angle: 90 });
    if (c.stacked) {
      // One bar made of the segments, from the base: the shared scale. The
      // value sits in the middle of its segment, when it fits there.
      const before = eff.slice(0, i).reduce((a, b) => a + b, 0);
      const f0 = frac(stackScale, before);
      const f1 = frac(stackScale, before + v);
      if (c.horizontal) {
        const x0 = baseX + plotW * Math.min(f0, f1);
        const segW = plotW * Math.abs(f1 - f0);
        const by = baseY + (plotH - barW) / 2;
        out.bars.push({
          index: i, rect: { x: x0, y: by, w: segW, h: barW }, radius: 0, label: null,
          value: showValue && tw + 6 <= segW && corpo <= barW
            ? value(x0 + segW / 2, by + barW / 2 + corpo * CENTRE, "middle", "onBar")
            : null,
          bad: false, negative: v < 0, track: null,
        });
      } else {
        const y0 = axisY - plotH * Math.max(f0, f1);
        const segH = plotH * Math.abs(f1 - f0);
        const bx = baseX + (plotW - barW) / 2;
        let segValue: BarText | null = null;
        if (showValue && vertValues) {
          if (tw + 2 <= segH && corpo + 4 <= barW) segValue = upright(bx + barW / 2, y0 + segH / 2, "onBar");
        } else if (showValue && corpo + 2 <= segH && tw + 4 <= barW) {
          segValue = value(bx + barW / 2, y0 + segH / 2 + corpo * CENTRE, "middle", "onBar");
        }
        out.bars.push({
          index: i, rect: { x: bx, y: y0, w: barW, h: segH }, radius: 0, label: null, value: segValue,
          bad: false, negative: v < 0, track: null,
        });
      }
      return;
    }
    // Side by side: one bar per series, from the zero of its own scale. The
    // value goes beyond the end of the bar; when it has no room there, inside
    // the end of the bar; when it has no room there either, nowhere. A
    // negative value on a scale that starts at 0 has a bar of no length: its
    // value goes on the other side of the zero.
    // A bar not known (phase B6) is as long as its track, and its «?» goes
    // where the value of a positive bar goes.
    const sc = shared && common ? common : seriesScale(s);
    const fv = isBad ? 1 : frac(sc, v);
    const zf = isBad ? 0 : frac(sc, 0);
    const k = slotOf[i];
    if (c.horizontal) {
      const vx = baseX + plotW * fv;
      const zx = baseX + plotW * zf;
      const bx = Math.min(vx, zx);
      const bw = Math.abs(vx - zx);
      const by = baseY + k * slot + (slot - barW) / 2;
      const ty = by + barW / 2 + corpo * CENTRE;
      // One line of text for each slot, or the texts of two bars overlap.
      const rowFits = corpo <= slot;
      const inside = rowFits && tw + 6 <= bw && corpo <= barW;
      let val: BarText | null = null;
      if (showValue && rowFits) {
        const right = bx + bw + 3 + tw <= rightEdge;
        if (v < 0) {
          if (bx - 3 - tw >= baseX + 2) val = value(bx - 3, ty, "end", "value");
          else if (inside) val = value(bx + 3, ty, "start", "onBar");
          else if (bw === 0 && right) val = value(bx + 3, ty, "start", "value");
        } else if (right) val = value(bx + bw + 3, ty, "start", "value");
        else if (inside) val = value(bx + bw - 3, ty, "end", "onBar");
      }
      const name = c.showLabels && rowFits ? fitText(s.label, corpo, namesBand, measure) : null;
      out.bars.push({
        index: i, rect: { x: bx, y: by, w: bw, h: barW }, radius: 2, value: val,
        label: name !== null ? { x: titleBand + 4, y: ty, text: name, anchor: "start", size: corpo, role: "label" } : null,
        bad: isBad, negative: v < 0,
        track: c.track === true && !isBad ? { x: baseX, y: by, w: plotW, h: barW } : null,
      });
    } else {
      const bx = baseX + k * slot + (slot - barW) / 2;
      const cx = bx + barW / 2;
      const vy = axisY - plotH * fv;
      const zy = axisY - plotH * zf;
      const by = Math.min(vy, zy);
      const bh = Math.abs(vy - zy);
      const colFits = tw <= slot - 2;
      const inside = corpo + 4 <= bh && tw + 4 <= barW;
      let val: BarText | null = null;
      if (showValue && vertValues && !isBad) {
        // Turned by 90° (phase B4): the same places, with the length of the
        // text along the bar and its size across.
        const colFitsUp = corpo <= slot - 2;
        const insideUp = tw + 4 <= bh && corpo + 4 <= barW;
        const overUp = colFitsUp && by - 3 - tw >= topBand + 2;
        if (v < 0) {
          if (colFitsUp && by + bh + 3 + tw <= axisY) val = upright(cx, by + bh + 3 + tw / 2, "value");
          else if (insideUp) val = upright(cx, by + bh - 2 - tw / 2, "onBar");
          else if (bh === 0 && overUp) val = upright(cx, by - 3 - tw / 2, "value");
        } else if (overUp) val = upright(cx, by - 3 - tw / 2, "value");
        else if (insideUp) val = upright(cx, by + 2 + tw / 2, "onBar");
      } else if (showValue) {
        // Over the bar, inside the frame (the band above the plot too), under
        // the legend over the chart.
        const over = colFits && by - 3 - corpo * ASCENT >= topBand + 2;
        if (v < 0) {
          // Under the bar, but not into the names under the plot.
          const y = by + bh + 3 + corpo * ASCENT;
          if (colFits && y + corpo * DESCENT <= axisY) val = value(cx, y, "middle", "value");
          else if (inside) val = value(cx, by + bh - 2 - corpo * DESCENT, "middle", "onBar");
          else if (bh === 0 && over) val = value(cx, by - 3, "middle", "value");
        } else if (over) val = value(cx, by - 3, "middle", "value");
        else if (inside) val = value(cx, by + 2 + corpo * ASCENT, "middle", "onBar");
      }
      let label: BarText | null = null;
      if (c.showLabels && nameTurn) {
        // A turned name (phase B4) hangs from its end, 4 px under the axis
        // at the centre of its column, and goes down to the left. It stays
        // inside its band and inside the frame. Two neighbours closer than
        // the size of the text overlap: then no name.
        const { deg, s: sin, c: cos } = nameTurn;
        if (slot * sin >= corpo + 2) {
          const alongBand = (bottomBand - 8 - corpo * cos) / sin;
          const alongFrame = cos > 0 ? (cx - 2 - (corpo * sin) / 2) / cos : Infinity;
          const name = fitText(s.label, corpo, Math.min(alongBand, alongFrame), measure);
          if (name !== null) {
            const len = measure(name, corpo);
            label = {
              x: cx - (cos * len) / 2, y: axisY + 4 + (cos * corpo) / 2 + (sin * len) / 2,
              text: name, anchor: "middle", size: corpo, role: "label", angle: deg,
            };
          }
        }
      } else if (c.showLabels) {
        const name = fitText(s.label, corpo, slot - 2, measure);
        if (name !== null) label = { x: cx, y: axisY + corpo + 4, text: name, anchor: "middle", size: corpo, role: "label" };
      }
      out.bars.push({
        index: i, rect: { x: bx, y: by, w: barW, h: bh }, radius: 2, value: val, label,
        bad: isBad, negative: v < 0,
        track: c.track === true && !isBad ? { x: bx, y: baseY, w: barW, h: plotH } : null,
      });
    }
  });

  // A stacked column with a segment not known (phase B6): «?» over it, or at
  // its right when horizontal, inside the frame.
  if (c.stacked && bad.size > 0) {
    const tw = measure("?", corpo);
    const mark = (x: number, y: number, anchor: BarText["anchor"]): BarText =>
      ({ x, y, text: "?", anchor, size: corpo, role: "unknown" });
    if (c.horizontal) {
      const by = baseY + (plotH - barW) / 2;
      const ty = by + barW / 2 + corpo * CENTRE;
      const end = out.bars.reduce((m, b) => Math.max(m, b.rect.x + b.rect.w), baseX + plotW * frac(stackScale, 0));
      out.unknownMark = end + 3 + tw <= rightEdge ? mark(end + 3, ty, "start") : mark(rightEdge, ty, "end");
    } else {
      const top = out.bars.reduce((m, b) => Math.min(m, b.rect.y), axisY - plotH * frac(stackScale, 0));
      out.unknownMark = mark(baseX + plotW / 2, Math.max(top - 3, topBand + 2 + corpo * ASCENT), "middle");
    }
  }

  // Thresholds: one scale only, and strictly inside it (on the edge a dashed
  // line would look like the edge itself).
  if (c.showThresholds && common) {
    const sc = common;
    const all: [number | null | undefined, "warn" | "alarm"][] = [
      [c.warnHigh, "warn"], [c.alarmHigh, "alarm"], [c.warnLow, "warn"], [c.alarmLow, "alarm"],
    ];
    for (const [v, kind] of all) {
      if (typeof v !== "number" || !(v > sc.lo && v < sc.hi)) continue;
      const f = frac(sc, v);
      out.thresholds.push({
        kind,
        line: c.horizontal
          ? { x0: baseX + plotW * f, y0: baseY, x1: baseX + plotW * f, y1: axisY }
          : { x0: baseX, y0: axisY - plotH * f, x1: baseX + plotW, y1: axisY - plotH * f },
      });
    }
  }

  // The legend: the cells in rows (left to right, then down) or in columns
  // (down, then right), the names shortened to the cell. With more series
  // than cells, the last cell says «+k». The value is at the right of the
  // cell, and the name has the room left of it.
  if (legendRows > 0) {
    const cells = legendRows * legendCols;
    const shown = n > cells ? cells - 1 : n;
    const rowsUsed = Math.ceil(Math.min(n, cells) / legendCols);
    const colW = legendPos === "right" ? legendW / legendCols : c.w / legendCols;
    const x0 = legendPos === "right" ? c.w - legendW : 6;
    const y0 = legendPos === "bottom" ? c.h - legendH + 2 : legendPos === "top" ? 2 : padT;
    const cell = (k: number) => {
      const [col, row] = c.legendOrder === "columns"
        ? [Math.floor(k / rowsUsed), k % rowsUsed]
        : [k % legendCols, Math.floor(k / legendCols)];
      return { lx: x0 + col * colW, ly: y0 + row * legendRow };
    };
    // The swatch is 8 px: with a bigger font it goes down to the middle of
    // the text. The baseline is 2 px over the bottom of the line.
    const swatchDy = Math.max(0, (minor - 9) / 2);
    for (let i = 0; i < shown; i++) {
      const { lx, ly } = cell(i);
      const off = hidden.has(i);
      const role: BarTextRole = off ? "legendHidden" : "legend";
      const room = colW - 22;
      const vt = legendValues ? valueTexts[i] : null;
      const vw = vt !== null ? measure(vt, minor) : 0;
      // EPS: the widest entry gives exactly its own width back, and the
      // sum and the difference must not cut it by a rounding.
      const withValue = vt !== null && vw <= room + EPS;
      const name = fitText(c.series[i].label, minor, (withValue ? room - vw - 6 : room) + EPS, measure);
      out.legend.push({
        index: i,
        swatch: { x: lx, y: ly + swatchDy, w: 8, h: 8 },
        text: name !== null ? { x: lx + 12, y: ly + minor - 2, text: name, anchor: "start", size: minor, role } : null,
        value: withValue
          ? { x: lx + colW - 10, y: ly + minor - 2, text: vt, anchor: "end", size: minor, role: !off && bad.has(i) ? "unknown" : role }
          : null,
        hit: { x: lx - 3, y: ly - 2, w: colW, h: legendRow },
        hidden: off,
      });
    }
    if (shown < n) {
      const { lx, ly } = cell(shown);
      out.legendMore = { x: lx, y: ly + minor - 2, text: `+${n - shown}`, anchor: "start", size: minor, role: "legend" };
    }
  }
  return out;
}
