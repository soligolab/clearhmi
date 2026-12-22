import { describe, expect, it } from "vitest";
import { collega, elementi, figliDi, idProposto, nomeVisibile, troppoGrande, type NodoPlc } from "@/config/sorgenti/logiclab/discovery";

// A part of the tree of `sws_test2` (01-12-2026), as /api/logiclab/symbols gives it.
const inner: NodoPlc = {
  name: "inner", rel: ".inner", kind: "struct", iec: "swsInner", size: 8, type_name: "swsInner",
  children: [
    { name: "a", rel: ".a", kind: "scalar", iec: "INT", size: 2, sws: "i16" },
    { name: "b", rel: ".b", kind: "scalar", iec: "REAL", size: 4, sws: "f32" },
  ],
};
const outer: NodoPlc = {
  name: "tstSt", rel: "main.tstSt", kind: "struct", iec: "swsOuter", size: 44, type_name: "swsOuter", group: "main",
  children: [
    { name: "id", rel: ".id", kind: "scalar", iec: "DINT", size: 4, sws: "i32" },
    inner,
    {
      name: "vals", rel: ".vals", kind: "array", iec: "ARRAY[0..3] OF INT", size: 8, dims: [[0, 3]],
      elem: { name: "vals", rel: "[*]", kind: "scalar", iec: "INT", size: 2, sws: "i16" },
    },
    { name: "color", rel: ".color", kind: "enum", iec: "swsColor", size: 4, sws: "i32", labels: { "0": "RED", "2": "BLUE" } },
  ],
};
const off: NodoPlc = {
  name: "tstOff", rel: "main.tstOff", kind: "array", iec: "ARRAY[5..9] OF DINT", size: 20, dims: [[5, 9]],
  elem: { name: "tstOff", rel: "[*]", kind: "scalar", iec: "DINT", size: 4, sws: "i32" },
};
const m3: NodoPlc = {
  name: "tstM3", rel: "main.tstM3", kind: "array", iec: "ARRAY[1..2, 1..2, 1..3] OF REAL", size: 48, dims: [[1, 2], [1, 2], [1, 3]],
  elem: { name: "tstM3", rel: "[*]", kind: "scalar", iec: "REAL", size: 4, sws: "f32" },
};

describe("LogicLab discovery", () => {
  it("lists the fields and the elements with the indices of LogicLab", () => {
    expect(figliDi("main.tstSt", outer).figli.map((f) => f.path)).toEqual([
      "main.tstSt.id", "main.tstSt.inner", "main.tstSt.vals", "main.tstSt.color",
    ]);
    expect(elementi("main.tstOff", off).figli.map((f) => f.path)).toEqual(
      [5, 6, 7, 8, 9].map((i) => `main.tstOff[${i}]`),
    );
    // more dimensions open one level at a time, like in LogicLab
    const righe = elementi("main.tstM3", m3).figli;
    expect(righe.map((f) => f.path)).toEqual(["main.tstM3[1]", "main.tstM3[2]"]);
    expect(righe[1].nodo).toMatchObject({ kind: "array", dims: [[1, 2], [1, 3]], size: 24, iec: "ARRAY[1..2, 1..3] OF REAL" });
    const celle = elementi("main.tstM3[2]", righe[1].nodo).figli;
    expect(celle.map((f) => f.path)).toEqual(["main.tstM3[2][1]", "main.tstM3[2][2]"]);
    expect(elementi("main.tstM3[2][1]", celle[0].nodo).figli.map((f) => f.path)).toEqual(
      ["main.tstM3[2][1][1]", "main.tstM3[2][1][2]", "main.tstM3[2][1][3]"],
    );
  });

  it("refuses to link whole what is too big, and accepts one row of it", () => {
    // ARRAY[0..100, 0..50, 0..25] OF INT of the maintainer (01-12-2026): 133 926 leaves
    const big: NodoPlc = {
      name: "PippoPluto", rel: "main.PippoPluto", kind: "array", iec: "ARRAY[0..100, 0..50, 0..25] OF INT",
      size: 267852, dims: [[0, 100], [0, 50], [0, 25]],
      elem: { name: "PippoPluto", rel: "[*]", kind: "scalar", iec: "INT", size: 2, sws: "i16" },
    };
    expect(troppoGrande(big)).toBe("byte");
    const riga = elementi("main.PippoPluto", big).figli[3];
    expect(riga.path).toBe("main.PippoPluto[3]");
    expect(troppoGrande(riga.nodo)).toBeNull();
    expect(troppoGrande(off)).toBeNull();
  });

  it("proposes tag ids without dots and brackets", () => {
    expect(idProposto("plc", "main.tstM2[1,2]", new Set())).toBe("plc_main_tstM2_1_2");
    expect(idProposto("plc", "main.tstSt.inner", new Set(), "main")).toBe("plc_tstSt_inner");
    expect(nomeVisibile(outer)).toBe("tstSt");
    expect(idProposto("plc", "cnt", new Set(["plc_cnt"]))).toBe("plc_cnt_2");
  });

  it("links a structure as a structured tag with its types, an array with its start, an enum with labels", () => {
    const c = collega(
      [
        { path: "main.tstSt", nodo: outer, id: "plc_st" },
        { path: "main.tstOff", nodo: off, id: "plc_off" },
        { path: "main.tstSt.color", nodo: outer.children![3], id: "plc_col" },
      ],
      [],
    );
    expect(c.points).toEqual([
      { tag: "plc_st", symbol: "main.tstSt" },
      { tag: "plc_off", symbol: "main.tstOff" },
      { tag: "plc_col", symbol: "main.tstSt.color" },
    ]);
    expect(c.tags[0]).toMatchObject({ id: "plc_st", type_ref: "swsOuter" });
    expect(c.tags[1]).toMatchObject({ id: "plc_off", data_type: "i32", array: [5], array_start: [5] });
    expect(c.tags[2]).toMatchObject({ data_type: "i32", value_labels: { "0": "RED", "2": "BLUE" } });
    expect(c.types.map((t) => t.id).sort()).toEqual(["swsInner", "swsOuter"]);
    const o = c.types.find((t) => t.id === "swsOuter")!;
    expect(o.members.map((m) => m.name)).toEqual(["id", "inner", "vals", "color"]);
    expect(o.members[1]).toMatchObject({ type_ref: "swsInner" });
    expect(o.members[2]).toMatchObject({ data_type: "i16", array: [4] });
    expect(o.members[2].array_start).toBeUndefined();
    // a type that exists already is not made again
    expect(collega([{ path: "main.tstSt", nodo: outer, id: "x" }], c.types).types).toEqual([]);
  });
});
