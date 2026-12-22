// Phase C2 (02-12-2026): the history choice per leaf of an instance.
import { describe, expect, it } from "vitest";
import { leafHistory, relativePath, setLeafHistory } from "@/tag/memberHistory";
import { csvVariabiliETipi, memberHistoryCell } from "@/tag/csvTag";
import type { Membro, TagDef } from "@/types";

const tag = (extra: Partial<TagDef> = {}): TagDef =>
  ({ id: "m1", data_type: "float", description: "", history: true, type_ref: "Motor", ...extra }) as TagDef;
const member = (history?: boolean) => ({ name: "rpm", data_type: "float", history }) as Membro;

describe("leafHistory", () => {
  it("the path from the tag", () => {
    expect(relativePath("m1", "m1.phase1.voltage")).toBe("phase1.voltage");
    expect(relativePath("m1", "m1[2].rpm")).toBe("[2].rpm");
  });
  it("without an entry: root and member", () => {
    expect(leafHistory(tag(), "rpm", member())).toBe(true);
    expect(leafHistory(tag(), "rpm", member(false))).toBe(false);
    expect(leafHistory(tag({ history: false }), "rpm", member())).toBe(false);
  });
  it("an entry wins, also over a root with history off", () => {
    expect(leafHistory(tag({ member_history: { rpm: false } }), "rpm", member())).toBe(false);
    expect(leafHistory(tag({ history: false, member_history: { rpm: true } }), "rpm", member())).toBe(true);
  });
  it("setting the default value removes the entry", () => {
    expect(setLeafHistory(tag(), "rpm", false, member())).toEqual({ rpm: false });
    expect(setLeafHistory(tag({ member_history: { rpm: false } }), "rpm", true, member())).toBeUndefined();
  });
});

describe("member_history in the CSV", () => {
  it("one cell, separated by semicolons", () => {
    expect(memberHistoryCell({ a: true, "b.c": false })).toBe("a=true;b.c=false");
    expect(memberHistoryCell({})).toBeUndefined();
    const csv = csvVariabiliETipi([tag({ member_history: { rpm: false } })], []);
    const [head, row] = csv.split("\n").map((l) => l.split(","));
    expect(row[head.indexOf("member_history")]).toBe("rpm=false");
  });
});
