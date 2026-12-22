// The inputs of a derived tag that are not tags (plan
// docs/archive/2026-11-29-calcolati-con-ingressi-inesistenti.md).
import { describe, expect, it } from "vitest";
import { espressioneLegge, ingressiMancanti } from "@/tag/ingressiMancanti";
import type { TagDef, TypeDef } from "@/types";

describe("espressioneLegge — twin of expression_reads", () => {
  it("reads tags[...] and tags.get(...), not the comments", () => {
    expect(espressioneLegge(`tags['a'] + (tags.get("b") or 0)  # tags['c']`)).toEqual(["a", "b"]);
    expect(espressioneLegge(`x = "#"; tags['a']`)).toEqual(["a"]);
  });

  it("an expression that reads tags in another way can't be followed", () => {
    expect(espressioneLegge(`sum(tags[k] for k in ks)`)).toBeNull();
    expect(espressioneLegge(`len(tags.values())`)).toBeNull();
    expect(espressioneLegge(`3 * 2`)).toEqual([]);
  });
});

describe("ingressiMancanti", () => {
  const types: TypeDef[] = [{ id: "pompa", members: [{ name: "v", data_type: "float" }] } as TypeDef];
  const tags: TagDef[] = [
    { id: "p1", data_type: "float", type_ref: "pompa" } as TagDef,
    { id: "ok", data_type: "float", expression: "tags['p1.v'] * 2" } as TagDef,
    { id: "rotto", data_type: "float", expression: "(tags.get('vecchio') or 0) + tags['p1.v'] + (tags.get('altro') or 0) + tags.get('rotto', 0)" } as TagDef,
    { id: "dinamico", data_type: "float", expression: "tags[k]" } as TagDef,
  ];

  it("finds the names that are not tags, leaves of an instance included", () => {
    const m = ingressiMancanti(tags, types);
    expect([...m.keys()]).toEqual(["rotto"]);
    expect(m.get("rotto")).toEqual(["altro", "vecchio"]);
  });
});
