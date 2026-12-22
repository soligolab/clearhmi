import { describe, expect, it } from "vitest";
import fixture from "../../tests/fixtures/object-styles.json";
import tables from "../src/objectStyles.json";
import { OBJECT_STYLE_NAMES, applyObjectStyle, darkPage, governedFields, styleFields, surfaceTones } from "../src/objectStyle";
import type { SynopticObject } from "../src/types";

const dropNulls = (o: unknown) => JSON.parse(JSON.stringify(o, (_k, v) => (v === null ? undefined : v)));

describe("the project object style", () => {
  it("reads the tone of the page as the fixture says", () => {
    for (const c of fixture.tone) expect(darkPage(c.background), String(c.background)).toBe(c.dark);
  });

  it("gives the objects of the fixture, as the Rust twin", () => {
    for (const c of fixture.cases as { name: string; style?: string; background: string; object: unknown; expected: unknown }[]) {
      const out = applyObjectStyle(c.object as SynopticObject, c.style, darkPage(c.background));
      expect(dropNulls(out), c.name).toEqual(c.expected);
    }
  });

  it("takes the tone of a clock from the surface under it, as the Rust twin", () => {
    for (const c of fixture.surface as { name: string; style?: string; background: string; objects: unknown[]; expected: Record<string, string | null> }[]) {
      const objects = c.objects as SynopticObject[];
      const page = darkPage(c.background);
      const tones = surfaceTones(objects, c.style, page);
      for (const [id, bg] of Object.entries(c.expected)) {
        const o = objects.find((x) => x.id === id)!;
        const out = applyObjectStyle(o, c.style, tones.get(id) ?? page);
        expect(out.bg_color ?? null, `${c.name}: ${id}`).toBe(bg);
      }
    }
  });

  it("returns the same reference when the style has nothing to add", () => {
    const led = { type: "led", id: "a", on_color: "#111111", off_color: "#222222" } as unknown as SynopticObject;
    expect(styleFields(led, "isa101", true)).toBe(led);
    expect(applyObjectStyle(led, undefined, true)).toBe(led);
  });

  it("lists every style, and classic is one of them", () => {
    expect(Object.keys(tables.styles).sort()).toEqual([...OBJECT_STYLE_NAMES].sort());
    expect(OBJECT_STYLE_NAMES).toContain("classic");
  });

  it("knows the fields that a style governs", () => {
    expect(governedFields("led").has("on_color")).toBe(true);
    expect(governedFields("image").size).toBe(0);
  });
});

import { dropStyleDefaults, fissiDelTipo, riempiPredefinitiOggetti, styleAndDefaults } from "../src/predefinitiCampi";

describe("the fields that a style governs, in the editor", () => {
  const led = (extra: object) => ({ type: "led", id: "a", x: 0, y: 0, ...extra }) as unknown as SynopticObject;

  it("does not write their default at creation or on open", () => {
    expect(fissiDelTipo("led")).not.toHaveProperty("on_color");
    const [o] = riempiPredefinitiOggetti([led({})]);
    expect(o).not.toHaveProperty("on_color");
  });

  it("removes on open the values equal to the default of today, also in a grid cell", () => {
    const grid = { type: "grid", id: "g", x: 0, y: 0, grid_cells: [{ row: 0, col: 0, child: led({ on_color: "#22C55E", off_color: "#123456" }) }] } as unknown as SynopticObject;
    const [a, g] = dropStyleDefaults([led({ on_color: "#22c55e", off_color: "#374151" }), grid]);
    expect(a).not.toHaveProperty("on_color");
    expect(a).not.toHaveProperty("off_color");
    expect(g.grid_cells![0].child).not.toHaveProperty("on_color");
    expect(g.grid_cells![0].child).toHaveProperty("off_color", "#123456");
  });

  it("keeps the default fill of an old rect that has bg_color (it would take the bg_color colour)", () => {
    const r = { type: "rect", id: "r", x: 0, y: 0, fill: "#4a90d9", bg_color: "#ff0000" } as unknown as SynopticObject;
    expect(dropStyleDefaults([r])[0]).toHaveProperty("fill", "#4a90d9");
  });

  it("keeps the reference when there is nothing to remove", () => {
    const objs = [led({ on_color: "#ff0000" })];
    expect(dropStyleDefaults(objs)).toBe(objs);
  });

  it("draws the default of today without a style, and the style with one", () => {
    expect(styleAndDefaults(led({}), undefined, true)).toMatchObject({ on_color: "#22c55e", off_color: "#374151" });
    expect(styleAndDefaults(led({}), "isa101", true)).toMatchObject({ on_color: "#e2e8f0", off_color: "#334155" });
    expect(styleAndDefaults(led({ on_color: "#ff0000" }), "isa101", false)).toMatchObject({ on_color: "#ff0000", off_color: "#cbd5e1" });
  });
});
