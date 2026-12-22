import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import {
  EMPTY_MARKERS, addMarker, choosePair, clearMarkers, limitMarkers, maxMarkers, measureRange, removeMarker,
  type MarkerState,
} from "@/canvas/trendMarkers";

// The same cases will run on the panel (phase T5): the markers keep the same
// numbers, the same pair and the same interval on the two engines.
type Op =
  | { op: "add"; ts: number }
  | { op: "remove"; n: number }
  | { op: "clear" }
  | { op: "choose"; side: "from" | "to"; n: number }
  | { op: "limit"; max: number };

const fx = JSON.parse(readFileSync(resolve(__dirname, "../../tests/fixtures/trend-markers.json"), "utf8")) as {
  max_markers: { value: number | null; max: number }[];
  cases: {
    name: string;
    max: number;
    ops: Op[];
    markers: [number, number][];
    next: number;
    from: number | null;
    to: number | null;
    range: [number, number] | null;
  }[];
};

function run(max: number, ops: Op[]): MarkerState {
  let s = EMPTY_MARKERS;
  for (const o of ops) {
    switch (o.op) {
      case "add": s = addMarker(s, o.ts, max); break;
      case "remove": s = removeMarker(s, o.n); break;
      case "clear": s = clearMarkers(); break;
      case "choose": s = choosePair(s, o.side, o.n); break;
      case "limit": s = limitMarkers(s, o.max); break;
    }
  }
  return s;
}

describe("trend markers — the cases of the fixture", () => {
  it("the maximum number of markers", () => {
    for (const k of fx.max_markers) {
      expect(maxMarkers(k.value), String(k.value)).toBe(k.max);
    }
  });

  for (const k of fx.cases) {
    it(k.name, () => {
      const s = run(k.max, k.ops);
      expect(s.markers.map((m) => [m.n, m.ts])).toEqual(k.markers);
      expect(s.next).toBe(k.next);
      expect(s.from).toBe(k.from);
      expect(s.to).toBe(k.to);
      const r = measureRange(s);
      expect(r ? [r.fromMs, r.toMs] : null).toEqual(k.range);
    });
  }

  it("the range names the earlier marker first", () => {
    const s = run(3, [{ op: "add", ts: 5000 }, { op: "add", ts: 1000 }]);
    const r = measureRange(s);
    expect(r?.first.n).toBe(2);
    expect(r?.second.n).toBe(1);
  });
});
