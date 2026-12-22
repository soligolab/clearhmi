// Editing a path on the canvas: points and segments (phase B2 of the plan
// docs/archive/2026-12-01-assistente-pipe-e-foglie.md, 02-12-2026).
//
// The same operations serve the points of a pipe, of a polyline and the
// motion path of any object. They are pure: the canvas reads the result and
// writes it with `onMove`, so one drag is one history step.

import type { PipePoint, SynopticObject } from "@/types";
import {
  TRATTO_DI_USCITA, aggancioCapi, aggancioLungo, frazioneLungo, percorsoTubo, piuVicinoSulPercorso, portaLungo, type Aggancio,
} from "@/canvas/tubazioni";

type Point = { x: number; y: number };

const TOLERANCE = 0.5;
const same = (a: Point, b: Point) => Math.abs(a.x - b.x) <= TOLERANCE && Math.abs(a.y - b.y) <= TOLERANCE;

/** The index of the second point of segment `i`. On a closed path the last
 *  segment goes back to the first point. */
export function segmentEnd(count: number, i: number, closed: boolean): number {
  return closed && i === count - 1 ? 0 : i + 1;
}

/** The middle of segment `i`. */
export function segmentMidpoint(points: Point[], i: number, closed = false): Point {
  const a = points[i];
  const b = points[segmentEnd(points.length, i, closed)];
  return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
}

/** Inserts a point in the middle of segment `i`, or at `at` (the middle of
 *  the grab line, `segmentGuide`). The closing segment of a closed path adds
 *  the point at the end, where that segment is. An index out of range
 *  changes nothing. A `dritto` segment gives two `dritto` halves: without the
 *  flag the first half became an L elbow (defect 8 of sws-validator). */
export function insertMidpoint(points: PipePoint[], i: number, closed = false, at?: Point): PipePoint[] {
  const segments = closed ? points.length : points.length - 1;
  if (!Number.isInteger(i) || i < 0 || i >= segments || points.length < 2) return points;
  const m = at ?? segmentMidpoint(points, i, closed);
  const out = points.slice();
  const straight = points[segmentEnd(points.length, i, closed)].dritto;
  out.splice(i + 1, 0, straight ? { x: m.x, y: m.y, dritto: true } : { x: m.x, y: m.y });
  return out;
}

/** The ends of the grab line of segment `i`. Next to a joined end whose exit
 *  corner `visiblePoints` left out, the line starts at that corner: it is the
 *  segment one sees, not the oblique line to the port (defect 7). */
export function segmentGuide(
  points: Point[],
  i: number,
  stubs: Stubs = [undefined, undefined],
  closed = false,
): [Point, Point] {
  const j = segmentEnd(points.length, i, closed);
  return [
    i === 0 && stubs[0] ? stubs[0] : points[i],
    j === points.length - 1 && stubs[1] ? stubs[1] : points[j],
  ];
}

type Stubs = [Point | undefined, Point | undefined];

export interface MoveSegmentOptions {
  /** Orthogonal routing: a horizontal segment moves only up or down, a
   *  vertical one only left or right, so it stays horizontal or vertical. */
  orthogonal?: boolean;
  closed?: boolean;
  /** A point that does not move (a pipe end joined to an object). */
  fixed?: (index: number) => boolean;
  /** An orthogonal or diagonal pipe: the router draws the exit segment of a
   *  joined end. A segment on that end does not move, and no point goes
   *  back into the exit segment (defect 10 of sws-validator). */
  routed?: boolean;
  /** The end of the exit segment of each joined end (`EditablePath.exits`). */
  exits?: Stubs;
  /** The exit corners left out of the points (`EditablePath.stubs`). */
  stubs?: Stubs;
}

/** Moves both points of segment `i` by `(dx, dy)`, from the points at the
 *  start of the drag. */
export function moveSegment(
  start: PipePoint[],
  i: number,
  dx: number,
  dy: number,
  opts: MoveSegmentOptions = {},
): PipePoint[] {
  const segments = opts.closed ? start.length : start.length - 1;
  if (!Number.isInteger(i) || i < 0 || i >= segments) return start;
  const j = segmentEnd(start.length, i, !!opts.closed);
  const last = start.length - 1;
  const fixed = (k: number) => !!opts.fixed?.(k);
  // The exit corner of a joined end, when this segment starts there.
  const stubA = opts.routed && i === 0 && fixed(0) ? opts.stubs?.[0] : undefined;
  const stubB = opts.routed && j === last && fixed(last) ? opts.stubs?.[1] : undefined;
  // A segment on a joined port is the exit of the port: it stays.
  if (opts.routed && ((i === 0 && fixed(0) && !stubA) || (j === last && fixed(last) && !stubB))) return start;
  const a = stubA ?? start[i];
  const b = stubB ?? start[j];
  if (opts.orthogonal) {
    if (same({ x: 0, y: a.y }, { x: 0, y: b.y })) dx = 0;
    else if (same({ x: a.x, y: 0 }, { x: b.x, y: 0 })) dy = 0;
  }
  if (opts.routed) {
    // The point next to a joined end stays at the end of its exit segment or
    // farther: before it, the router goes out and comes back (a U turn).
    const keepOut = (end: number, q: Point | undefined) => {
      const e = opts.exits?.[end === 0 ? 0 : 1];
      if (!q || !e || !fixed(end)) return;
      const port = start[end];
      const len = Math.hypot(e.x - port.x, e.y - port.y);
      if (len === 0) return;
      const ux = (e.x - port.x) / len, uy = (e.y - port.y) / len;
      if (Math.abs((q.x - port.x) * uy - (q.y - port.y) * ux) > TOLERANCE) return;
      const along = (q.x - port.x) * ux + (q.y - port.y) * uy + dx * ux + dy * uy;
      if (along < len) { dx += ux * (len - along); dy += uy * (len - along); }
    };
    keepOut(0, stubA ?? (i === 1 || j === 1 ? start[1] : undefined));
    keepOut(last, stubB ?? (i === last - 1 || j === last - 1 ? start[last - 1] : undefined));
    dx = Math.round(dx * 1000) / 1000;
    dy = Math.round(dy * 1000) / 1000;
    if (dx === 0 && dy === 0) return start;
  }
  const out = start.map((p, k) =>
    (k === i || k === j) && !fixed(k) ? { ...p, x: p.x + dx, y: p.y + dy } : p,
  );
  // The exit corner moves with the segment and becomes a written point.
  if (stubB) out.splice(last, 0, { x: stubB.x + dx, y: stubB.y + dy });
  if (stubA) out.splice(1, 0, { x: stubA.x + dx, y: stubA.y + dy });
  return out;
}

/** Removes point `i`, if the path keeps at least `min` points. `null` = the
 *  point cannot go (the menu does not offer it). */
export function removePoint(points: PipePoint[], i: number, min: number): PipePoint[] | null {
  if (!Number.isInteger(i) || i < 0 || i >= points.length || points.length - 1 < min) return null;
  return points.filter((_, k) => k !== i);
}

/** The points a routed pipe shows: the path the router draws, without the
 *  short exit segments at the ports (`TRATTO_DI_USCITA`), which the router
 *  adds again by itself. Written back as the pipe points, they give the same
 *  path: every segment between them is already straight, at 90° or at 45°.
 *
 *  This is how the handles of an `orthogonal` pipe sit on the corners one
 *  sees, not only on the declared points (point 4 of phase B2). */
export function visiblePoints(
  routed: Point[],
  joinedStart: boolean,
  joinedEnd: boolean,
  diagonal = false,
): PipePoint[] {
  return splitRoute(routed, joinedStart, joinedEnd, diagonal).points;
}

function splitRoute(
  routed: PipePoint[],
  joinedStart: boolean,
  joinedEnd: boolean,
  diagonal: boolean,
): { points: PipePoint[]; stubs: Stubs } {
  const stubs: Stubs = [undefined, undefined];
  if (routed.length < 2) return { points: routed.map((p) => ({ x: p.x, y: p.y })), stubs };
  const first = routed[0];
  const last = routed[routed.length - 1];
  // The exit segment is on one axis and exactly `TRATTO_DI_USCITA` long.
  const stub = (p: Point, end: Point) => {
    const ax = Math.abs(p.x - end.x), ay = Math.abs(p.y - end.y);
    return Math.min(ax, ay) <= TOLERANCE && Math.abs(Math.max(ax, ay) - TRATTO_DI_USCITA) <= TOLERANCE;
  };
  const out: PipePoint[] = [{ x: first.x, y: first.y }];
  for (let k = 1; k < routed.length - 1; k++) {
    const p = routed[k];
    if (joinedStart && k === 1 && stub(p, first)) { stubs[0] = { x: p.x, y: p.y }; continue; }
    if (joinedEnd && k === routed.length - 2 && stub(p, last)) { stubs[1] = { x: p.x, y: p.y }; continue; }
    out.push({ x: p.x, y: p.y });
  }
  out.push({ x: last.x, y: last.y });
  // A segment the router does not draw by itself (oblique in `orthogonal`,
  // not at 45° in `diagonal`) was a `dritto` segment: it stays one, or the
  // router would draw an elbow there. Next to a left-out exit corner the
  // segment starts at that corner: it is not oblique (defect 7).
  for (let k = 1; k < out.length; k++) {
    const [a, b] = segmentGuide(out, k - 1, stubs);
    const ax = Math.abs(b.x - a.x), ay = Math.abs(b.y - a.y);
    const axis = ax <= TOLERANCE || ay <= TOLERANCE;
    const at45 = Math.abs(ax - ay) <= TOLERANCE;
    if (!axis && !(diagonal && at45)) out[k].dritto = true;
  }
  return { points: out, stubs };
}

/** The editable path of a pipe on the canvas. */
export interface EditablePath {
  /** The points with a handle: `editablePipePoints`. */
  points: PipePoint[];
  /** For each joined end of a routed pipe: the end of its exit segment. */
  exits: Stubs;
  /** The exit corners left out of `points`: a segment next to one starts
   *  there (`segmentGuide`). */
  stubs: Stubs;
}

/** The written intermediate points put back on the route. The router removes
 *  a point on a straight run, so a point written by «+» had no handle and
 *  the next touch lost it (defect 6 of sws-validator). The router passes
 *  through each written point, so each one is on a segment of the route. */
function withWritten(route: PipePoint[], written: PipePoint[]): PipePoint[] {
  const out = route.map((p) => ({ ...p }));
  let from = 0;
  for (const w of written) {
    const at = out.findIndex((p, k) => k >= from && same(p, w));
    if (at >= 0) { from = at; continue; }
    for (let k = from; k + 1 < out.length; k++) {
      const a = out[k], b = out[k + 1];
      const cross = (b.x - a.x) * (w.y - a.y) - (b.y - a.y) * (w.x - a.x);
      const len = Math.hypot(b.x - a.x, b.y - a.y);
      const t = len > 0 ? ((w.x - a.x) * (b.x - a.x) + (w.y - a.y) * (b.y - a.y)) / (len * len) : -1;
      if (len > 0 && Math.abs(cross) / len <= TOLERANCE && t > 0 && t < 1) {
        out.splice(k + 1, 0, { x: w.x, y: w.y });
        from = k + 1;
        break;
      }
    }
  }
  return out;
}

const exitOf = (a: Aggancio | undefined): Point | undefined =>
  a && (a.dx !== 0 || a.dy !== 0)
    ? { x: a.x + a.dx * TRATTO_DI_USCITA, y: a.y + a.dy * TRATTO_DI_USCITA }
    : undefined;

/** The editable path of a pipe: `editablePipePoints`, with the exit segments
 *  of its joined ends for the routed pipes. */
export function editablePipePath(pipe: SynopticObject, objects: SynopticObject[]): EditablePath {
  // `percorsoTubo` places the joined ends — on a port, on a box, or on another
  // pipe (phase B4) — and gives the written points when nothing is joined.
  const route = percorsoTubo(pipe, objects);
  const routing = pipe.routing ?? "straight";
  if ((routing === "orthogonal" || routing === "diagonal") && route.length >= 2) {
    const has = (id: string | undefined) => !!id && objects.some((o) => o.id === id);
    const [da, a] = aggancioCapi(pipe, objects);
    const { points, stubs } = splitRoute(
      withWritten(route, (pipe.points ?? []).slice(1, -1)),
      has(pipe.from_obj_id), has(pipe.to_obj_id), routing === "diagonal",
    );
    return { points, stubs, exits: [exitOf(da), exitOf(a)] };
  }
  // Straight and curved: the written points keep their own fields (`dritto`).
  const written = pipe.points ?? [];
  return {
    points: route.map((p, i) => ({ ...(written[i] ?? {}), x: p.x, y: p.y })),
    exits: [undefined, undefined],
    stubs: [undefined, undefined],
  };
}

/** The points of a pipe one edits on the canvas: the written points with the
 *  joined ends where the ports are and, with `orthogonal` or `diagonal`, the
 *  corners of the routed path (`visiblePoints`) and the written points on
 *  it. A pipe with both ends joined and no written points still has its two
 *  ends. */
export function editablePipePoints(pipe: SynopticObject, objects: SynopticObject[]): PipePoint[] {
  return editablePipePath(pipe, objects).points;
}

/** The index of a point where the route goes back on itself, or -1. */
function backtrack(route: Point[]): number {
  for (let k = 1; k + 1 < route.length; k++) {
    const a = route[k - 1], b = route[k], c = route[k + 1];
    const cross = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
    const dot = (b.x - a.x) * (c.x - b.x) + (b.y - a.y) * (c.y - b.y);
    if (Math.abs(cross) <= TOLERANCE && dot < 0) return k;
  }
  return -1;
}

/** «Remove the point» on a routed pipe: point `i` of the editable `points`
 *  goes, and so does each inner point where the new route goes back on itself.
 *  Without it, the corner under a removed point became a tooth (defect 9 of
 *  sws-validator). `null` = the point cannot go: an end, or the last two. */
export function removeRoutedPoint(
  pipe: SynopticObject,
  objects: SynopticObject[],
  points: PipePoint[],
  i: number,
): PipePoint[] | null {
  if (i <= 0 || i >= points.length - 1) return null;
  const out = removePoint(points, i, 2);
  return out ? dropBacktracks(pipe, objects, out) : null;
}

/** Removes each inner point where the route of `pipe` with `points` goes back
 *  on itself. */
function dropBacktracks(pipe: SynopticObject, objects: SynopticObject[], points: PipePoint[]): PipePoint[] {
  let out = points;
  for (let guard = 0; guard < points.length; guard++) {
    const route = percorsoTubo({ ...pipe, points: out }, objects);
    const k = backtrack(route);
    if (k < 0) break;
    const at = out.findIndex((p, m) => m > 0 && m < out!.length - 1 && same(p, route[k]));
    if (at < 0) break;
    out = out.filter((_, m) => m !== at);
  }
  return out;
}

/** An edit of a pipe: its points, and the fields that change with them. */
export interface PipeEdit { points: PipePoint[]; patch: Partial<SynopticObject> }

const routedPipe = (pipe: SynopticObject) => pipe.routing === "orthogonal" || pipe.routing === "diagonal";

/** The fields that free end `i` (0 or the last) of a pipe: the new end joins
 *  nothing. */
const freeEnd = (first: boolean): Partial<SynopticObject> =>
  first ? { from_obj_id: undefined, from_port: undefined } : { to_obj_id: undefined, to_port: undefined };

/** «Remove the point», and Delete on a point of a pipe (collaudo of the
 *  2.28.0-dev.27, 05-12-2026: «devo poter eliminare il punto anche se è
 *  l'ultimo e il pipe si deve raccordare di conseguenza»).
 *
 *  `i` is an index of the editable points (`editablePipePoints`).
 *  - An end goes: the point before it becomes the end, and joins nothing.
 *  - An inner point goes. On a routed pipe, when the router puts the same
 *    corner back (a corner the router makes by itself, as the last corner
 *    before a free end), the corner before it goes too, or the one after:
 *    then the route really changes.
 *  `null` = the pipe keeps only its two points. */
export function removePipePoint(pipe: SynopticObject, objects: SynopticObject[], i: number): PipeEdit | null {
  const points = editablePipePoints(pipe, objects);
  const last = points.length - 1;
  if (points.length <= 2 || !Number.isInteger(i) || i < 0 || i > last) return null;
  if (i === 0 || i === last) {
    const out = points.filter((_, k) => k !== i);
    return { points: routedPipe(pipe) ? dropBacktracks(pipe, objects, out) : out, patch: freeEnd(i === 0) };
  }
  if (!routedPipe(pipe)) return { points: removePoint(points, i, 2)!, patch: {} };
  let out = removeRoutedPoint(pipe, objects, points, i);
  if (!out) return null;
  const before = percorsoTubo(pipe, objects);
  if (samePoints(percorsoTubo({ ...pipe, points: out }, objects), before)) {
    const more = (i - 1 > 0 ? removeRoutedPoint(pipe, objects, out, i - 1) : null)
      ?? (i < out.length - 1 ? removeRoutedPoint(pipe, objects, out, i) : null);
    if (more) out = more;
  }
  return { points: out, patch: {} };
}

/** The two points of segment `i` become one (Delete on a selected segment,
 *  05-12-2026): they meet halfway. With `keepEnds` (a pipe) an end stays where
 *  it is, so a joined pipe stays joined. On a closed path the last segment
 *  joins the last point to the first. `null` = fewer than `min` points would
 *  stay. */
export function mergeSegment(
  points: PipePoint[], i: number, closed: boolean, min: number, keepEnds = false,
): PipePoint[] | null {
  const last = points.length - 1;
  if (!Number.isInteger(i) || i < 0 || i > (closed ? last : last - 1) || points.length - 1 < min) return null;
  const j = segmentEnd(points.length, i, closed);
  if (keepEnds && !closed && i === 0) return points.filter((_, k) => k !== 1);
  if (keepEnds && !closed && j === last) return points.filter((_, k) => k !== i);
  const a = points[i], b = points[j];
  const mid = { ...a, x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
  return points.flatMap((p, k) => (k === j ? [] : k === i ? [mid] : [p]));
}

/** Delete on a selected segment of a pipe: `mergeSegment` on its editable
 *  points, and the route made clean again. */
export function mergePipeSegment(pipe: SynopticObject, objects: SynopticObject[], i: number): PipeEdit | null {
  const out = mergeSegment(editablePipePoints(pipe, objects), i, false, 2, true);
  if (!out) return null;
  return { points: routedPipe(pipe) ? dropBacktracks(pipe, objects, out) : out, patch: {} };
}

/** True when two point lists are the same, within half a pixel. */
export function samePoints(a: Point[], b: Point[]): boolean {
  return a.length === b.length && a.every((p, i) => same(p, b[i]));
}

/** The drag of the end segment of a branch (04-12-2026, collaudo of the
 *  2.28.0-dev.25): the joint slides along the pipe it joins, and the segment
 *  goes with it. Before, the segment from an `at:<t>` joint did not move, and a
 *  «+» only cut it in pieces that did not move either.
 *
 *  `i` is the first segment with a `from_port` of `at:<t>`, or the last one with
 *  a `to_port` of `at:<t>`. `start` are the editable points at the start of the
 *  drag. `null` when the segment is not such a segment, or the host pipe is not
 *  among `objects`: the caller moves it as any other segment. */
export function slideBranchSegment(
  pipe: SynopticObject,
  objects: SynopticObject[],
  start: PipePoint[],
  i: number,
  dx: number,
  dy: number,
): { points: PipePoint[]; patch: Partial<SynopticObject> } | null {
  const last = start.length - 1;
  if (last < 1) return null;
  const side = i === 0 && frazioneLungo(pipe.from_port) !== undefined ? "from"
    : i === last - 1 && frazioneLungo(pipe.to_port) !== undefined ? "to" : null;
  if (!side) return null;
  const hostId = side === "from" ? pipe.from_obj_id : pipe.to_obj_id;
  const host = objects.find((o) => o.id === hostId && o.type === "pipe");
  if (!host) return null;
  const route = percorsoTubo(host, objects);
  if (route.length < 2) return null;
  const [k, other] = side === "from" ? [0, 1] : [last, last - 1];
  const joint = start[k];
  const near = piuVicinoSulPercorso(route, { x: joint.x + dx, y: joint.y + dy });
  const placed = aggancioLungo(route, near.t);
  const mx = placed.x - joint.x, my = placed.y - joint.y;
  // The other end of the segment goes with the joint, if it is not joined itself.
  const otherFixed = (side === "from" ? other === last && !!pipe.to_obj_id : other === 0 && !!pipe.from_obj_id);
  const points = start.map((p, n) => {
    if (n === k) return { ...p, x: placed.x, y: placed.y };
    if (n === other && !otherFixed) return { ...p, x: p.x + mx, y: p.y + my };
    return p;
  });
  const port = portaLungo(near.t);
  return { points, patch: side === "from" ? { from_port: port } : { to_port: port } };
}
