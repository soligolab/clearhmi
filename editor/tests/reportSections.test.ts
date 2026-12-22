/** The rules of the sections of a report (phase R4, 15-12-2026). */
import { describe, expect, it } from "vitest";
import {
  MEASURES, SECTION_TYPES, moveItem, needsThreshold, newSection, sectionTags, sectionsFromLegacy,
} from "../src/config/schede/reportSections";
import it_ from "../src/i18n/it.json";
import en from "../src/i18n/en.json";

describe("the sections of a report", () => {
  it("a report without sections becomes its three tables, like in the runtime", () => {
    expect(sectionsFromLegacy({ id: "r", tags: ["a", "b"], intervallo_min: 30 })).toEqual([
      { type: "statistics", tags: ["a", "b"] },
      { type: "table", tags: ["a", "b"], interval_min: 30 },
      { type: "alarms" },
    ]);
    // Alarms off: no alarms section. No step: the table has the step of the period.
    expect(sectionsFromLegacy({ id: "r", tags: ["a"], allarmi: false })).toEqual([
      { type: "statistics", tags: ["a"] },
      { type: "table", tags: ["a"] },
    ]);
  });

  it("a new section of each type is complete for the model", () => {
    for (const type of SECTION_TYPES) expect(newSection(type).type).toBe(type);
    expect(newSection("summary")).toEqual({ type: "summary", rows: [] });
    expect(newSection("text")).toEqual({ type: "text", text: "" });
  });

  it("an item moves one place and the ends stay", () => {
    expect(moveItem(["a", "b", "c"], 0, 1)).toEqual(["b", "a", "c"]);
    expect(moveItem(["a", "b", "c"], 2, -1)).toEqual(["a", "c", "b"]);
    const l = ["a", "b"];
    expect(moveItem(l, 0, -1)).toBe(l);
    expect(moveItem(l, 1, 1)).toBe(l);
  });

  it("only the two threshold measures ask for a threshold", () => {
    expect(MEASURES.filter(needsThreshold)).toEqual(["time_above", "time_below"]);
  });

  it("the tags of a section", () => {
    expect(sectionTags({ type: "summary", rows: [{ tag: "a", measure: "max" }, { tag: "b", measure: "min" }] })).toEqual(["a", "b"]);
    expect(sectionTags({ type: "chart", tags: ["c"] })).toEqual(["c"]);
    expect(sectionTags({ type: "energy" })).toEqual([]);
  });

  it("each type and each measure has its name in the two languages", () => {
    for (const lang of [it_, en]) {
      const r = lang.reportTab as { sezioni: Record<string, string>; misure: Record<string, string> };
      expect(Object.keys(r.sezioni).sort()).toEqual([...SECTION_TYPES].sort());
      expect(Object.keys(r.misure).sort()).toEqual([...MEASURES].sort());
    }
  });
});
