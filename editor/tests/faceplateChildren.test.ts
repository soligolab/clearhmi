// Phase B4 point 4 (02-12-2026): a pipe on the page joins a child of a
// faceplate instance. Cases shared with the LVGL viewer.
import { describe, expect, it } from "vitest";
import fixture from "../../tests/fixtures/pipe-faceplate-child.json";
import { childrenOnPage, splitChildRef, withFaceplateChildren } from "@/canvas/faceplateChildren";
import { bersaglioSuTubo, bersagli, diametriCapi, percorsoTubo } from "@/canvas/tubazioni";
import type { FaceplateDef, SynopticObject } from "@/types";

const faceplates = [fixture.faceplate as unknown as FaceplateDef];

describe("the child of a faceplate as an anchor", () => {
  for (const c of fixture.cases) {
    it(c.name, () => {
      const objects = [c.instance, c.branch] as unknown as SynopticObject[];
      const anchors = withFaceplateChildren(objects, faceplates);
      const start = percorsoTubo(c.branch as unknown as SynopticObject, anchors)[0];
      expect(start.x).toBeCloseTo(c.start[0], 6);
      expect(start.y).toBeCloseTo(c.start[1], 6);
    });
  }

  it("splits the id", () => {
    expect(splitChildRef("fp1/cable")).toEqual({ instance: "fp1", child: "cable" });
    expect(splitChildRef("pump")).toBeUndefined();
    expect(splitChildRef("/x")).toBeUndefined();
  });

  it("the branch takes the true diameter of the child pipe", () => {
    const c = fixture.cases[0];
    const anchors = withFaceplateChildren([c.instance, c.branch] as unknown as SynopticObject[], faceplates);
    expect(diametriCapi(c.branch as unknown as SynopticObject, anchors)[0]).toBeCloseTo(8, 6);
  });

  it("nothing to pay when no pipe joins a child", () => {
    const objects = [fixture.cases[0].instance] as unknown as SynopticObject[];
    expect(withFaceplateChildren(objects, faceplates)).toBe(objects);
    expect(withFaceplateChildren(objects, faceplates, true).map((o) => o.id)).toEqual(["fp1", "fp1/cable", "fp1/riser"]);
  });

  it("the magnet finds a child pipe, and a child offers no box sides", () => {
    const inst = fixture.cases[0].instance as unknown as SynopticObject;
    const all = withFaceplateChildren([inst], faceplates, true);
    const b = bersaglioSuTubo(all, "br", { x: 120, y: 153 }, 8);
    expect(b?.objId).toBe("fp1/cable");
    expect(bersagli(all, "br").some((x) => x.objId.includes("/"))).toBe(false);
    expect(childrenOnPage(inst, [])).toEqual([]);
  });
});
