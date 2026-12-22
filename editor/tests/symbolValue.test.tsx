// The value written in a symbol (plan docs/archive/2026-11-29-valore-nei-simboli.md):
// the web side. What the value says is in the shared cases
// (`tests/fixtures/symbol-pieces.json`, `texts`), checked by symbolBehaviour.test.ts.
import { describe, expect, it } from "vitest";
import { render } from "@testing-library/react";
import { partsWithTagDefaults } from "../src/symbols/lib/libreria";
import { ValueSvg } from "../src/symbols/lib/SimboloLib";
import { addInput } from "../src/symbols/editor/model";
import { sheetProblems } from "../src/symbols/editor/SymbolSheetCard";
import type { DescrizioneSimbolo } from "../src/types";
import type { SymbolSheet } from "../src/types/ai";

const part = {
  id: "power", kind: "value" as const, x: 40, y: 30, w: 80, h: 20, font: "segmenti7", color: "#ef4444", align: "right" as const,
};

describe("the value written in a symbol", () => {
  it("takes unit and decimals from the tag, keeps its own, and is the same object when nothing changes", () => {
    const tags: Record<string, { unit?: string; decimals?: number }> = { tv: { unit: "W", decimals: 0 }, t: { unit: "°C", decimals: 1 } };
    const legami = { power: { tag: "tv" }, room: { tag: "t", decimals: 2 }, on: { value: 1 } };
    const out = partsWithTagDefaults(legami, (t) => tags[t]);
    expect(out).toEqual({ power: { tag: "tv", unit: "W", decimals: 0 }, room: { tag: "t", decimals: 2, unit: "°C" }, on: { value: 1 } });
    const none = { on: { value: 1 } };
    expect(partsWithTagDefaults(none, (t) => tags[t])).toBe(none);
  });

  it("draws the number in its font and the unit smaller in Sans, at the side it is aligned to", () => {
    const { container } = render(
      <svg><ValueSvg p={part} v={{ text: "252", unit: "W", visible: true }} prefisso="t1" /></svg>,
    );
    const text = container.querySelector("text")!;
    expect(text.textContent).toBe("252W");
    expect(text.getAttribute("text-anchor")).toBe("end");
    expect(text.getAttribute("x")).toBe("120");
    expect(text.getAttribute("fill")).toBe("#ef4444");
    expect(text.getAttribute("font-size")).toBe("16");
    expect(text.getAttribute("font-family")).toContain("HMI Segmenti 7");
    const unit = text.querySelector("tspan")!;
    expect(unit.getAttribute("font-size")).toBe("8");
    expect(unit.getAttribute("font-family")).toContain("HMI Sans");
    expect(container.querySelector("clipPath")?.id).toBe("t1-value-power");
  });

  it("hides when its condition is false; with no value it writes -- unless it has a condition", () => {
    const hidden = render(<svg><ValueSvg p={part} v={{ text: "252", unit: "W", visible: false }} prefisso="t2" /></svg>);
    expect(hidden.container.querySelector("text")).toBeNull();
    const plain = render(<svg><ValueSvg p={part} v={undefined} prefisso="t3" /></svg>);
    expect(plain.container.querySelector("text")?.textContent).toBe("--");
    const cond = { ...part, show_when: { input: "on", op: "eq" as const, value: 1 } };
    const none = render(<svg><ValueSvg p={cond} v={undefined} prefisso="t4" /></svg>);
    expect(none.container.querySelector("text")).toBeNull();
  });

  it("is added in the editor as a part with its box and a still layer after it, without shapes", () => {
    const d: DescrizioneSimbolo = { slug: "tv-set", w: 160, h: 100, tipo: "project", body: "body-pump", it: "TV", en: "TV",
      ops: [{ op: "corpo" }, { op: "forma", tag: "rect", geo: { x: 0, y: 0, width: 160, height: 100 } }] } as DescrizioneSimbolo;
    const r = addInput(d, "value", "power")!;
    expect(r.at).toBe(2);
    expect(r.d.ops.slice(2)).toEqual([
      { op: "parte", id: "power", kind: "value", geo: { x: 32, y: 40, w: 96, h: 20, color: "#ffffff" } },
      { op: "statico" },
    ]);
  });

  it("a value of the sheet on an input that is not there keeps the card from being confirmed", () => {
    const s: SymbolSheet = {
      name: "TV", size: { w: 160, h: 100 }, style: "photo", inputs: [{ id: "consumo", type: "number" }],
      parts: [], ports: [], effects: [],
      values: [{ input: "consumo", x: 0, y: 0, w: 10, h: 10, show_when: { input: "accesa", op: "eq", value: 1 } }],
    };
    expect(sheetProblems(s)).toEqual(["accesa"]);
    expect(sheetProblems({ ...s, inputs: [...s.inputs, { id: "accesa", type: "bool" }] })).toEqual([]);
  });
});
