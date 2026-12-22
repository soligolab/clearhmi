/** A catalogue import waits for the Save, and the Save creates the types with
 *  the rows that are left (plan docs/plans/2026-12-05-valori-live-dei-dispositivi.md,
 *  phase 3). */
import { describe, it, expect } from "vitest";
import { importToSave, type CatalogImport } from "../src/config/sorgenti/daCatalogo";
import type { TagDef, TypeDef } from "../src/types";

const sub = (id: string, names: string[]): TypeDef => ({ id, members: names.map((name) => ({ name, data_type: "f32" })) } as TypeDef);
const imp: CatalogImport = {
  tipiNuovi: [
    sub("m__ingressi", ["ai1", "ai2", "ai3"]),
    sub("m__diagnostica", ["err1", "err2"]),
    { id: "m", members: [{ name: "ingressi", type_ref: "m__ingressi" }, { name: "diagnostica", type_ref: "m__diagnostica" }] } as TypeDef,
  ],
  tag: { id: "mod1", description: "", type_ref: "m" } as TagDef,
};
const bus = (tags: string[]) => [{ kind: "modbus_rtu", id: "bus", devices: [{ unit_id: 1, registers: tags.map((tag, i) => ({ tag, address: i, scale: 1 })) }] }];

describe("importToSave", () => {
  it("the types keep only the members the rows read; a group with no row goes", () => {
    const plan = importToSave(imp, bus(["mod1.ingressi.ai1", "mod1.ingressi.ai3"]))!;
    expect(plan.tag?.id).toBe("mod1");
    const byId = new Map(plan.types.map((t) => [t.id, t]));
    expect(byId.get("m__ingressi")!.members.map((m) => m.name)).toEqual(["ai1", "ai3"]);
    expect(byId.has("m__diagnostica")).toBe(false);
    expect(byId.get("m")!.members.map((m) => m.name)).toEqual(["ingressi"]);
  });

  it("no row left: nothing to create", () => {
    expect(importToSave(imp, bus(["other.x"]))).toBeNull();
  });

  it("a type that exists already is not cut: other instances use it", () => {
    const shared = { ...imp, tipiNuovi: [] };
    expect(importToSave(shared, bus(["mod1.ingressi.ai1"]))).toEqual({ types: [], tag: imp.tag });
  });

  it("a re-association keeps its types and saves no variable when it reuses one", () => {
    expect(importToSave({ ...imp, riusaVariabile: true }, bus(["mod1.ingressi.ai1"]))).toEqual({ types: imp.tipiNuovi, tag: null });
  });

  it("the history of a leaf with no row goes with the leaf (18-12-2026)", () => {
    const withHistory = { ...imp, tag: { ...imp.tag, member_history: { "ingressi.ai1": true, "ingressi.ai2": true, "diagnostica.err1": false } } };
    expect(importToSave(withHistory, bus(["mod1.ingressi.ai1"]))!.tag!.member_history).toEqual({ "ingressi.ai1": true });
    // No entry left: no map.
    const none = importToSave(withHistory, bus(["mod1.ingressi.ai3"]))!.tag!;
    expect("member_history" in none).toBe(false);
    // A re-association is not cut: the map stays.
    expect(importToSave({ ...withHistory, sostituisciVariabile: true }, bus(["mod1.ingressi.ai3"]))!.tag!.member_history)
      .toEqual(withHistory.tag.member_history);
  });
});
