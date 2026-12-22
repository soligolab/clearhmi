// The test values of a symbol: the «Try» tab of the symbol editor, and the
// states the assistant's proposal shows before «Apply» (plan
// docs/archive/2026-12-01-assistente-pipe-e-foglie.md, phase A2, points 2 and 4).
//
// A signal part is tried by choosing one of its entries. The effects and the
// values that follow that input compare a number, not the index of the entry:
// the entry becomes a value that matches it. Before (30-11-2026, «Televisore»)
// the index went to the conditions, so `accesa eq 1` never held on the photo
// «acceso» (entry 0), and the power value stayed hidden in the editor.

import type { DescrizioneSimbolo } from "@/types";
import type { SignalEntry, SimboloLib } from "@/symbols/lib/manifest";
import { signalEntry } from "@/symbols/lib/behaviour";
import { signalValue, valoriParti, type ValoreParte } from "@/symbols/lib/libreria";
import type { ParteLegata } from "@/types";
import { inputs, type Op, type SymbolInput } from "./model";

/** What the «Try» tab sets. `parts`: per part or input id, a number or a
 *  boolean; for a signal, the index of its entry (-1 = as drawn). */
export interface TryState {
  state: "drawn" | "off" | "on" | "alarm";
  level: number;
  spin: boolean;
  parts: Record<string, number | boolean>;
  /** For a signal with `blend`: the value of its input, set with the slider.
   *  It wins over the entry in `parts`, and shows the two photos mixed. */
  values?: Record<string, number>;
}

/** The entries of the signal part declared at `op`. */
export function signalEntries(d: DescrizioneSimbolo, op: number): SignalEntry[] {
  const g = (d.ops[op] as Op | undefined)?.geo as Record<string, unknown> | undefined;
  return Array.isArray(g?.entries) ? (g.entries as SignalEntry[]) : [];
}

/** Whether the signal part declared at `op` blends its photos. */
export function signalBlends(d: DescrizioneSimbolo, op: number): boolean {
  const g = (d.ops[op] as Op | undefined)?.geo as Record<string, unknown> | undefined;
  return g?.blend === true;
}

/** The span of the slider of a signal with `blend`: from the lowest minimum
 *  to the highest maximum of its entries with both ends. `null` without one. */
export function blendSpan(entries: SignalEntry[]): [number, number] | null {
  const closed = entries.filter((e) => e.value_min !== undefined && e.value_max !== undefined);
  if (closed.length === 0) return null;
  return [Math.min(...closed.map((e) => e.value_min!)), Math.max(...closed.map((e) => e.value_max!))];
}

/** The input the part declared at `op` follows (`geo.input`, phase A2b), or
 *  `undefined` when it follows its own id. */
export function partInput(d: DescrizioneSimbolo, op: number): string | undefined {
  const g = (d.ops[op] as Op | undefined)?.geo as Record<string, unknown> | undefined;
  return typeof g?.input === "string" && g.input ? g.input : undefined;
}

/** A value that matches `e` (the rule of `signalEntry`: `min <= v < max`).
 *  A range gives its middle; only a minimum, the first whole number from it
 *  (0.5 → 1, as a bool tag gives); only a maximum, the last whole number
 *  under it (0.5 → 0). */
export function signalTestValue(e: SignalEntry): boolean | number | string | undefined {
  const { value_min: min, value_max: max } = e;
  if (min !== undefined && max !== undefined) return (min + max) / 2;
  if (min !== undefined) return Math.ceil(min);
  if (max !== undefined) return Math.ceil(max) - 1;
  return e.value;
}

/** The values of the live parts for `s`, as a page would draw them. */
export function tryPartValues(d: DescrizioneSimbolo, voce: SimboloLib | undefined, s: TryState): Record<string, ValoreParte> {
  const ins = inputs(d).filter((i) => i.kind !== "state");
  const bindings = tryBindings(d, ins, s);
  const out: Record<string, ValoreParte> = {};
  for (const p of ins) {
    // A part that follows another input (phase A2b) takes that input's value,
    // as a page gives it; its own control is not shown.
    const follows = partInput(d, p.op);
    if (follows) {
      const v = bindings[follows]?.value;
      if (p.kind === "needle") out[p.id] = { frazione: typeof v === "number" ? v : 0.5 };
      else if (p.kind === "lever") out[p.id] = { aperta: v === undefined ? null : !!v };
      else if (p.kind === "lamp") out[p.id] = { accesa: !!v };
      else if (p.kind === "slide") out[p.id] = { frazione: typeof v === "number" ? v : 0 };
      else if (p.kind === "vibrate" || p.kind === "pulse") out[p.id] = { active: !!v };
      else if (p.kind === "signal") out[p.id] = signalValue(signalEntries(d, p.op), signalBlends(d, p.op), v);
      continue;
    }
    const v = s.parts[p.id];
    if (p.kind === "needle") out[p.id] = { frazione: typeof v === "number" ? v : 0.5 };
    else if (p.kind === "lever") out[p.id] = { aperta: v === undefined ? null : !!v };
    else if (p.kind === "lamp") out[p.id] = { accesa: !!v };
    else if (p.kind === "slide") out[p.id] = { frazione: typeof v === "number" ? v : 0 };
    else if (p.kind === "vibrate" || p.kind === "pulse") out[p.id] = { active: !!v };
    else if (p.kind === "signal") {
      const n = signalBlends(d, p.op) ? s.values?.[p.id] : undefined;
      out[p.id] = n !== undefined ? signalValue(signalEntries(d, p.op), true, n)
        : { entry: typeof v === "number" && v >= 0 ? v : null };
    }
  }
  // The effects and the values follow their input's test value (22-11-2026;
  // the values: plan 2026-11-29-valore-nei-simboli), as on a page.
  if (voce) {
    const fx = voce.parts.filter((p) => p.kind === "glow" || p.kind === "bubbles" || p.kind === "smoke" || p.kind === "flame" || p.kind === "value");
    Object.assign(out, valoriParti(fx, bindings, () => undefined));
  }
  return out;
}

/** The bindings a page would give for `s`: a signal gives a value of its
 *  chosen entry, «as drawn» gives none. */
function tryBindings(d: DescrizioneSimbolo, ins: SymbolInput[], s: TryState): Record<string, ParteLegata> {
  const out: Record<string, ParteLegata> = {};
  const tried: Record<string, number | boolean> = { ...s.parts };
  for (const id of Object.keys(s.values ?? {})) if (!(id in tried)) tried[id] = -1;
  for (const [id, v] of Object.entries(tried)) {
    const p = ins.find((i) => i.id === id);
    if (p?.kind !== "signal") {
      out[id] = { value: v };
      continue;
    }
    const e = typeof v === "number" && v >= 0 ? signalEntries(d, p.op)[v] : undefined;
    const n = signalBlends(d, p.op) ? s.values?.[id] : undefined;
    const value = n !== undefined ? n : e ? signalTestValue(e) : undefined;
    if (value !== undefined) out[id] = { value };
  }
  return out;
}

/** The states the assistant's proposal shows (T5): off and on always, half
 *  when a part moves by fraction (needle, slide, level). */
export type ProposalStateKey = "off" | "on" | "half";

export function proposalStates(d: DescrizioneSimbolo): { key: ProposalStateKey; s: TryState }[] {
  const ins = inputs(d).filter((i) => i.kind !== "state");
  const at = (key: ProposalStateKey): TryState => {
    const on = key !== "off";
    const fraction = key === "off" ? 0 : key === "on" ? 1 : 0.5;
    const parts: Record<string, number | boolean> = {};
    for (const p of ins) {
      if (p.kind === "lamp" || p.kind === "lever" || p.kind === "vibrate" || p.kind === "pulse") parts[p.id] = on;
      else if (p.kind === "needle" || p.kind === "slide") parts[p.id] = fraction;
      else if (p.kind === "input") parts[p.id] = on ? 1 : 0;
      // A value shows a number of its own: 0, 50, 100.
      else if (p.kind === "value") parts[p.id] = fraction * 100;
      else if (p.kind === "signal") parts[p.id] = signalEntry(signalEntries(d, p.op), on ? 1 : 0) ?? -1;
    }
    return { state: on ? "on" : "off", level: fraction, spin: on, parts };
  };
  const half = ins.some((p) => p.kind === "needle" || p.kind === "slide" || p.kind === "level");
  return (half ? (["off", "half", "on"] as const) : (["off", "on"] as const)).map((key) => ({ key, s: at(key) }));
}
