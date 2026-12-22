// Phase C3 (02-12-2026): the write role per leaf of an instance.
import { describe, expect, it } from "vitest";
import { sogliaScritturaTag } from "@/auth/permessoScrittura";
import { setLeafWriteRole } from "@/tag/memberWriteRoles";
import { csvVariabiliETipi } from "@/tag/csvTag";
import type { TagDef, TypeDef } from "@/types";

const types = [{
  id: "pompa",
  members: [{ name: "comando", data_type: "bool", write_min_role: "Viewer" }, { name: "portata", data_type: "f32" }],
}] as unknown as TypeDef[];
const tags = [
  { id: "p1", type_ref: "pompa", write_min_role: "Supervisor", member_write_roles: { portata: "Viewer", comando: "Admin" } },
  { id: "p2", type_ref: "pompa" },
] as unknown as TagDef[];

describe("sogliaScritturaTag with member_write_roles", () => {
  it("the leaf of the instance wins over member and root, both ways", () => {
    expect(sogliaScritturaTag(tags, "p1.portata", types)).toBe("Viewer");
    expect(sogliaScritturaTag(tags, "p1.comando", types)).toBe("Admin");
  });
  it("another instance of the same type does not change", () => {
    expect(sogliaScritturaTag(tags, "p2.portata", types)).toBe("Operator");
    expect(sogliaScritturaTag(tags, "p2.comando", types)).toBe("Viewer");
  });
});

describe("setLeafWriteRole", () => {
  it("sets and removes an entry", () => {
    const t = { id: "p2" } as TagDef;
    expect(setLeafWriteRole(t, "comando", "Admin")).toEqual({ comando: "Admin" });
    expect(setLeafWriteRole({ ...t, member_write_roles: { comando: "Admin" } }, "comando", "")).toBeUndefined();
  });
  it("travels in the CSV", () => {
    const csv = csvVariabiliETipi([tags[0]], []);
    expect(csv.split("\n")[1].endsWith(",comando=Admin;portata=Viewer") || csv.split("\n")[1].endsWith(",portata=Viewer;comando=Admin")).toBe(true);
  });
});
