/** The test values of a symbol: the «Try» tab and the states of the
 *  assistant's proposal (plan docs/archive/2026-12-01-assistente-pipe-e-foglie.md,
 *  phase A2, points 2 and 4). */
import { describe, it, expect } from "vitest";
import type { DescrizioneSimbolo } from "../src/types";
import type { SimboloLib } from "../src/symbols/lib/manifest";
import { proposalStates, signalTestValue, tryPartValues } from "../src/symbols/editor/tryValues";

/** The «Televisore» of 30-11-2026: a photo signal `accesa`, a lamp, and a
 *  power value shown while `accesa eq 1`. */
const tv = {
  slug: "televisore", w: 120, h: 80,
  ops: [
    { op: "parte", id: "accesa", kind: "signal", geo: { entries: [{ image: "on.jpg", value_min: 0.5 }] } },
    { op: "parte", id: "lamp-spia", kind: "lamp" },
    { op: "parte", id: "potenza", kind: "value" },
  ],
} as unknown as DescrizioneSimbolo;
const voce = {
  parts: [{ id: "potenza", kind: "value", x: 0, y: 0, w: 40, h: 10, show_when: { input: "accesa", op: "eq", value: 1 } }],
} as unknown as SimboloLib;

describe("signalTestValue", () => {
  it("gives a value that matches the entry", () => {
    expect(signalTestValue({ value_min: 0.5 })).toBe(1);
    expect(signalTestValue({ value_min: 2 })).toBe(2);
    expect(signalTestValue({ value_max: 0.5 })).toBe(0);
    expect(signalTestValue({ value_max: 1 })).toBe(0);
    expect(signalTestValue({ value_min: 0, value_max: 100 })).toBe(50);
    expect(signalTestValue({ value: "run" })).toBe("run");
    expect(signalTestValue({})).toBeUndefined();
  });
});

describe("tryPartValues", () => {
  const base = { state: "drawn" as const, level: 0.6, spin: false };

  it("shows a value whose condition follows the chosen photo of a signal", () => {
    // Entry 0 («acceso») is chosen: its test value is 1, so `accesa eq 1` holds.
    const v = tryPartValues(tv, voce, { ...base, parts: { accesa: 0, potenza: 189 } });
    expect(v.accesa).toEqual({ entry: 0 });
    expect(v.potenza).toEqual({ text: "189", unit: null, visible: true });
  });

  it("hides it as drawn, when no entry is chosen", () => {
    const v = tryPartValues(tv, voce, { ...base, parts: { accesa: -1, potenza: 189 } });
    expect(v.accesa).toEqual({ entry: null });
    expect(v.potenza).toMatchObject({ visible: false });
  });
});

describe("proposalStates", () => {
  it("gives off and on, with the signal on its matching entry", () => {
    const s = proposalStates(tv);
    expect(s.map((x) => x.key)).toEqual(["off", "on"]);
    expect(s[0].s.parts).toEqual({ accesa: -1, "lamp-spia": false, potenza: 0 });
    expect(s[1].s.parts).toEqual({ accesa: 0, "lamp-spia": true, potenza: 100 });
    expect(tryPartValues(tv, voce, s[1].s).potenza).toMatchObject({ visible: true });
    expect(tryPartValues(tv, voce, s[0].s).potenza).toMatchObject({ visible: false });
  });

  it("adds half for a part that moves by fraction", () => {
    const gauge = { slug: "g", w: 40, h: 40, ops: [{ op: "parte", id: "needle", kind: "needle" }] } as unknown as DescrizioneSimbolo;
    const s = proposalStates(gauge);
    expect(s.map((x) => x.key)).toEqual(["off", "half", "on"]);
    expect(s[1].s.parts.needle).toBe(0.5);
  });
});

describe("a part that follows another input (phase A2b)", () => {
  /** The «Televisore» as it should be: the two lamps light with `accesa`. */
  const tv2 = {
    slug: "televisore", w: 120, h: 80,
    ops: [
      { op: "parte", id: "accesa", kind: "signal", geo: { entries: [{ image: "on.jpg", value_min: 0.5 }] } },
      { op: "parte", id: "lamp-screen", kind: "lamp", geo: { input: "accesa" } },
      { op: "parte", id: "lamp-led", kind: "lamp", geo: { input: "accesa" } },
    ],
  } as unknown as DescrizioneSimbolo;

  it("takes the value of the input it follows", () => {
    const on = tryPartValues(tv2, undefined, { state: "drawn", level: 0, spin: false, parts: { accesa: 0 } });
    expect(on["lamp-screen"]).toEqual({ accesa: true });
    expect(on["lamp-led"]).toEqual({ accesa: true });
    const off = tryPartValues(tv2, undefined, { state: "drawn", level: 0, spin: false, parts: { accesa: -1 } });
    expect(off["lamp-screen"]).toEqual({ accesa: false });
  });

  it("follows the states of the proposal too", () => {
    const [off, on] = proposalStates(tv2);
    expect(tryPartValues(tv2, undefined, off.s)["lamp-led"]).toEqual({ accesa: false });
    expect(tryPartValues(tv2, undefined, on.s)["lamp-led"]).toEqual({ accesa: true });
  });
});
