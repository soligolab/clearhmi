// The pure part of the object «Energy» (`energy_view`, 06-12-2026, plan
// 2026-11-01-gestione-energia, phase 2): the periods in the local time, the
// stacked bars, the breakdown, the numbers. The component draws; this file
// decides. Tested in tests/energyViewModel.test.ts.

import type { EnergyBreakdown, EnergySeries } from "../api/client";
import type { EnergyConfig, EnergyNode } from "../types";

export type EnergyPeriod = "day" | "month" | "year";

/** A period of the calendar: [from, to) in ms, and the grain of its bars. */
export interface EnergyRange { from: number; to: number; grain: "hour" | "day" | "month" }

/** The node of the house in the API. */
export const HOUSE = "house";

/** The colours of the children, in order; «not attributed» is grey. */
export const PART_COLORS = ["#38bdf8", "#f59e0b", "#22c55e", "#a78bfa", "#f472b6", "#2dd4bf", "#fb923c", "#facc15"];
export const UNATTRIBUTED_COLOR = "#64748b";

/** A language that `Intl` accepts: an empty or wrong tag (the editor can give
 *  "") falls back to English, instead of an exception that breaks the page. */
export function locale(lang: string): string {
  try {
    return Intl.getCanonicalLocales(lang || "en")[0] ?? "en";
  } catch {
    return "en";
  }
}

/** The start of the period that holds `at`, in the local time. */
export function startOf(period: EnergyPeriod, at: Date): Date {
  if (period === "day") return new Date(at.getFullYear(), at.getMonth(), at.getDate());
  if (period === "month") return new Date(at.getFullYear(), at.getMonth(), 1);
  return new Date(at.getFullYear(), 0, 1);
}

/** The same period moved by `n` (−1 = the one before). */
export function shift(period: EnergyPeriod, at: Date, n: number): Date {
  const s = startOf(period, at);
  if (period === "day") return new Date(s.getFullYear(), s.getMonth(), s.getDate() + n);
  if (period === "month") return new Date(s.getFullYear(), s.getMonth() + n, 1);
  return new Date(s.getFullYear() + n, 0, 1);
}

/** The range of the period that holds `at`. A day has 23, 24 or 25 hours. */
export function rangeOf(period: EnergyPeriod, at: Date): EnergyRange {
  const from = startOf(period, at).getTime();
  const to = shift(period, at, 1).getTime();
  return { from, to, grain: period === "day" ? "hour" : period === "month" ? "day" : "month" };
}

/** True when the period holds `now`: then the data still grow. */
export function isCurrent(period: EnergyPeriod, at: Date, now: Date): boolean {
  const r = rangeOf(period, at);
  return now.getTime() >= r.from && now.getTime() < r.to;
}

/** The period below, for a click on a bar: a month of a year, a day of a month. */
export function drillDown(period: EnergyPeriod): EnergyPeriod | null {
  return period === "year" ? "month" : period === "month" ? "day" : null;
}

/** The title of a period: «6 dic 2026», «dicembre 2026», «2026». */
export function periodTitle(period: EnergyPeriod, at: Date, lang: string): string {
  const opt: Intl.DateTimeFormatOptions =
    period === "day" ? { day: "numeric", month: "short", year: "numeric" }
      : period === "month" ? { month: "long", year: "numeric" } : { year: "numeric" };
  return new Intl.DateTimeFormat(locale(lang), opt).format(at);
}

/** The label under a bar: the hour, the day, the month. */
export function bucketLabel(period: EnergyPeriod, startMs: number, lang: string): string {
  const d = new Date(startMs);
  if (period === "day") return String(d.getHours());
  if (period === "month") return String(d.getDate());
  return new Intl.DateTimeFormat(locale(lang), { month: "narrow" }).format(d);
}

/** One part of a bar. */
export interface Part { id: string; name: string; kwh: number; color: string }
/** One bar: the node in a bucket, its parts, and the same bucket of the period before. */
export interface Bar { start: number; total: number; parts: Part[]; previous: number | null }

/** The bars of a series: stacked by child, with «not attributed» on top; a
 *  node without children is one part. The previous period is matched by
 *  position (the 3rd day with the 3rd day). */
export function barsOf(series: EnergySeries, previous: EnergySeries | null, unattributedName: string): Bar[] {
  const kids = series.children ?? [];
  return series.buckets.map((b, i) => {
    const parts: Part[] = kids.length
      ? kids.map((k, j) => ({
          id: k.id, name: k.name, kwh: k.buckets[i]?.kwh_in ?? 0, color: PART_COLORS[j % PART_COLORS.length],
        }))
      : [{ id: series.node, name: series.node, kwh: b.kwh_in, color: PART_COLORS[0] }];
    const rest = series.unattributed?.[i]?.kwh_in;
    if (kids.length && rest !== undefined && rest > 0) {
      parts.push({ id: "", name: unattributedName, kwh: rest, color: UNATTRIBUTED_COLOR });
    }
    const prev = previous?.buckets[i]?.kwh_in;
    return { start: b.start_ms, total: b.kwh_in, parts, previous: prev ?? null };
  });
}

/** The top of the scale: the highest bar or ghost, never 0. */
export function scaleMax(bars: Bar[]): number {
  let m = 0;
  for (const b of bars) m = Math.max(m, b.total, b.previous ?? 0, b.parts.reduce((s, p) => s + p.kwh, 0));
  return m > 0 ? m : 1;
}

/** One row of the breakdown. `id` is empty for «not attributed». */
export interface BreakdownRow { id: string; name: string; kwh: number; pct: number; color: string }

/** The breakdown of a period: the children by energy, then «not attributed».
 *  The colour of a child is the colour of its part in the bars. */
export function breakdownRows(b: EnergyBreakdown, unattributedName: string): BreakdownRow[] {
  const total = b.kwh_in > 0 ? b.kwh_in : b.children.reduce((s, c) => s + c.kwh, 0);
  const pct = (v: number) => (total > 0 ? (v / total) * 100 : 0);
  const rows: BreakdownRow[] = b.children
    .map((c, j) => ({ id: c.id, name: c.name, kwh: c.kwh, pct: pct(c.kwh), color: PART_COLORS[j % PART_COLORS.length] }))
    .sort((x, y) => y.kwh - x.kwh);
  if (b.unattributed !== null && b.unattributed > 0) {
    rows.push({ id: "", name: unattributedName, kwh: b.unattributed, pct: pct(b.unattributed), color: UNATTRIBUTED_COLOR });
  }
  return rows;
}

/** A node of the tree by id. */
export function findNode(cfg: EnergyConfig | undefined | null, id: string): EnergyNode | null {
  const walk = (ns: EnergyNode[] | undefined): EnergyNode | null => {
    for (const n of ns ?? []) {
      if (n.id === id) return n;
      const f = walk(n.children);
      if (f) return f;
    }
    return null;
  };
  return walk(cfg?.consumers);
}

/** The name of a node: its name, else its id; the house has its word. */
export function nodeName(cfg: EnergyConfig | undefined | null, id: string, houseWord: string): string {
  if (id === HOUSE) return houseWord;
  const n = findNode(cfg, id);
  return n?.name || id;
}

/** A node goes down on a click when it has children. */
export function canDescend(cfg: EnergyConfig | undefined | null, id: string): boolean {
  if (!id) return false;
  if (id === HOUSE) return !!cfg?.consumers?.length;
  return !!findNode(cfg, id)?.children?.length;
}

/** An energy: 2 decimals under 10, 1 under 100, then none. */
export function kwhText(v: number | null | undefined, lang: string): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return "—";
  const d = Math.abs(v) < 10 ? 2 : Math.abs(v) < 100 ? 1 : 0;
  return `${new Intl.NumberFormat(locale(lang), { minimumFractionDigits: d, maximumFractionDigits: d }).format(v)} kWh`;
}

/** A power in W: «850 W», «1,25 kW». */
export function powerText(w: number | null | undefined, lang: string): string {
  if (w === null || w === undefined || !Number.isFinite(w)) return "—";
  if (Math.abs(w) < 1000) return `${new Intl.NumberFormat(locale(lang), { maximumFractionDigits: 0 }).format(w)} W`;
  return `${new Intl.NumberFormat(locale(lang), { minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(w / 1000)} kW`;
}

/** A percentage without decimals. */
export function pctText(v: number | null | undefined): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return "—";
  return `${Math.round(v)} %`;
}
