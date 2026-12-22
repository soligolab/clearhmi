/**
 * The units of measure: the functions on the list of `list.ts`. Twins of
 * `hmi-core/src/units.rs`; the cases of `tests/units.test.ts` keep them the
 * same.
 */
import { INTEGRAL, PREFIXABLE, UNIT_GROUPS, type UnitDef, type UnitGroup } from "./list";

export { UNIT_GROUPS, type UnitDef, type UnitGroup };

/** The SI prefixes as a power of 1000. */
export const PREFIXES: ReadonlyArray<readonly [string, number]> = [
  ["m", -1],
  ["k", 1],
  ["M", 2],
  ["G", 3],
  ["T", 4],
];

/** The text of a prefix power: -1 → «m», 0 → «», 2 → «M». */
export function prefixText(power: number): string {
  return PREFIXES.find(([, p]) => p === power)?.[0] ?? "";
}

function isPrefixable(base: string): boolean {
  return PREFIXABLE.includes(base);
}

/** The prefix of `unit` (as a power of 1000) and the base without it, if the
 *  base takes a prefix. `null` for a unit that a prefix cannot change: «m³»,
 *  «°C», «mbar», a text of the user. */
export function splitPrefix(unit: string): [number, string] | null {
  if (isPrefixable(unit)) return [0, unit];
  const first = unit.charAt(0);
  if (!first) return null;
  const rest = unit.slice(1);
  const pre = PREFIXES.find(([t]) => t === first);
  return pre && isPrefixable(rest) ? [pre[1], rest] : null;
}

/** True if the integral of the base `base` is `base` + «h» (W → Wh). */
export function hasHIntegral(base: string): boolean {
  return INTEGRAL.includes(base);
}

const ALL: UnitDef[] = UNIT_GROUPS.flatMap((g) => g.units);

/** The unit of the list with the symbol `symbol`: first the exact symbol,
 *  then the symbol without case, only if one unit only has it. */
export function findUnit(symbol: string): UnitDef | null {
  const s = symbol.trim();
  const exact = ALL.find((u) => u.symbol === s);
  if (exact) return exact;
  const same = ALL.filter((u) => u.symbol.toLowerCase() === s.toLowerCase());
  return same.length === 1 ? same[0] : null;
}

/** True if `text` is exactly a symbol of the list. */
export function isListedUnit(text: string): boolean {
  return ALL.some((u) => u.symbol === text);
}

/** The text to search: without case, «m3» finds «m³», «uS» finds «µS». */
function searchKey(text: string): string {
  return text
    .toLowerCase()
    .replace(/³/g, "3")
    .replace(/²/g, "2")
    .replace(/₂/g, "2")
    .replace(/µ/g, "u")
    .replace(/°/g, "")
    .trim();
}

/** The groups with the units that match `query` (in the symbol or in the
 *  group name of `lang`). An empty query gives all the groups. */
export function searchUnits(query: string, lang: string): UnitGroup[] {
  const q = searchKey(query);
  if (!q) return [...UNIT_GROUPS];
  const out: UnitGroup[] = [];
  for (const g of UNIT_GROUPS) {
    const name = searchKey(lang === "it" ? g.it : g.en);
    const units = name.includes(q) ? g.units : g.units.filter((u) => searchKey(u.symbol).includes(q));
    if (units.length > 0) out.push({ ...g, units });
  }
  return out;
}

/** The name of a group in `lang` (Italian for «it», English for the others). */
export function groupName(g: UnitGroup, lang: string): string {
  return lang === "it" ? g.it : g.en;
}
