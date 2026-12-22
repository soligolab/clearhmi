/** Where a change from a row of a Modbus device goes (phase 4 of
 *  docs/plans/2026-12-05-valori-live-dei-dispositivi.md, 09-12-2026). The
 *  five cases of the table in `config/sorgenti/rowTag.ts`. */
import { describe, expect, it } from "vitest";
import type { CatalogImport } from "@/config/sorgenti/daCatalogo";
import { applyRowPatch, changesTheValue, memberAt, resolveRowTag, rowShape, type RowDrafts } from "@/config/sorgenti/rowTag";
import { isFromDisk } from "@/tag/tagsDraft";
import type { ProjectInfo, TagDef, TypeDef } from "@/types";

const tipoPompa: TypeDef = {
  id: "pompa",
  description: "",
  members: [
    { name: "velocita", data_type: "f32", unit: "rpm" },
    { name: "ingressi", type_ref: "pompa_ingressi" },
  ],
};
const tipoIngressi: TypeDef = { id: "pompa_ingressi", description: "", members: [{ name: "ai1", data_type: "i16" }] };
const temperatura: TagDef = { id: "temperatura", description: "", data_type: "f32", unit: "°C", decimals: 1 };
const pompa1: TagDef = { id: "pompa1", description: "", type_ref: "pompa", history: true };

function drafts(over: Partial<RowDrafts> = {}): RowDrafts {
  const project = { tags: [temperatura, pompa1], types: [tipoPompa, tipoIngressi] } as unknown as ProjectInfo;
  return { project, tagsDraft: null, typesDraft: null, tagInAttesa: [], catalogImports: [], ...over };
}

describe("memberAt", () => {
  it("walks the types one name a level, through array indexes", () => {
    expect(memberAt("pompa", "ingressi.ai1", [tipoPompa, tipoIngressi])?.typeId).toBe("pompa_ingressi");
    expect(memberAt("pompa", "ingressi[2].ai1", [tipoPompa, tipoIngressi])?.member.name).toBe("ai1");
  });

  it("gives null for a missing name, and for a path that stops on a structure", () => {
    expect(memberAt("pompa", "nessuno", [tipoPompa, tipoIngressi])).toBeNull();
    expect(memberAt("pompa", "ingressi", [tipoPompa, tipoIngressi])).toBeNull();
  });
});

describe("resolveRowTag and applyRowPatch", () => {
  it("a variable of the project: the change goes to the tags draft, and the row stays «from disk»", () => {
    const d = drafts();
    const row = resolveRowTag("temperatura", d, "i16");
    expect(row).toMatchObject({ kind: "tag", home: "tags" });
    const c = applyRowPatch(row, { decimals: 2 }, d);
    const nuova = c.tags!.find((t) => t.id === "temperatura")!;
    expect(nuova.decimals).toBe(2);
    expect(isFromDisk(nuova, d.project!.tags!)).toBe(true);
    expect(c.types).toBeUndefined();
  });

  it("a waiting variable: the change goes to the waiting variable", () => {
    const attesa: TagDef = { id: "pressione", description: "", data_type: "i16" };
    const d = drafts({ tagInAttesa: [attesa] });
    const row = resolveRowTag("pressione", d, "i16");
    expect(row).toMatchObject({ kind: "tag", home: "pending" });
    expect(applyRowPatch(row, { unit: "bar" }, d).pending).toMatchObject({ id: "pressione", unit: "bar" });
  });

  it("a name declared nowhere: the first change makes a waiting variable of the suggested type", () => {
    const d = drafts();
    const row = resolveRowTag("livello", d, "u16");
    expect(row).toMatchObject({ kind: "tag", home: "new" });
    expect(applyRowPatch(row, { unit: "%" }, d).pending).toMatchObject({ id: "livello", data_type: "u16", unit: "%", history: false });
  });

  it("a leaf of a variable: the member goes to the types draft, the history to member_history", () => {
    const d = drafts();
    const row = resolveRowTag("pompa1.ingressi.ai1", d, "i16");
    expect(row).toMatchObject({ kind: "leaf", instanceHome: "tags", typeHome: "types", typeId: "pompa_ingressi", rel: "ingressi.ai1" });
    const c = applyRowPatch(row, { unit: "mA" }, d);
    expect(c.types!.find((t) => t.id === "pompa_ingressi")!.members[0].unit).toBe("mA");
    expect(c.tags).toBeUndefined();
    const h = applyRowPatch(row, { history: false }, d);
    expect(h.tags!.find((t) => t.id === "pompa1")!.member_history).toEqual({ "ingressi.ai1": false });
  });

  it("a leaf of a catalogue import with a new type: the member goes to the import", () => {
    const nuovo: TypeDef = { id: "mcm", description: "", members: [{ name: "t1", data_type: "i16" }] };
    const imp: CatalogImport = { tipiNuovi: [nuovo], tag: { id: "mcm_1", description: "", type_ref: "mcm" } };
    const d = drafts({ catalogImports: [imp] });
    const row = resolveRowTag("mcm_1.t1", d, "i16");
    expect(row).toMatchObject({ kind: "leaf", instanceHome: "import", typeHome: "import", savedMember: null });
    const c = applyRowPatch(row, { decimals: 1, history: true }, d);
    expect(c.catalogImport!.tipiNuovi[0].members[0].decimals).toBe(1);
    expect(c.catalogImport!.tag.member_history).toEqual({ t1: true });
    expect(c.types).toBeUndefined();
  });

  it("a path under a variable that no member answers gives no row to edit", () => {
    expect(resolveRowTag("pompa1.nessuno", drafts(), "i16")).toEqual({ kind: "none" });
    expect(resolveRowTag("  ", drafts(), "i16")).toEqual({ kind: "none" });
  });

  it("the row reads the drafts, not only the project", () => {
    const d = drafts({ tagsDraft: { rows: [{ ...temperatura, unit: "K" }, pompa1], base: [temperatura, pompa1] } });
    expect(rowShape(resolveRowTag("temperatura", d, "i16"))?.unit).toBe("K");
  });
});

describe("changesTheValue: the column shows the tag or the preview", () => {
  it("unit and decimals do not change the value: the tag can show", () => {
    const d = drafts({ tagsDraft: { rows: [{ ...temperatura, decimals: 3 }, pompa1], base: [temperatura, pompa1] } });
    expect(changesTheValue(resolveRowTag("temperatura", d, "i16"))).toBe(false);
  });

  it("the scaling and the type do; a variable not saved always does", () => {
    const scala = drafts({ tagsDraft: { rows: [{ ...temperatura, raw_min: 0, raw_max: 10, eng_min: 0, eng_max: 1 }, pompa1], base: [temperatura, pompa1] } });
    expect(changesTheValue(resolveRowTag("temperatura", scala, "i16"))).toBe(true);
    expect(changesTheValue(resolveRowTag("livello", drafts(), "i16"))).toBe(true);
  });
});
