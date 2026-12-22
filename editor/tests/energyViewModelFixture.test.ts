// The object «Energy» on the two engines: the cases of the shared fixture
// (plan docs/plans/2026-12-15-energy-view-lvgl.md, phase E1). The Rust twin
// `hmi-core/src/energy_view_model.rs` reads the same file.
// With HMI_RIGENERA_ENERGY_VIEW=1 the expected values are written again from
// this model: look at the diff before the commit.
import { readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import {
  barsOf, breakdownRows, canDescend, drillDown, kwhText, nodeName, pctText, powerText, scaleMax, shift,
  type Bar, type BreakdownRow, type EnergyPeriod,
} from "../src/canvas/energyViewModel";
import type { EnergyBreakdown, EnergySeries } from "../src/api/client";
import type { EnergyConfig } from "../src/types";

type Ymd = [number, number, number];
const path = resolve(__dirname, "../../tests/fixtures/energy-view-model.json");
const fx = JSON.parse(readFileSync(path, "utf8")) as {
  _comment: string;
  shift: { period: EnergyPeriod; at: Ymd; n: number; out: Ymd }[];
  drillDown: { period: EnergyPeriod; out: EnergyPeriod | null }[];
  bars: { name: string; series: EnergySeries; previous: EnergySeries | null; unattributed: string; bars: Bar[]; scaleMax: number }[];
  breakdown: { name: string; input: EnergyBreakdown; unattributed: string; rows: BreakdownRow[] }[];
  texts: { kind: "kwh" | "power" | "pct"; v: number | null; text: string }[];
  descend: { config: EnergyConfig; cases: { id: string; canDescend: boolean; name: string }[] };
};

const shifted = (period: EnergyPeriod, at: Ymd, n: number): Ymd => {
  const d = shift(period, new Date(at[0], at[1] - 1, at[2]), n);
  return [d.getFullYear(), d.getMonth() + 1, d.getDate()];
};
const text = (kind: string, v: number | null) =>
  kind === "kwh" ? kwhText(v, "en") : kind === "power" ? powerText(v, "en") : pctText(v);
const json = <T,>(v: T): T => JSON.parse(JSON.stringify(v));

describe("the object «Energy» — the cases of the shared fixture", () => {
  if (process.env.HMI_RIGENERA_ENERGY_VIEW === "1") {
    it("writes the expected values again", () => {
      for (const k of fx.shift) k.out = shifted(k.period, k.at, k.n);
      for (const k of fx.drillDown) k.out = drillDown(k.period);
      for (const k of fx.bars) {
        k.bars = barsOf(k.series, k.previous, k.unattributed);
        k.scaleMax = scaleMax(k.bars);
      }
      for (const k of fx.breakdown) k.rows = breakdownRows(k.input, k.unattributed);
      for (const k of fx.texts) k.text = text(k.kind, k.v);
      for (const k of fx.descend.cases) {
        k.canDescend = canDescend(fx.descend.config, k.id);
        k.name = nodeName(fx.descend.config, k.id, "House");
      }
      writeFileSync(path, JSON.stringify(fx, null, 1) + "\n");
    });
    return;
  }

  it("the periods move on the calendar", () => {
    expect(fx.shift.length).toBeGreaterThan(0);
    for (const k of fx.shift) expect(shifted(k.period, k.at, k.n), JSON.stringify(k)).toEqual(k.out);
    for (const k of fx.drillDown) expect(drillDown(k.period)).toBe(k.out);
  });
  for (const k of fx.bars) {
    it(`bars: ${k.name}`, () => {
      const bars = barsOf(k.series, k.previous, k.unattributed);
      expect(json(bars)).toEqual(k.bars);
      expect(scaleMax(bars)).toBe(k.scaleMax);
    });
  }
  for (const k of fx.breakdown) {
    it(`breakdown: ${k.name}`, () => expect(json(breakdownRows(k.input, k.unattributed))).toEqual(k.rows));
  }
  it("the numbers", () => {
    for (const k of fx.texts) expect(text(k.kind, k.v), JSON.stringify(k)).toBe(k.text);
  });
  it("the tree of the consumers", () => {
    for (const k of fx.descend.cases) {
      expect(canDescend(fx.descend.config, k.id), k.id).toBe(k.canDescend);
      expect(nodeName(fx.descend.config, k.id, "House"), k.id).toBe(k.name);
    }
  });
});
