/**
 * The measures of the trend between two markers, and the texts of the values
 * (plan `docs/plans/2026-12-10-grafici-trend-e-barre.md`, phase T3).
 *
 * Twin: `runtime/crates/hmi-core/src/trend_measures.rs`. The cases are in
 * `tests/fixtures/trend-measures.json` (section `format`) and both test suites
 * read them: the browser and the panel write the same texts.
 *
 * The server computes the numbers (`GET /api/history/measures`, from the real
 * samples of the interval): here only the texts. The rules:
 * - a reading uses the decimals and the unit of the tag; without the decimals,
 *   `formatValue` (the old `fmtValue` of the trend); the decimal point is a
 *   point, as in the other values;
 * - Δt and the time on are in the style of the pan label: «45s», «2h05m»,
 *   «3d04h»;
 * - the integral of a power (W, VA, var) is an energy (Wh); of a flow («/h»,
 *   «/min», «/s») the quantity; of any other unit «unit·h». An SI prefix
 *   (m, k, M, G, T) keeps the number in 1 ≤ |x| < 1000, only for the units
 *   that take a prefix in the list of units (`src/units/units.ts`);
 * - a delta and a slope carry their sign;
 * - a missing value is «—».
 */

import type { TraceMeasures } from "../types";
import { hasHIntegral, prefixText, splitPrefix } from "../units/units";

/** The text of a value that is not there (a gap, no samples). */
export const MISSING = "—";

/** The texts of the measures of one trace, ready to show. */
export interface MeasureTexts {
  dt: string;
  from: string;
  to: string;
  delta: string;
  min: string;
  max: string;
  mean: string;
  integral: string;
  slope: string;
  on: string;
  switches: string;
}

/** `v` with `d` decimals, rounded half away from zero, as the panel does
 *  (`toFixed` alone rounds 1.45 to «1.4», the panel to «1.5»). No «-0.00». */
export function toFixed(v: number, d: number): string {
  const m = 10 ** d;
  const r = (Math.sign(v) * Math.round(Math.abs(v) * m)) / m;
  return (r === 0 ? 0 : r).toFixed(d);
}

/** The `fmtValue` of the trend: an integer as it is, from 1000 up no
 *  decimals, otherwise 2. */
export function formatValue(v: number): string {
  if (Number.isInteger(v)) return (v === 0 ? 0 : v).toString();
  if (Math.abs(v) >= 1000) return toFixed(v, 0);
  return toFixed(v, 2);
}

function withUnit(body: string, unit: string | null | undefined): string {
  const u = unit?.trim();
  return u ? `${body} ${u}` : body;
}

function signed(body: string, v: number): string {
  return v > 0 ? `+${body}` : body;
}

/** A reading: the decimals and the unit of the tag, or `formatValue`. */
export function formatReading(v: number, decimals?: number | null, unit?: string | null): string {
  const body = typeof decimals === "number" ? toFixed(v, Math.max(0, Math.min(10, Math.round(decimals)))) : formatValue(v);
  return withUnit(body, unit);
}

/** A duration in the style of the pan label: «30s», «12m», «2h05m», «3d04h».
 *  Under a minute the seconds: a Δt between two markers wants them. */
export function formatDuration(ms: number): string {
  if (ms < 60_000) return `${Math.round(ms / 1000)}s`;
  const totalMin = Math.round(ms / 60_000);
  if (totalMin < 60) return `${totalMin}m`;
  const h = Math.floor(totalMin / 60);
  const m = totalMin % 60;
  if (h < 24) return m === 0 ? `${h}h` : `${h}h${String(m).padStart(2, "0")}m`;
  const d = Math.floor(h / 24);
  const hh = h % 24;
  return hh === 0 ? `${d}d` : `${d}d${String(hh).padStart(2, "0")}h`;
}

/** The unit of the integral of `unit`, and the factor for `integral_h`. */
export function integralUnit(unit: string): [string, number] {
  const u = unit.trim();
  for (const [suffix, factor] of [["/h", 1], ["/min", 60], ["/s", 3600]] as const) {
    if (u.endsWith(suffix)) return [u.slice(0, -suffix.length), factor];
  }
  if (!u) return ["h", 1];
  const split = splitPrefix(u);
  if (split && hasHIntegral(split[1])) return [`${u}h`, 1];
  return [`${u}·h`, 1];
}

/** The decimals of a scaled number: 2 below 10, 1 below 100, else none. */
function decimalsFor(n: number): number {
  return Math.abs(n) < 10 ? 2 : Math.abs(n) < 100 ? 1 : 0;
}

/** `x` in `unit`, with the prefix that keeps the number in 1 ≤ |x| < 1000.
 *  The prefix goes from the prefix of `unit` (or none, if `unit` is bigger)
 *  up to T. A unit that a prefix cannot change (m³, °C·h, a text of the
 *  user) stays as it is. */
export function formatScaled(x: number, unit: string): string {
  const split = splitPrefix(unit);
  if (!split) return withUnit(toFixed(x, decimalsFor(x)), unit);
  const [p, base] = split;
  const v = x * 1000 ** p;
  const low = Math.min(p, 0);
  if (v === 0) return withUnit("0", `${prefixText(low)}${base}`);
  let q = low;
  while (q < 4 && Math.abs(v) >= 1000 ** (q + 1)) q++;
  const n = v / 1000 ** q;
  return withUnit(toFixed(n, decimalsFor(n)), `${prefixText(q)}${base}`);
}

/** The integral: W → Wh, m³/h → m³, °C → °C·h, with the prefix. */
export function formatIntegral(integralH: number, unit: string): string {
  const [u, factor] = integralUnit(unit);
  return formatScaled(integralH * factor, u);
}

/** The slope: «+1.2 °C/h». */
export function formatSlope(slopePerH: number, decimals?: number | null, unit?: string | null): string {
  const body = signed(formatReading(slopePerH, decimals, null), slopePerH);
  const u = unit?.trim();
  return u ? `${body} ${u}/h` : `${body}/h`;
}

/** The time on, with its part of the covered time: «30m (50 %)». */
export function formatOn(onMs: number, coveredMs: number): string {
  const d = formatDuration(onMs);
  if (coveredMs === 0) return d;
  return `${d} (${Math.round((onMs * 100) / coveredMs)} %)`;
}

/** All the texts of the measures of one trace, between markers `dtMs` apart.
 *  An on/off trace shows the values at the markers, the time on and the
 *  switches; the rest is «—». */
export function measureTexts(
  m: TraceMeasures,
  unit: string | null | undefined,
  decimals: number | null | undefined,
  dtMs: number,
): MeasureTexts {
  const txt = (v: number | null | undefined, f: (v: number) => string) => (typeof v === "number" ? f(v) : MISSING);
  const numeric = (v: number | null | undefined) => (m.boolean ? null : v);
  const reading = (v: number) => formatReading(v, decimals, unit);
  const atMarker = (v: number) => (m.boolean ? formatReading(v) : reading(v));
  return {
    dt: formatDuration(dtMs),
    from: txt(m.value_from, atMarker),
    to: txt(m.value_to, atMarker),
    delta: txt(numeric(m.delta), (v) => signed(reading(v), v)),
    min: txt(numeric(m.min), reading),
    max: txt(numeric(m.max), reading),
    mean: txt(numeric(m.mean), reading),
    integral: txt(numeric(m.integral_h), (v) => formatIntegral(v, unit ?? "")),
    slope: txt(numeric(m.slope_per_h), (v) => formatSlope(v, decimals, unit)),
    on: m.boolean && typeof m.on_ms === "number" ? formatOn(m.on_ms, m.covered_ms) : MISSING,
    switches: m.boolean && typeof m.switches === "number" ? String(m.switches) : MISSING,
  };
}
