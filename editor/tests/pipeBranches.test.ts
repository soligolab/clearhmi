// Phase B4 (02-12-2026): a branch — an end of a pipe on another pipe.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import {
  aggancioLungo, bersaglioSuTubo, dipendeDa, frazioneLungo, percorsoTubo, portaLungo,
} from "@/canvas/tubazioni";
import { estremitaInnesto, stileTubo } from "@/canvas/stiliTubo";
import type { SynopticObject } from "@/types";

const fx = JSON.parse(readFileSync(resolve(__dirname, "../../tests/fixtures/pipe-branches.json"), "utf8")) as {
  cases: { name: string; percorso: [number, number][]; t: number; verso?: [number, number]; expect: number[] }[];
};

describe("aggancioLungo: the shared cases with hmi-core", () => {
  for (const c of fx.cases) {
    it(c.name, () => {
      const a = aggancioLungo(c.percorso.map(([x, y]) => ({ x, y })), c.t, c.verso && { x: c.verso[0], y: c.verso[1] });
      expect([a.x, a.y, a.dx, a.dy]).toEqual(c.expect);
    });
  }
});

const main = { id: "main", type: "pipe", x: 0, y: 0, points: [{ x: 0, y: 0 }, { x: 200, y: 0 }] } as SynopticObject;
const branch = {
  id: "br", type: "pipe", x: 0, y: 0, from_obj_id: "main", from_port: "at:0.25",
  points: [{ x: 0, y: 0 }, { x: 50, y: 100 }],
} as SynopticObject;

describe("a branch", () => {
  it("starts on the main pipe and follows it when it moves", () => {
    expect(percorsoTubo(branch, [main, branch])[0]).toEqual({ x: 50, y: 0 });
    const moved = { ...main, points: [{ x: 0, y: 40 }, { x: 200, y: 40 }] };
    expect(percorsoTubo(branch, [moved, branch])[0]).toEqual({ x: 50, y: 40 });
  });
  it("orthogonal: leaves the main pipe perpendicular, towards the branch", () => {
    const o = { ...branch, routing: "orthogonal", points: [{ x: 0, y: 0 }, { x: 120, y: 100 }] } as SynopticObject;
    const route = percorsoTubo(o, [main, o]);
    expect(route[0]).toEqual({ x: 50, y: 0 });
    expect(route[1].x).toBe(50); // the first segment goes down
  });
  it("a cycle stops at the depth limit instead of looping", () => {
    const a = { ...main, id: "a", from_obj_id: "b", from_port: "at:0.5" } as SynopticObject;
    const b = { ...main, id: "b", from_obj_id: "a", from_port: "at:0.5" } as SynopticObject;
    expect(percorsoTubo(a, [a, b]).length).toBe(2);
    expect(dipendeDa("b", "a", [a, b])).toBe(true);
  });
  it("the magnet offers the nearest point of another pipe, not the pipes that depend on it", () => {
    const b = bersaglioSuTubo([main, branch], "x", { x: 100, y: 4 }, 8);
    expect(b).toMatchObject({ objId: "main", porta: "at:0.5", x: 100, y: 0 });
    // `br` hangs on `main`: joining an end of `main` to `br` would be a cycle.
    expect(bersaglioSuTubo([main, branch], "main", { x: 50, y: 50 }, 80)).toBeNull();
  });
  it("the port reads and writes the fraction", () => {
    expect(frazioneLungo("at:0.42")).toBe(0.42);
    expect(frazioneLungo("at:7")).toBe(1);
    expect(frazioneLungo("right")).toBeUndefined();
    expect(portaLungo(0.12345)).toBe("at:0.123");
  });
  it("the end piece at the junction follows the style; nothing for a cable", () => {
    expect(estremitaInnesto(stileTubo("metallo")!, undefined)).toBe("flange");
    expect(estremitaInnesto(stileTubo("cavo")!, "auto")).toBe("none");
    expect(estremitaInnesto(stileTubo("cavo")!, "arrow")).toBe("arrow");
  });
});
