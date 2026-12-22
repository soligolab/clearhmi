// The inputs of a derived tag that are not tags (04-12-2026, plan
// docs/archive/2026-11-29-calcolati-con-ingressi-inesistenti.md, decision 3):
// the Tags tab marks such a derived tag, which is Bad on the panel and a
// warning of the validator.
//
// `espressioneLegge` is the twin of `expression_reads` in
// `hmi-pyscript/src/lib.rs`: the names read as `tags["x"]`, `tags['x']` and
// `tags.get("x")`, with `#` comments left out; null when the expression also
// reads tags in another way (a name in a variable, a loop over `tags`), which
// nobody can check before it runs.
import type { TagDef, TypeDef } from "@/types";
import { foglieDelProgetto } from "./forma";

/** The text with its `#` comments blanked out; strings stay whole. */
function senzaCommenti(expr: string): string {
  if (!expr.includes("#")) return expr;
  const out = expr.split("");
  let quote: { q: string; triple: boolean } | null = null;
  let i = 0;
  while (i < expr.length) {
    const c = expr[i];
    if (quote) {
      if (c === "\\") { i += 2; continue; }
      if (c === "\n" && !quote.triple) quote = null;
      else if (c === quote.q && (!quote.triple || expr.startsWith(quote.q.repeat(3), i))) {
        const triple = quote.triple;
        quote = null;
        if (triple) { i += 3; continue; }
      }
      i += 1;
    } else if (c === "#") {
      while (i < expr.length && expr[i] !== "\n") { out[i] = " "; i += 1; }
    } else if (c === "'" || c === '"') {
      const triple = expr.startsWith(c.repeat(3), i);
      quote = { q: c, triple };
      i += triple ? 3 : 1;
    } else {
      i += 1;
    }
  }
  return out.join("");
}

const PAROLA = /[A-Za-z0-9_]/;

/** The tags an expression reads by name, or null when it reads them also in
 *  a way that can't be followed before it runs. */
export function espressioneLegge(espressione: string): string[] | null {
  const expr = senzaCommenti(espressione);
  const letti: string[] = [];
  let usi = 0;
  let i = 0;
  for (;;) {
    const at = expr.indexOf("tags", i);
    if (at < 0) break;
    i = at + 4;
    if ((at > 0 && PAROLA.test(expr[at - 1])) || (i < expr.length && PAROLA.test(expr[i]))) continue;
    usi += 1;
    let resto = expr.slice(i).trimStart();
    if (resto.startsWith("[")) resto = resto.slice(1);
    else if (resto.startsWith(".get(")) resto = resto.slice(5);
    else continue;
    resto = resto.trimStart();
    const q = resto[0];
    if (q !== '"' && q !== "'") continue;
    const fine = resto.indexOf(q, 1);
    if (fine < 0) continue;
    letti.push(resto.slice(1, fine));
  }
  return letti.length === usi ? letti : null;
}

/** For every derived tag, the names it reads that are not tags (its own id
 *  apart: its previous value is state). Only the tags with at least one. */
export function ingressiMancanti(
  tags: readonly TagDef[],
  types: readonly TypeDef[] = [],
): Map<string, string[]> {
  const noti = new Set<string>(tags.map((t) => t.id));
  for (const f of foglieDelProgetto(tags, types)) noti.add(f.percorso);
  const out = new Map<string, string[]>();
  for (const t of tags) {
    if (!t.expression) continue;
    const letti = espressioneLegge(t.expression);
    if (!letti) continue;
    const mancanti = [...new Set(letti.filter((n) => n !== t.id && !n.includes("{") && !noti.has(n)))].sort();
    if (mancanti.length > 0) out.set(t.id, mancanti);
  }
  return out;
}
