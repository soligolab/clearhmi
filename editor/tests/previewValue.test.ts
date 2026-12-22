/** The preview of the value of a variable not created yet (phase 4 of
 *  docs/plans/2026-12-05-valori-live-dei-dispositivi.md): the same two steps
 *  the runtime does in `TagDb::ingest`, then the text of the viewers. */
import { describe, expect, it } from "vitest";
import { convertToType, previewValue, scaleToEng, valueText } from "@/config/sorgenti/previewValue";

describe("scaleToEng, as LinearScale::to_eng", () => {
  const s = { raw_min: 0, raw_max: 27648, eng_min: 0, eng_max: 100 };

  it("scales linearly", () => {
    expect(scaleToEng(13824, s)).toBe(50);
  });

  it("has no limits: a value out of the raw range goes on", () => {
    expect(scaleToEng(-27648, s)).toBe(-100);
  });

  it("does nothing without the four fields, or with raw_max equal to raw_min", () => {
    expect(scaleToEng(10, { raw_min: 0, raw_max: 10, eng_min: 0 })).toBe(10);
    expect(scaleToEng(10, { raw_min: 5, raw_max: 5, eng_min: 0, eng_max: 1 })).toBe(10);
  });

  it("does not change booleans and texts", () => {
    expect(scaleToEng(true, s)).toBe(true);
    expect(scaleToEng("ON", s)).toBe("ON");
  });
});

describe("convertToType, as TipoScalare::converti_lettura", () => {
  it("rounds a real on an integer type", () => {
    expect(convertToType(29.8, "i32")).toBe(30);
  });

  it("holds a value to the range of the type", () => {
    expect(convertToType(70000, "i16")).toBe(32767);
    expect(convertToType(-5, "u16")).toBe(0);
  });

  it("keeps a real on a real type, and the legacy names stay reals", () => {
    expect(convertToType(29.8, "f32")).toBe(29.8);
    expect(convertToType(29.8, "float")).toBe(29.8);
  });
});

describe("previewValue and valueText", () => {
  it("scales, then converts: 0-27648 → 0-100 on an i16", () => {
    expect(previewValue(10000, { data_type: "i16", raw_min: 0, raw_max: 27648, eng_min: 0, eng_max: 100 })).toBe(36);
  });

  it("shows the label of an integer value first", () => {
    expect(valueText(2, { value_labels: { "2": "BLUE" }, unit: "x" })).toBe("BLUE");
  });

  it("otherwise the decimals and the unit", () => {
    expect(valueText(21.456, { decimals: 1, unit: "°C" })).toBe("21.5 °C");
  });
});
