// The text forms of `array_start` and `value_labels`, for the fields of the
// Tags and Types tabs (phase 2a LogicLab, 01-12-2026).

/** `[5, 1]` → `5,1`. */
export function testoInizi(a: number[] | undefined): string {
  return a?.join(",") ?? "";
}

/** `5,1` → `[5, 1]`; empty, or a value that is not an integer ≥ 0 → undefined. */
export function leggiInizi(t: string): number[] | undefined {
  const v = t.split(",").map((x) => x.trim()).filter(Boolean).map(Number);
  if (v.length === 0 || v.some((n) => !Number.isInteger(n) || n < 0)) return undefined;
  // All zero is the same as no start.
  return v.every((n) => n === 0) ? undefined : v;
}

/** `{0: "RED", 2: "BLUE"}` → `0=RED, 2=BLUE`. */
export function testoEtichette(l: Record<string, string> | undefined): string {
  if (!l) return "";
  return Object.entries(l)
    .sort(([a], [b]) => Number(a) - Number(b))
    .map(([k, v]) => `${k}=${v}`)
    .join(", ");
}

/** `0=RED, 2=BLUE` → `{0: "RED", 2: "BLUE"}`. A piece without `=`, or with a
 *  key that is not an integer, is left out; nothing left → undefined. */
export function leggiEtichette(t: string): Record<string, string> | undefined {
  const out: Record<string, string> = {};
  for (const pezzo of t.split(",")) {
    const i = pezzo.indexOf("=");
    if (i < 0) continue;
    const k = Number(pezzo.slice(0, i).trim());
    const v = pezzo.slice(i + 1).trim();
    if (!Number.isInteger(k) || !v) continue;
    out[String(k)] = v;
  }
  return Object.keys(out).length ? out : undefined;
}
