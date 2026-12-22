/** Editing a routed pipe on the canvas: the defects 6-10 of the sws-validator
 *  README, page v_p2 (02-12-2026). The objects are those of the page, with
 *  the real library ports. */
import { describe, it, expect, beforeAll } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { act } from "@testing-library/react";
import { impostaLibreriaPerTest } from "../src/symbols/lib/libreria";
import { percorsoTubo } from "../src/canvas/tubazioni";
import {
  editablePipePath, editablePipePoints, insertMidpoint, moveSegment, removeRoutedPoint, samePoints, segmentGuide,
} from "../src/canvas/pathEditing";
import type { ManifestLib } from "../src/symbols/lib/manifest";
import type { PipePoint, SynopticObject } from "../src/types";

const manifesto = JSON.parse(readFileSync(resolve(__dirname, "../public/symbols/lib/manifest.json"), "utf8")) as ManifestLib;
const o = (x: Partial<SynopticObject>) => x as SynopticObject;
const xy = (ps: { x: number; y: number }[]) => ps.map((p) => [p.x, p.y]);

const valve = o({ id: "o_valve", type: "symbol", x: 300, y: 620, width: 60, height: 70, symbol_id: "lib:process/ball-valve" });
const pump = o({ id: "o_pump", type: "symbol", x: 520, y: 650, width: 80, height: 80, symbol_id: "lib:process/centrifugal-pump" });
const ortho = o({ id: "o_ortho", type: "pipe", routing: "orthogonal",
  points: [{ x: 355, y: 175 }, { x: 480, y: 290 }, { x: 610, y: 175 }] });
const diag = o({ id: "o_diag", type: "pipe", routing: "diagonal",
  points: [{ x: 670, y: 290 }, { x: 820, y: 180 }, { x: 925, y: 250 }] });
const dritto = o({ id: "o_dritto", type: "pipe", routing: "orthogonal",
  points: [{ x: 40, y: 500 }, { x: 110, y: 500 }, { x: 200, y: 385, dritto: true }, { x: 295, y: 385 }] });
const valvePump = o({ id: "o_valve_pump", type: "pipe", routing: "orthogonal",
  from_obj_id: "o_valve", from_port: "n-right", to_obj_id: "o_pump", to_port: "n-left" });
const pumpOut = o({ id: "o_pump_out", type: "pipe", routing: "orthogonal", from_obj_id: "o_pump", from_port: "n-top",
  points: [{ x: 570, y: 650 }, { x: 860, y: 610 }] });
const objs = [valve, pump, ortho, diag, dritto, valvePump, pumpOut];

/** The canvas drag of segment `i`, with the options the overlay gives. */
const drag = (pipe: SynopticObject, i: number, dx: number, dy: number) => {
  const path = editablePipePath(pipe, objs);
  const last = path.points.length - 1;
  return moveSegment(path.points, i, dx, dy, {
    orthogonal: pipe.routing === "orthogonal", routed: true, exits: path.exits, stubs: path.stubs,
    fixed: (k) => (k === 0 && !!pipe.from_obj_id) || (k === last && !!pipe.to_obj_id),
  });
};
/** The route has no point where it goes back on itself. */
const noBacktrack = (r: { x: number; y: number }[]) => r.every((b, k) => {
  if (k === 0 || k === r.length - 1) return true;
  const a = r[k - 1], c = r[k + 1];
  const cross = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
  const dot = (b.x - a.x) * (c.x - b.x) + (b.y - a.y) * (c.y - b.y);
  return !(cross === 0 && dot < 0);
});

beforeAll(() => { act(() => impostaLibreriaPerTest(manifesto)); });

describe("defect 6: the «+» on an orthogonal or diagonal pipe gives a handle", () => {
  for (const pipe of [ortho, diag]) {
    it(pipe.id, () => {
      const before = editablePipePoints(pipe, objs);
      const written = insertMidpoint(before, 0);
      const after = editablePipePoints({ ...pipe, points: written }, objs);
      expect(after.length).toBe(before.length + 1);
      expect(after).toContainEqual(expect.objectContaining(written[1]));
      // The first touch of a handle writes nothing new: the point stays.
      expect(samePoints(written, after)).toBe(true);
      // The drawing does not change.
      expect(xy(percorsoTubo({ ...pipe, points: written }, objs))).toEqual(xy(percorsoTubo(pipe, objs)));
    });
  }
});

describe("defect 7: the exit segment of a port", () => {
  it("leaves no oblique dritto segment, and the grab line starts at the exit corner", () => {
    const path = editablePipePath(valvePump, objs);
    expect(xy(path.points)).toEqual([[360, 670], [504, 670], [520, 700]]);
    expect(path.points.some((p) => p.dritto)).toBe(false);
    expect(path.stubs[1]).toEqual({ x: 504, y: 700 });
    expect(xy(segmentGuide(path.points, 1, path.stubs))).toEqual([[504, 670], [504, 700]]);
  });

  it("a drag to the left moves the vertical segment, which stays vertical", () => {
    const moved = drag(valvePump, 1, -10, 7);
    expect(xy(moved)).toEqual([[360, 670], [494, 670], [494, 700], [520, 700]]);
    const route = percorsoTubo({ ...valvePump, points: moved }, objs);
    expect(xy(route)).toEqual([[360, 670], [494, 670], [494, 700], [520, 700]]);
  });

  it("a drag to the right stops at the exit corner: no U turn on the port", () => {
    const start = editablePipePoints(valvePump, objs);
    expect(drag(valvePump, 1, 10, 0)).toEqual(start);
  });
});

describe("defect 8: the «+» on a dritto segment", () => {
  it("the new point is dritto too, and the segment stays straight", () => {
    const pts = editablePipePoints(dritto, objs);
    const written = insertMidpoint(pts, 1);
    expect(written[2]).toEqual({ x: 155, y: 442.5, dritto: true });
    // No L elbow: the drawing is the one before the «+».
    expect(xy(percorsoTubo({ ...dritto, points: written }, objs)))
      .toEqual([[40, 500], [110, 500], [200, 385], [295, 385]]);
    // And the new point keeps its handle.
    expect(editablePipePoints({ ...dritto, points: written }, objs)).toContainEqual({ x: 155, y: 442.5, dritto: true });
  });
});

describe("defect 9: «Remove the point» on a routed pipe", () => {
  it("the written point at the bottom: the pipe does not go back on itself", () => {
    const pts = editablePipePoints(ortho, objs);
    const i = pts.findIndex((p) => p.x === 480 && p.y === 290);
    const out = removeRoutedPoint(ortho, objs, pts, i)!;
    const route = percorsoTubo({ ...ortho, points: out }, objs);
    expect(noBacktrack(route)).toBe(true);
    expect(xy(route)).toEqual([[355, 175], [610, 175]]);
  });

  it("an elbow of the router: the drawing stays the same", () => {
    const pts = editablePipePoints(ortho, objs);
    const out = removeRoutedPoint(ortho, objs, pts, 1)!;
    expect(xy(percorsoTubo({ ...ortho, points: out }, objs))).toEqual(xy(percorsoTubo(ortho, objs)));
  });

  it("the ends cannot go", () => {
    const pts = editablePipePoints(ortho, objs);
    expect(removeRoutedPoint(ortho, objs, pts, 0)).toBeNull();
  });
});

describe("defect 10: no U turn and no tooth at a joined end", () => {
  it("the horizontal segment stops at the end of the exit segment", () => {
    const moved = drag(pumpOut, 1, 0, 40);
    expect(xy(moved)).toEqual([[570, 650], [570, 634], [860, 634]]);
    expect(noBacktrack(percorsoTubo({ ...pumpOut, points: moved }, objs))).toBe(true);
  });

  it("up, the segment moves freely", () => {
    expect(xy(drag(pumpOut, 1, 0, -30))).toEqual([[570, 650], [570, 580], [860, 580]]);
  });

  it("the segment on the port does not move sideways", () => {
    const start: PipePoint[] = editablePipePoints(pumpOut, objs);
    expect(drag(pumpOut, 0, -20, 0)).toEqual(start);
  });
});
