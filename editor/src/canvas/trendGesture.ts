/** The finger and the mouse on the trend: one state machine for the two
 *  engines (plan `docs/plans/2026-12-10-grafici-trend-e-barre.md`, phase T1).
 *
 *  Rust twin: `runtime/crates/hmi-core/src/trend_gesture.rs`. The cases are
 *  in `tests/fixtures/trend-gestures.json`, read by the tests of both.
 *
 *  The machine knows only pixels. The caller converts x to a time, draws the
 *  reading and the zoom box, and changes the view. The rules:
 *  - a tap pins the values window at that point; a tap far from the pinned
 *    line moves it there; a tap on the line closes it (the finger margin is
 *    the side of the buttons, `fingerMarginPx`; the mouse has 10 px);
 *  - a finger drag reads the values; on release the window stays pinned;
 *  - hold the finger still 500 ms, then drag: a zoom box, in time only
 *    until the box is taller than a quarter of the plot;
 *  - with a zoom, a drag pans (the mouse with Shift draws a zoom box);
 *  - in markers mode a tap adds a marker, or removes the one under it; a
 *    finger drag reads, and the lift does the same as a tap there (a finger
 *    on a panel moves more than 8 px in a tap: test of the 15-12-2026);
 *  - a legend too long for its row is one entry, `legendMenu`: a tap on it
 *    opens the list of the traces.
 *
 *  The view stack (phase T2) is at the end of the file: what the trend shows,
 *  and how the zooms, ↶, ⟲, ◀/▶ and the pan change it. */

/** A move up to this distance on each axis is still a tap. */
export const MOVE_THRESHOLD_PX = 8;
/** Hold the finger still this long and the drag selects a zoom. */
export const HOLD_MS = 500;
/** The margin of a tap around a drawn button, and around the pinned line
 *  and the markers for the mouse. The finger uses `fingerMarginPx`. */
export const TAP_MARGIN_PX = 10;
/** A finger zoom box takes the values (Y) too only when it is taller than
 *  this part of the plot: a finger never drags in a perfect line. */
export const FINGER_Y_ZOOM_FRACTION = 0.25;
/** The legend entries are text: a small margin only. */
const LEGEND_MARGIN_PX = 2;

export interface Rect { x: number; y: number; w: number; h: number }

export interface GestureContext {
  /** The plot area: a tap outside it (and outside legend and buttons) does nothing. */
  plot: Rect;
  legend: { rect: Rect; index: number }[];
  /** The entry drawn in place of a legend that does not fit (`legendFits`). */
  legendMenu?: Rect;
  /** Buttons drawn in the chart (LVGL). On the web they are DOM buttons: empty. */
  buttons: { rect: Rect; id: number }[];
  /** The x of the pinned window, or null when there is none or it is off the plot. */
  pinX: number | null;
  markerXs: number[];
  markersMode: boolean;
  zoomed: boolean;
  panEnabled: boolean;
  /** The margin of the finger around the pinned line and the markers: the
   *  side of the buttons of the trend. Absent: `TAP_MARGIN_PX`. */
  fingerMarginPx?: number;
}

export type PointerKind = "finger" | "mouse";
export type GesturePhase = "idle" | "pressed" | "reading" | "panning" | "selecting";

export interface GestureState {
  phase: GesturePhase;
  x0: number;
  y0: number;
  x: number;
  y: number;
  t0: number;
  kind: PointerKind;
  shift: boolean;
}

export type GestureEvent =
  | { type: "down"; x: number; y: number; t: number; kind: PointerKind; shift?: boolean }
  | { type: "move"; x: number; y: number; t: number }
  | { type: "up"; x: number; y: number; t: number }
  | { type: "tick"; t: number }
  | { type: "cancel" };

export type GestureEffect =
  | { type: "read"; x: number }
  | { type: "readEnd" }
  /** `withY`: the box takes the values too; without it the caller draws the
   *  box as tall as the plot, as the zoom will be. */
  | { type: "selectBox"; x0: number; y0: number; x1: number; y1: number; withY: boolean }
  | { type: "selectEnd" }
  | { type: "zoom"; x0: number; y0: number; x1: number; y1: number; withY: boolean }
  | { type: "panPreview"; dx: number }
  | { type: "panCommit"; dx: number }
  | { type: "panCancel" }
  | { type: "pin"; x: number }
  | { type: "unpin" }
  | { type: "legend"; index: number }
  | { type: "legendMenu" }
  | { type: "button"; id: number }
  | { type: "marker"; x: number }
  | { type: "markerRemove"; index: number };

export const IDLE: GestureState = { phase: "idle", x0: 0, y0: 0, x: 0, y: 0, t0: 0, kind: "finger", shift: false };

const inside = (r: Rect, x: number, y: number, m: number) =>
  x >= r.x - m && x <= r.x + r.w + m && y >= r.y - m && y <= r.y + r.h + m;

const beyond = (s: GestureState, x: number, y: number) =>
  Math.abs(x - s.x0) > MOVE_THRESHOLD_PX || Math.abs(y - s.y0) > MOVE_THRESHOLD_PX;

/** A zoom box from the start of `s` to y takes the values too: for the
 *  finger past a quarter of the plot height, for the mouse past the drag
 *  threshold. */
const boxWithY = (s: GestureState, y: number, c: GestureContext) =>
  Math.abs(y - s.y0) > (s.kind === "finger" ? c.plot.h * FINGER_Y_ZOOM_FRACTION : MOVE_THRESHOLD_PX);

const selectBox = (s: GestureState, x: number, y: number, c: GestureContext): GestureEffect =>
  ({ type: "selectBox", x0: s.x0, y0: s.y0, x1: x, y1: y, withY: boxWithY(s, y, c) });

/** In markers mode, a tap or a lift at x: it removes the nearest marker in
 *  the margin, or adds one. */
function markerAt(x: number, c: GestureContext, margin: number): GestureEffect {
  let best = -1;
  let bestD = Infinity;
  c.markerXs.forEach((mx, i) => {
    const d = Math.abs(mx - x);
    if (d <= margin && d < bestD) { best = i; bestD = d; }
  });
  return best >= 0 ? { type: "markerRemove", index: best } : { type: "marker", x };
}

const marginOf = (c: GestureContext, kind: PointerKind) =>
  kind === "finger" ? c.fingerMarginPx ?? TAP_MARGIN_PX : TAP_MARGIN_PX;

/** What a tap at (x, y) does, in this order: legend, button, outside the plot,
 *  marker, the pinned line, a new pin. */
export function tapAt(x: number, y: number, c: GestureContext, kind: PointerKind): GestureEffect[] {
  const margin = marginOf(c, kind);
  if (c.legendMenu && inside(c.legendMenu, x, y, TAP_MARGIN_PX)) return [{ type: "legendMenu" }];
  for (const l of c.legend) {
    if (inside(l.rect, x, y, LEGEND_MARGIN_PX)) return [{ type: "legend", index: l.index }];
  }
  for (const b of c.buttons) {
    if (inside(b.rect, x, y, TAP_MARGIN_PX)) return [{ type: "button", id: b.id }];
  }
  if (!inside(c.plot, x, y, 0)) return [];
  if (c.markersMode) return [markerAt(x, c, margin)];
  if (c.pinX !== null && Math.abs(x - c.pinX) <= margin) return [{ type: "unpin" }];
  return [{ type: "pin", x }];
}

const clampToPlot = (x: number, p: Rect) => Math.min(p.x + p.w, Math.max(p.x, x));

function move(s: GestureState, x: number, y: number, t: number, c: GestureContext): { state: GestureState; effects: GestureEffect[] } {
  const n: GestureState = { ...s, x, y };
  const fx: GestureEffect[] = [];
  switch (s.phase) {
    case "idle":
      return { state: s, effects: [] };
    case "pressed":
      if (beyond(s, x, y)) {
        const pan = c.zoomed && c.panEnabled && !(s.kind === "mouse" && s.shift);
        if (pan) {
          n.phase = "panning";
          if (s.kind === "finger") fx.push({ type: "readEnd" });
          fx.push({ type: "panPreview", dx: x - s.x0 });
        } else if (s.kind === "mouse") {
          n.phase = "selecting";
          fx.push(selectBox(s, x, y, c));
        } else {
          n.phase = "reading";
          fx.push({ type: "read", x });
        }
      } else if (s.kind === "finger") {
        if (t - s.t0 >= HOLD_MS) {
          n.phase = "selecting";
          fx.push({ type: "readEnd" }, selectBox(s, x, y, c));
        } else {
          fx.push({ type: "read", x });
        }
      }
      break;
    case "reading":
      fx.push({ type: "read", x });
      break;
    case "panning":
      fx.push({ type: "panPreview", dx: x - s.x0 });
      break;
    case "selecting":
      fx.push(selectBox(s, x, y, c));
      break;
  }
  return { state: n, effects: fx };
}

/** One event: the next state and what the caller must do, in order. */
export function step(s: GestureState, e: GestureEvent, c: GestureContext): { state: GestureState; effects: GestureEffect[] } {
  switch (e.type) {
    case "down": {
      const state: GestureState = {
        phase: "pressed", x0: e.x, y0: e.y, x: e.x, y: e.y, t0: e.t, kind: e.kind, shift: e.shift ?? false,
      };
      return { state, effects: e.kind === "finger" ? [{ type: "read", x: e.x }] : [] };
    }
    case "move":
      return move(s, e.x, e.y, e.t, c);
    case "tick":
      if (s.phase === "pressed" && s.kind === "finger" && e.t - s.t0 >= HOLD_MS) {
        return {
          state: { ...s, phase: "selecting" },
          effects: [{ type: "readEnd" }, selectBox(s, s.x, s.y, c)],
        };
      }
      return { state: s, effects: [] };
    case "up": {
      if (s.phase === "idle") return { state: s, effects: [] };
      // An up away from the last move counts as a move there first; only its
      // new state matters, not what it would draw.
      const m = s.x !== e.x || s.y !== e.y ? move(s, e.x, e.y, e.t, c).state : s;
      const fx: GestureEffect[] = [];
      switch (m.phase) {
        case "pressed":
          if (m.kind === "finger") fx.push({ type: "readEnd" });
          fx.push(...tapAt(m.x0, m.y0, c, m.kind));
          break;
        case "reading":
          fx.push({ type: "readEnd" });
          fx.push(c.markersMode
            ? markerAt(clampToPlot(m.x, c.plot), c, marginOf(c, m.kind))
            : { type: "pin", x: clampToPlot(m.x, c.plot) });
          break;
        case "panning":
          fx.push({ type: "panCommit", dx: m.x - m.x0 });
          break;
        case "selecting":
          fx.push({ type: "selectEnd" });
          if (beyond(m, m.x, m.y)) {
            fx.push({
              type: "zoom", x0: m.x0, y0: m.y0, x1: m.x, y1: m.y,
              withY: boxWithY(m, m.y, c),
            });
          } else {
            fx.push(...tapAt(m.x0, m.y0, c, m.kind));
          }
          break;
      }
      return { state: IDLE, effects: fx };
    }
    case "cancel": {
      const fx: GestureEffect[] = [];
      if (s.phase === "reading" || (s.phase === "pressed" && s.kind === "finger")) fx.push({ type: "readEnd" });
      if (s.phase === "panning") fx.push({ type: "panCancel" });
      if (s.phase === "selecting") fx.push({ type: "selectEnd" });
      return { state: IDLE, effects: fx };
    }
  }
}

// ── The side of the buttons (collaudo of the dev.42, 11-12-2026) ──────────
//
// ↶, ⟲, ⬇ CSV, ⤢, ◀ and ▶ grow with the trend, and a finger can hit them.

/** `trend_button_pct` when the object has none. */
export const BUTTON_PCT_DEFAULT = 10;
export const BUTTON_SIDE_MIN_PX = 28;
export const BUTTON_SIDE_MAX_PX = 48;

/** The side of the buttons of a trend `w` × `h`: `pct` % of the shorter side,
 *  from 28 to 48 px. It is also the margin of a finger tap on the pinned
 *  line (`fingerMarginPx`). */
export function buttonSide(w: number, h: number, pct?: number): number {
  const p = pct !== undefined && Number.isFinite(pct) && pct > 0 ? pct : BUTTON_PCT_DEFAULT;
  return Math.min(BUTTON_SIDE_MAX_PX, Math.max(BUTTON_SIDE_MIN_PX, Math.round((Math.min(w, h) * p) / 100)));
}

// ── Where the plot starts (the «⬇ CSV» over the axis, 13-12-2026) ─────────
//
// The buttons sit in a row at the top right, 4 px from the edge. Until the
// dev.49 the plot started under the legend only, and «⬇ CSV» covered the top
// number of the axis. With buttons the plot starts under their row; the
// legend goes into the same row, on the left.

/** The distance of the row of buttons from the top edge. */
export const BUTTON_TOP_PX = 4;

/** The top of the plot and the centre line of the legend. `legend`: more
 *  than one tag; `buttons`: the row of buttons is there; `side`: their side
 *  (`buttonSide`); `font`: the body of the axis text, whose top number is
 *  centred on the top of the plot. */
export function plotTop(legend: boolean, buttons: boolean, side: number, font: number): { top: number; legendY: number } {
  const base = 6 + (legend ? 14 : 0);
  if (!buttons) return { top: base, legendY: base - 8 };
  return {
    top: Math.max(base, BUTTON_TOP_PX + side + 2 + Math.ceil(font / 2)),
    legendY: BUTTON_TOP_PX + side / 2,
  };
}

// ── A legend too long for its row (test of the 15-12-2026) ────────────────
//
// The legend is one row, from the left edge to the buttons. With 13 traces
// only the first were in view. When the row is too short the trend draws one
// entry, «Traces 9/13», and a tap on it opens the list of the traces.

/** The square of the colour and the space before the name of an entry. */
export const LEGEND_SWATCH_PX = 12;
/** The space between two entries. */
export const LEGEND_GAP_PX = 12;

/** The legend with entries as wide as `widths` (the text of each) fits in
 *  `available` px. */
export function legendFits(widths: number[], available: number): boolean {
  if (widths.length === 0) return true;
  const total = widths.reduce((a, w) => a + LEGEND_SWATCH_PX + w, 0) + LEGEND_GAP_PX * (widths.length - 1);
  return total <= available;
}

// ── The view stack (phase T2) ──────────────────────────────────────────────
//
// What the trend shows: a base and a list of zooms. The top zoom wins; without
// zooms, the base. ↶ removes the top zoom, ⟲ goes back to the live window and
// clears ◀/▶ too. A drag with a zoom moves the top zoom, never past now.
// ◀/▶ move the base, only without zooms. A preset clears the zooms.

/** A time range in ms, with the value range of a zoom on the shared scale. */
export interface TimeRange { fromMs: number; toMs: number; yLo?: number; yHi?: number }

/** What the zooms rest on: the live window; the live window moved back with
 *  ◀/▶ (fixed at the push, `backMs` before now); a fixed range (the «all» and
 *  the «from … to» of the expanded view). */
export type ViewBase =
  | { kind: "live" }
  | { kind: "back"; backMs: number; fromMs: number; toMs: number }
  | { kind: "fixed"; fromMs: number; toMs: number };

export interface TrendView { base: ViewBase; zooms: TimeRange[] }

export const LIVE_VIEW: TrendView = { base: { kind: "live" }, zooms: [] };

export type ViewOp =
  | { op: "zoom"; range: TimeRange }
  | { op: "zoomBack" }
  | { op: "reset" }
  | { op: "pan"; deltaMs: number }
  | { op: "stepBack"; stepMs: number }
  | { op: "stepForward"; stepMs: number }
  | { op: "fixed"; fromMs: number; toMs: number };

/** The live window: no zoom, and the base is live. Only this view polls. */
export const isLive = (v: TrendView) => v.zooms.length === 0 && v.base.kind === "live";

/** The range to draw and to ask the history for. */
export function viewRange(v: TrendView, windowMs: number, now: number): TimeRange {
  const top = v.zooms[v.zooms.length - 1];
  if (top) return top;
  if (v.base.kind === "live") return { fromMs: now - windowMs, toMs: now };
  return { fromMs: v.base.fromMs, toMs: v.base.toMs };
}

/** The base moved `backMs` before now, or live at 0. */
const backBase = (backMs: number, windowMs: number, now: number): ViewBase =>
  backMs <= 0 ? { kind: "live" } : { kind: "back", backMs, fromMs: now - backMs - windowMs, toMs: now - backMs };

/** One operation on the view. An operation that does not apply gives the same view. */
export function applyView(v: TrendView, o: ViewOp, windowMs: number, now: number): TrendView {
  switch (o.op) {
    case "zoom":
      if (o.range.toMs <= o.range.fromMs) return v;
      return { base: v.base, zooms: [...v.zooms, o.range] };
    case "zoomBack":
      return v.zooms.length === 0 ? v : { base: v.base, zooms: v.zooms.slice(0, -1) };
    case "reset":
      return LIVE_VIEW;
    case "pan": {
      const top = v.zooms[v.zooms.length - 1];
      if (!top) return v;
      // Never past now: a zoom that already ends after now does not move forward.
      const d = Math.min(o.deltaMs, Math.max(0, now - top.toMs));
      if (d === 0) return v;
      return { base: v.base, zooms: [...v.zooms.slice(0, -1), { ...top, fromMs: top.fromMs + d, toMs: top.toMs + d }] };
    }
    case "stepBack":
      if (v.zooms.length > 0 || v.base.kind === "fixed") return v;
      return { base: backBase((v.base.kind === "back" ? v.base.backMs : 0) + o.stepMs, windowMs, now), zooms: [] };
    case "stepForward":
      if (v.zooms.length > 0 || v.base.kind !== "back") return v;
      return { base: backBase(v.base.backMs - o.stepMs, windowMs, now), zooms: [] };
    case "fixed":
      if (o.toMs <= o.fromMs) return v;
      return { base: { kind: "fixed", fromMs: o.fromMs, toMs: o.toMs }, zooms: [] };
  }
}

/** A pan of `dx` pixels on a plot `plotW` wide that shows `spanMs`: a drag to
 *  the right shows an earlier time. Whole milliseconds, toward zero (`|| 0`
 *  turns -0 into 0). */
export const panDeltaMs = (dx: number, plotW: number, spanMs: number) =>
  plotW <= 0 ? 0 : Math.trunc((-dx * spanMs) / plotW) || 0;
