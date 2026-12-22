// Phase B2 (02-12-2026): the three operations on a path — insert a point in
// the middle of a segment, move a segment, remove a point — and the visible
// corners of a routed pipe.
import { describe, expect, it } from "vitest";
import {
  editablePipePoints, insertMidpoint, moveSegment, removePoint, samePoints, segmentMidpoint, visiblePoints,
} from "@/canvas/pathEditing";
import { instrada } from "@/canvas/tubazioni";

const L = [{ x: 0, y: 0 }, { x: 100, y: 0 }, { x: 100, y: 50 }];

describe("insertMidpoint", () => {
  it("puts the new point in the middle of the segment", () => {
    expect(insertMidpoint(L, 0)).toEqual([{ x: 0, y: 0 }, { x: 50, y: 0 }, { x: 100, y: 0 }, { x: 100, y: 50 }]);
    expect(segmentMidpoint(L, 1)).toEqual({ x: 100, y: 25 });
  });
  it("on a closed path the closing segment adds the point at the end", () => {
    expect(insertMidpoint(L, 2, true).at(-1)).toEqual({ x: 50, y: 25 });
  });
  it("an index out of range changes nothing", () => {
    expect(insertMidpoint(L, 2)).toBe(L);
    expect(insertMidpoint(L, -1)).toBe(L);
  });
});

describe("moveSegment", () => {
  it("moves the two points together", () => {
    expect(moveSegment(L, 1, 10, 5)).toEqual([{ x: 0, y: 0 }, { x: 110, y: 5 }, { x: 110, y: 55 }]);
  });
  it("orthogonal: a horizontal segment moves only up or down, a vertical one only sideways", () => {
    expect(moveSegment(L, 0, 10, 5, { orthogonal: true })).toEqual([{ x: 0, y: 5 }, { x: 100, y: 5 }, { x: 100, y: 50 }]);
    expect(moveSegment(L, 1, 10, 5, { orthogonal: true })).toEqual([{ x: 0, y: 0 }, { x: 110, y: 0 }, { x: 110, y: 50 }]);
  });
  it("a fixed point (a joined pipe end) does not move", () => {
    expect(moveSegment(L, 0, 0, 5, { fixed: (k) => k === 0 })).toEqual([{ x: 0, y: 0 }, { x: 100, y: 5 }, { x: 100, y: 50 }]);
  });
  it("keeps the other fields of a point (dritto)", () => {
    const p = [{ x: 0, y: 0 }, { x: 10, y: 10, dritto: true }];
    expect(moveSegment(p, 0, 1, 1)[1]).toEqual({ x: 11, y: 11, dritto: true });
  });
});

describe("removePoint", () => {
  it("removes the point while the path keeps the minimum", () => {
    expect(removePoint(L, 1, 2)).toEqual([{ x: 0, y: 0 }, { x: 100, y: 50 }]);
    expect(removePoint(L.slice(0, 2), 0, 2)).toBeNull();
    expect(removePoint(L, 5, 0)).toBeNull();
  });
});

describe("visiblePoints of a routed pipe", () => {
  it("are the corners one sees, and routed again they give the same path", () => {
    const routed = instrada({ punto: { x: 0, y: 0 } }, { punto: { x: 100, y: 60 } }, [], false);
    const v = visiblePoints(routed, false, false);
    expect(v.length).toBe(3); // one elbow
    const again = instrada({ punto: v[0] }, { punto: v[v.length - 1] }, v.slice(1, -1), false);
    expect(samePoints(again, routed)).toBe(true);
  });
  it("leave out the short exit segment at a joined port: the router adds it", () => {
    // Out of the port downwards, then a turn: the exit segment (0,0)→(0,16) shows.
    const from = { punto: { x: 0, y: 0 }, dir: [0, 1] as [number, number] };
    const routed = instrada(from, { punto: { x: 100, y: 10 } }, [], false);
    expect(routed).toContainEqual({ x: 0, y: 16 });
    const v = visiblePoints(routed, true, false);
    expect(v).not.toContainEqual({ x: 0, y: 16 });
    const again = instrada({ ...from, punto: v[0] }, { punto: v[v.length - 1] }, v.slice(1, -1), false);
    expect(samePoints(again, routed)).toBe(true);
  });
  it("keep a straight (dritto) oblique segment straight", () => {
    const routed = instrada({ punto: { x: 0, y: 0 } }, { punto: { x: 100, y: 60 }, dritto: true }, [], false);
    const v = visiblePoints(routed, false, false);
    expect(v.at(-1)?.dritto).toBe(true);
    const again = instrada({ punto: v[0] }, { punto: v[v.length - 1], dritto: true }, v.slice(1, -1), false);
    expect(samePoints(again, routed)).toBe(true);
  });
});

describe("editablePipePoints", () => {
  it("straight: the written points", () => {
    const pipe = { id: "p", type: "pipe", x: 0, y: 0, points: L } as never;
    expect(editablePipePoints(pipe, [])).toEqual(L);
  });
  it("orthogonal: the corners of the routed path", () => {
    const pipe = { id: "p", type: "pipe", x: 0, y: 0, routing: "orthogonal",
      points: [{ x: 0, y: 0 }, { x: 100, y: 60 }] } as never;
    expect(editablePipePoints(pipe, []).length).toBe(3);
  });
});
