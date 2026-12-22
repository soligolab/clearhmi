import { describe, expect, it } from "vitest";
import { leggiEtichette, leggiInizi, testoEtichette, testoInizi } from "@/tag/etichetteValori";
import { descrizioniDeiTag, etichettaDelValore } from "@/tag/forma";
import type { TagDef, TypeDef } from "@/types";

describe("array_start and value_labels (phase 2a LogicLab)", () => {
  it("reads and writes the text forms", () => {
    expect(leggiInizi("5")).toEqual([5]);
    expect(leggiInizi("1, 0")).toEqual([1, 0]);
    expect(leggiInizi("0,0")).toBeUndefined();
    expect(leggiInizi("-1")).toBeUndefined();
    expect(testoInizi([1, 0])).toBe("1,0");
    expect(leggiEtichette("0=RED, 2 = BLUE, x=no, 3=")).toEqual({ "0": "RED", "2": "BLUE" });
    expect(leggiEtichette("")).toBeUndefined();
    expect(testoEtichette({ "2": "BLUE", "0": "RED" })).toBe("0=RED, 2=BLUE");
  });

  it("gives the label of a tag, of a leaf and of an array element", () => {
    const tags = [
      { id: "col", description: "", data_type: "i32", value_labels: { "2": "BLUE" } },
      { id: "cols", description: "", data_type: "i32", array: [2], array_start: [1], value_labels: { "1": "GREEN" } },
      { id: "st", description: "", type_ref: "S" },
    ] as TagDef[];
    const types: TypeDef[] = [{ id: "S", members: [{ name: "color", data_type: "i32", value_labels: { "0": "RED" } }] }];
    const d = descrizioniDeiTag(tags, types);
    expect(etichettaDelValore(d, "col", 2)).toBe("BLUE");
    expect(etichettaDelValore(d, "col", 3)).toBeUndefined();
    expect(etichettaDelValore(d, "cols[2]", 1)).toBe("GREEN");
    expect(etichettaDelValore(d, "st.color", 0)).toBe("RED");
    expect(etichettaDelValore(d, "st.color", 0.5)).toBeUndefined();
  });
});
