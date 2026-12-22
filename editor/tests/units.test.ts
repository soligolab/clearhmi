/**
 * The list of units of the IDE (`src/units/list.ts`) is the same as
 * `tests/fixtures/units.json`, the list that the runtime reads; the functions
 * are twins of `hmi-core/src/units.rs`.
 */
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { INTEGRAL, PREFIXABLE, UNIT_GROUPS } from "../src/units/list";
import { findUnit, isListedUnit, searchUnits, splitPrefix } from "../src/units/units";

const fx = JSON.parse(readFileSync(resolve(__dirname, "../../tests/fixtures/units.json"), "utf8")) as {
  prefixable: string[];
  integral: string[];
  groups: unknown[];
};

describe("the list of units", () => {
  it("is the same as tests/fixtures/units.json", () => {
    expect([...PREFIXABLE]).toEqual(fx.prefixable);
    expect([...INTEGRAL]).toEqual(fx.integral);
    expect(UNIT_GROUPS).toEqual(fx.groups);
  });

  it("splits the prefixes as the runtime", () => {
    expect(splitPrefix("kW")).toEqual([1, "W"]);
    expect(splitPrefix("W")).toEqual([0, "W"]);
    expect(splitPrefix("mW")).toEqual([-1, "W"]);
    expect(splitPrefix("MWh")).toEqual([2, "Wh"]);
    expect(splitPrefix("mAh")).toEqual([-1, "Ah"]);
    expect(splitPrefix("m³")).toBeNull();
    expect(splitPrefix("°C")).toBeNull();
    expect(splitPrefix("mbar")).toBeNull();
    expect(splitPrefix("min")).toBeNull();
    expect(splitPrefix("m")).toEqual([0, "m"]);
    expect(splitPrefix("mm")).toEqual([-1, "m"]);
    expect(splitPrefix("")).toBeNull();
  });

  it("finds a unit without case only if one unit has it", () => {
    expect(findUnit("kW")?.factor).toBe(1000);
    expect(findUnit(" kw ")?.factor).toBe(1000);
    expect(findUnit("mW")?.factor).toBe(0.001);
    expect(findUnit("mw")).toBeNull();
    expect(findUnit("mwh")?.symbol).toBe("MWh");
    expect(isListedUnit("kW")).toBe(true);
    expect(isListedUnit("kw")).toBe(false);
  });

  it("searches in the symbols and in the group names", () => {
    const flat = (q: string, lang = "it") => searchUnits(q, lang).flatMap((g) => g.units.map((u) => u.symbol));
    expect(flat("m3")).toContain("m³");
    expect(flat("m3")).toContain("m³/h");
    expect(flat("us")).toContain("µS/cm");
    expect(flat("kwh")).toEqual(["kWh"]);
    expect(flat("pressione")).toContain("bar");
    expect(flat("pressure", "en")).toContain("bar");
    expect(searchUnits("", "it")).toHaveLength(UNIT_GROUPS.length);
    expect(flat("zzz")).toEqual([]);
  });
});
