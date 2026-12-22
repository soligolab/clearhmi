// The end segment of a branch slides its joint along the host pipe
// (04-12-2026, collaudo of the 2.28.0-dev.25: the first segment of a branch
// did not move, and the «+» only cut it in pieces that did not move either).
import { describe, expect, it } from "vitest";
import { editablePipePath, slideBranchSegment } from "../src/canvas/pathEditing";
import { percorsoTubo } from "../src/canvas/tubazioni";
import type { SynopticObject } from "../src/types";

const o = (x: Partial<SynopticObject>) => x as SynopticObject;
const host = o({ id: "h", type: "pipe", routing: "orthogonal", stroke_width: 10, points: [{ x: 0, y: 40 }, { x: 400, y: 40 }] });
const branch = o({ id: "b", type: "pipe", routing: "orthogonal", from_obj_id: "h", from_port: "at:0.75",
  points: [{ x: 300, y: 40 }, { x: 300, y: 360 }, { x: 200, y: 360 }, { x: 200, y: 220 }] });
const objs = [host, branch];
const xy = (ps: { x: number; y: number }[]) => ps.map((p) => [Math.round(p.x), Math.round(p.y)]);

describe("slideBranchSegment", () => {
  it("dragging the first segment sideways slides the joint along the host", () => {
    const start = editablePipePath(branch, objs).points;
    const r = slideBranchSegment(branch, objs, start, 0, -100, 7)!;
    expect(r.patch).toEqual({ from_port: "at:0.5" });
    expect(xy(r.points)).toEqual([[200, 40], [200, 360], [200, 360], [200, 220]]);
    // The route follows: the joint is on the host at 50 %.
    expect(xy(percorsoTubo({ ...branch, points: r.points, ...r.patch }, objs))[0]).toEqual([200, 40]);
  });

  it("the joint stays on the host, at its ends at most", () => {
    const start = editablePipePath(branch, objs).points;
    expect(slideBranchSegment(branch, objs, start, 0, 500, 0)!.patch).toEqual({ from_port: "at:1" });
  });

  it("the last segment of a pipe that ends on a pipe slides its end", () => {
    const ends = o({ id: "e", type: "pipe", routing: "orthogonal", to_obj_id: "h", to_port: "at:0.25",
      points: [{ x: 20, y: 200 }, { x: 100, y: 200 }, { x: 100, y: 40 }] });
    const start = editablePipePath(ends, [host, ends]).points;
    const r = slideBranchSegment(ends, [host, ends], start, start.length - 2, 40, 0)!;
    expect(r.patch).toEqual({ to_port: "at:0.35" });
    expect(xy(r.points).slice(-2)).toEqual([[140, 200], [140, 40]]);
  });

  it("any other segment, or a joint on a symbol, is not a slide", () => {
    const start = editablePipePath(branch, objs).points;
    expect(slideBranchSegment(branch, objs, start, 1, 0, 30)).toBeNull();
    const onSymbol = o({ ...branch, from_obj_id: "s", from_port: "n-right" });
    expect(slideBranchSegment(onSymbol, objs, start, 0, -100, 0)).toBeNull();
    // The host is not on the page: the segment moves as before.
    expect(slideBranchSegment(branch, [branch], start, 0, -100, 0)).toBeNull();
  });
});
