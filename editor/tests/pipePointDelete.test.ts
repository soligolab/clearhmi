/** «Remove the point» and Delete on a pipe (collaudo of the 2.28.0-dev.27,
 *  05-12-2026): an end can go too, the last corner of a routed pipe really
 *  goes, and Delete on a segment joins its two points. */
import { describe, it, expect, beforeAll } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { act } from "@testing-library/react";
import { impostaLibreriaPerTest } from "../src/symbols/lib/libreria";
import { percorsoTubo } from "../src/canvas/tubazioni";
import { editablePipePoints, mergePipeSegment, mergeSegment, removePipePoint } from "../src/canvas/pathEditing";
import { cancellaWaypointScelto, deleteChosenSegment } from "../src/editor/EditorShell";
import { useAppStore } from "../src/store";
import type { ManifestLib } from "../src/symbols/lib/manifest";
import type { SynopticObject } from "../src/types";

const manifesto = JSON.parse(readFileSync(resolve(__dirname, "../public/symbols/lib/manifest.json"), "utf8")) as ManifestLib;
beforeAll(() => act(() => impostaLibreriaPerTest(manifesto)));

const o = (x: Partial<SynopticObject>) => x as SynopticObject;
const xy = (ps: { x: number; y: number }[]) => ps.map((p) => [p.x, p.y]);
const noBacktrack = (r: { x: number; y: number }[]) => r.every((b, k) => {
  if (k === 0 || k === r.length - 1) return true;
  const a = r[k - 1], c = r[k + 1];
  const cross = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
  const dot = (b.x - a.x) * (c.x - b.x) + (b.y - a.y) * (c.y - b.y);
  return !(Math.abs(cross) <= 0.5 && dot < 0);
});

/** The pipe of the collaudo: left from the television, down, right, free ends. */
const tv = o({ id: "tv", type: "pipe", routing: "orthogonal",
  points: [{ x: 150, y: 63 }, { x: 30, y: 63 }, { x: 30, y: 187 }, { x: 85, y: 187 }] });
const pump = o({ id: "pump", type: "symbol", x: 520, y: 650, width: 80, height: 80, symbol_id: "lib:process/centrifugal-pump" });
const pumpOut = o({ id: "pump_out", type: "pipe", routing: "orthogonal", from_obj_id: "pump", from_port: "n-top",
  points: [{ x: 570, y: 650 }, { x: 570, y: 580 }, { x: 860, y: 580 }] });
const straight = o({ id: "straight", type: "pipe",
  points: [{ x: 0, y: 0 }, { x: 50, y: 0 }, { x: 50, y: 50 }, { x: 100, y: 50 }] });
const objs = [tv, pump, pumpOut, straight];

describe("removePipePoint", () => {
  it("the last corner of a routed pipe goes, and the route changes", () => {
    const pts = editablePipePoints(tv, objs);
    const i = pts.findIndex((p) => p.x === 30 && p.y === 187);
    const edit = removePipePoint(tv, objs, i)!;
    const route = percorsoTubo({ ...tv, points: edit.points }, objs);
    expect(xy(route)).not.toEqual(xy(percorsoTubo(tv, objs)));
    expect(noBacktrack(route)).toBe(true);
    // The ends stay where they are.
    expect(xy([route[0], route[route.length - 1]])).toEqual([[150, 63], [85, 187]]);
    expect(route.some((p) => p.x === 30 && p.y === 187)).toBe(false);
  });

  it("an end goes: the point before it becomes the end", () => {
    const pts = editablePipePoints(tv, objs);
    const edit = removePipePoint(tv, objs, pts.length - 1)!;
    expect(xy(edit.points)[edit.points.length - 1]).toEqual([30, 187]);
    expect(edit.patch).toEqual({ to_obj_id: undefined, to_port: undefined });
  });

  it("a joined end goes: the pipe comes off the port", () => {
    const edit = removePipePoint(pumpOut, objs, 0)!;
    expect(edit.patch).toEqual({ from_obj_id: undefined, from_port: undefined });
    expect(edit.points.length).toBe(editablePipePoints(pumpOut, objs).length - 1);
  });

  it("a straight pipe: the point goes and nothing else", () => {
    expect(xy(removePipePoint(straight, objs, 2)!.points)).toEqual([[0, 0], [50, 0], [100, 50]]);
  });

  it("a pipe of two points keeps them", () => {
    const two = o({ id: "two", type: "pipe", points: [{ x: 0, y: 0 }, { x: 10, y: 0 }] });
    expect(removePipePoint(two, [two], 0)).toBeNull();
    expect(removePipePoint(two, [two], 1)).toBeNull();
  });
});

describe("mergeSegment", () => {
  const pts = [{ x: 0, y: 0 }, { x: 40, y: 0 }, { x: 40, y: 40 }, { x: 80, y: 40 }];

  it("two inner points meet halfway", () => {
    expect(xy(mergeSegment(pts, 1, false, 2)!)).toEqual([[0, 0], [40, 20], [80, 40]]);
  });

  it("on a pipe an end stays where it is", () => {
    expect(xy(mergeSegment(pts, 0, false, 2, true)!)).toEqual([[0, 0], [40, 40], [80, 40]]);
    expect(xy(mergeSegment(pts, 2, false, 2, true)!)).toEqual([[0, 0], [40, 0], [80, 40]]);
  });

  it("on a polyline the end segment meets halfway too", () => {
    expect(xy(mergeSegment(pts, 0, false, 2)!)).toEqual([[20, 0], [40, 40], [80, 40]]);
  });

  it("a closed path: the last segment joins the last point and the first", () => {
    expect(xy(mergeSegment(pts, 3, true, 2)!)).toEqual([[40, 0], [40, 40], [40, 20]]);
  });

  it("fewer than the least points: nothing", () => {
    expect(mergeSegment([{ x: 0, y: 0 }, { x: 1, y: 1 }], 0, false, 2)).toBeNull();
  });

  it("a routed pipe: the route stays clean", () => {
    const edit = mergePipeSegment(tv, objs, 1)!;
    expect(noBacktrack(percorsoTubo({ ...tv, points: edit.points }, objs))).toBe(true);
    expect(edit.points.length).toBeLessThan(editablePipePoints(tv, objs).length);
  });
});

describe("Delete on the canvas — what happens to the store", () => {
  const prepare = () => act(() => useAppStore.setState({
    pages: [{ id: "p1", name: "P", objects: [tv] }],
    currentPageId: "p1",
    selectedObjectId: "tv",
    selectedObjectIds: ["tv"],
    waypointScelto: null,
    segmentoScelto: null,
    faceplates: [],
    past: [], future: [],
  } as never));
  const points = () => xy(useAppStore.getState().pages[0].objects[0].points ?? []);

  it("a chosen point of a pipe goes, and the choice ends", () => {
    prepare();
    act(() => useAppStore.getState().setWaypointScelto({ objectId: "tv", index: 3 }));
    expect(cancellaWaypointScelto()).toBe(true);
    expect(points()[points().length - 1]).toEqual([30, 187]);
    expect(useAppStore.getState().waypointScelto).toBeNull();
  });

  it("a chosen segment joins its two points", () => {
    prepare();
    act(() => useAppStore.getState().setSegmentoScelto({ objectId: "tv", index: 1, punto: { x: 30, y: 120 } }));
    expect(deleteChosenSegment()).toBe(true);
    expect(points().length).toBeLessThan(4);
    expect(useAppStore.getState().segmentoScelto).toBeNull();
  });

  it("with no segment chosen, Delete is for the objects", () => {
    prepare();
    expect(deleteChosenSegment()).toBe(false);
    expect(points()).toEqual(xy(tv.points!));
  });
});
