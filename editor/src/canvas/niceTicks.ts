// The round numbers of an axis (plan docs/plans/2026-12-10-grafici-trend-e-barre.md,
// phase B3; phase G1 uses them for the trend).
//
// The step is 1, 2, 2.5 or 5 × 10ⁿ, rounded up: not more ticks than asked, so
// the numbers do not overlap. 2.5 gives 0, 25, 50, 75, 100 for five ticks on
// 0..100; without it the step 50 gave three. An end can stay exact (a
// `min`/`max` the user wrote) or move out to a multiple of the step (a scale
// from the series or from the values). The ticks are the multiples of the step
// inside the scale: an exact end that is not round has no tick (decision of
// the maintainer, 12-12-2026).
//
// Twin: `hmi-core/src/nice_ticks.rs`. Both run the cases of
// tests/fixtures/nice-ticks.json. Only + − × ÷ and floor/ceil here, no
// logarithm: the two languages give the same bits.
import { toFixed } from "@/canvas/trendMeasures";

export interface NiceTick { value: number; text: string }
export interface NiceAxis {
  lo: number;
  hi: number;
  step: number;
  /** The decimals of the step: 0 for 1, 2, 5, 10…; 1 for 0.1, 0.2, 0.5… */
  decimals: number;
  ticks: NiceTick[];
}

/** A small margin for the floor and the ceil: 0.30000000000000004 / 0.1 is
 *  a little more than 3, and the ceil would give 4. */
const EPS = 1e-9;

/** The smallest round step (1, 2, 2.5 or 5 × 10ⁿ) that is not below `rough`. */
export function niceStep(rough: number): { step: number; decimals: number } {
  if (!(rough > 0) || !Number.isFinite(rough)) return { step: 1, decimals: 0 };
  let base = 1;
  let exp = 0;
  while (base * 10 <= rough) { base *= 10; exp += 1; }
  while (base > rough) { base /= 10; exp -= 1; }
  const f = rough / base;
  let m: number;
  let extra = 0;
  if (f <= 1) m = 1;
  else if (f <= 2) m = 2;
  else if (f <= 2.5) { m = 2.5; extra = 1; }
  else if (f <= 5) m = 5;
  else { m = 1; base *= 10; exp += 1; }
  return { step: m * base, decimals: Math.max(0, extra - exp) };
}

/** The axis from `lo` to `hi` with about `count` ticks (at least 2). */
export function niceAxis(lo: number, hi: number, count: number, roundLo: boolean, roundHi: boolean): NiceAxis {
  let a = Number.isFinite(lo) ? lo : 0;
  let b = Number.isFinite(hi) ? hi : a + 1;
  if (!(b > a)) b = a + 1;
  const n = Math.max(2, Math.round(Number.isFinite(count) ? count : 2));
  const { step, decimals } = niceStep((b - a) / (n - 1));
  if (roundLo) a = Math.floor(a / step + EPS) * step + 0;
  if (roundHi) b = Math.ceil(b / step - EPS) * step + 0;
  const ticks: NiceTick[] = [];
  const last = Math.floor(b / step + EPS);
  for (let k = Math.ceil(a / step - EPS); k <= last; k++) {
    const value = k * step + 0;
    ticks.push({ value, text: toFixed(value, decimals) });
  }
  return { lo: a, hi: b, step, decimals, ticks };
}
