// The measure markers of the expanded trend (plan
// docs/plans/2026-12-10-grafici-trend-e-barre.md, phase T4).
//
// Pure logic, no React: the list of markers, the pair «from» / «to» and the
// interval the measures cover. The panel (phase T5) has the same rules in
// Rust; both read the cases of tests/fixtures/trend-markers.json.
//
// Rules (decisions of the maintainer, 10-12-2026 and 12-12-2026):
// - a tap puts a marker; its number is the next one (M1, M2, …);
// - past the maximum (`trend_max_markers`, 2..6, default 2) the oldest goes;
// - after each new marker, the pair is the last two markers made;
// - a tap on a marker removes it; if it was in the pair, the pair goes back
//   to the last two markers that remain;
// - «Clear markers» removes all of them, and the numbers start again at M1;
// - the measures always go from the earlier marker to the later one, in
//   whatever order «from» and «to» name them.

export interface Marker {
  /** The number shown as «M<n>»: 1 for the first marker after a clear. */
  n: number;
  ts: number;
}

export interface MarkerState {
  /** In the order they were made: the first is the oldest. */
  markers: Marker[];
  /** The number the next marker gets. */
  next: number;
  /** The pair chosen for the measures, as marker numbers. */
  from: number | null;
  to: number | null;
}

export const MARKERS_DEFAULT = 2;
export const MARKERS_MIN = 2;
export const MARKERS_MAX = 6;

export const EMPTY_MARKERS: MarkerState = { markers: [], next: 1, from: null, to: null };

/** `trend_max_markers` as the view uses it: absent or not a number gives 2,
 *  the rest is rounded and kept in 2..6. */
export function maxMarkers(v: number | undefined | null): number {
  if (v === undefined || v === null || !Number.isFinite(v)) return MARKERS_DEFAULT;
  return Math.min(MARKERS_MAX, Math.max(MARKERS_MIN, Math.round(v)));
}

/** The pair of the last two markers made, or no pair with fewer than two. */
function lastPair(markers: Marker[]): { from: number | null; to: number | null } {
  if (markers.length < 2) return { from: null, to: null };
  return { from: markers[markers.length - 2].n, to: markers[markers.length - 1].n };
}

export function addMarker(s: MarkerState, ts: number, max: number): MarkerState {
  const all = [...s.markers, { n: s.next, ts }];
  const markers = all.slice(Math.max(0, all.length - maxMarkers(max)));
  return { markers, next: s.next + 1, ...lastPair(markers) };
}

export function removeMarker(s: MarkerState, n: number): MarkerState {
  if (!s.markers.some((m) => m.n === n)) return s;
  const markers = s.markers.filter((m) => m.n !== n);
  const pairKept = s.from !== null && s.to !== null && s.from !== n && s.to !== n;
  return pairKept ? { ...s, markers } : { ...s, markers, ...lastPair(markers) };
}

/** A smaller maximum (the field changed with the view open) drops the oldest. */
export function limitMarkers(s: MarkerState, max: number): MarkerState {
  const m = maxMarkers(max);
  if (s.markers.length <= m) return s;
  const markers = s.markers.slice(s.markers.length - m);
  const kept = (n: number | null) => n !== null && markers.some((k) => k.n === n);
  return kept(s.from) && kept(s.to) ? { ...s, markers } : { ...s, markers, ...lastPair(markers) };
}

export function clearMarkers(): MarkerState {
  return EMPTY_MARKERS;
}

/** «From» or «to» picked in its menu. */
export function choosePair(s: MarkerState, side: "from" | "to", n: number): MarkerState {
  if (!s.markers.some((m) => m.n === n)) return s;
  return side === "from" ? { ...s, from: n } : { ...s, to: n };
}

export interface MeasureRange {
  /** The earlier marker of the pair, and the later one. */
  first: Marker;
  second: Marker;
  fromMs: number;
  toMs: number;
}

/** The interval of the measures: from the earlier marker of the pair to the
 *  later one. None without a pair, with the same marker twice, or with two
 *  markers at the same instant (the interval would be empty). */
export function measureRange(s: MarkerState): MeasureRange | null {
  const a = s.markers.find((m) => m.n === s.from);
  const b = s.markers.find((m) => m.n === s.to);
  if (!a || !b || a.n === b.n) return null;
  const [first, second] = a.ts <= b.ts ? [a, b] : [b, a];
  const fromMs = Math.round(first.ts);
  const toMs = Math.round(second.ts);
  if (toMs <= fromMs) return null;
  return { first, second, fromMs, toMs };
}
