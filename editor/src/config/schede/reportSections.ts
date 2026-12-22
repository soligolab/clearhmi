/** The rules of the sections of a report, without the interface (phase R4,
 *  15-12-2026; plan `docs/archive/2026-12-15-report-a-sezioni.md`).
 *
 *  The form of the IDE and its tests use these functions. The model is in
 *  `hmi_core::ReportSection`; `sectionsFromLegacy` is the twin of
 *  `ReportDef::effective_sections`. */
import type { ReportDef, ReportMeasure, ReportSection } from "@/types";

export const SECTION_TYPES = ["summary", "chart", "statistics", "table", "energy", "alarms", "text"] as const;
export type SectionType = (typeof SECTION_TYPES)[number];

export const MEASURES: ReportMeasure[] = [
  "min", "max", "mean", "last", "consumption", "max_with_time", "min_with_time",
  "time_above", "time_below", "time_on", "daily_max",
];

/** A chart draws at most this number of series: more tags give more charts. */
export const MAX_CHART_SERIES = 8;

/** These measures compare the value with a threshold. */
export function needsThreshold(m: ReportMeasure): boolean {
  return m === "time_above" || m === "time_below";
}

/** An empty section of the given type. */
export function newSection(type: SectionType): ReportSection {
  switch (type) {
    case "summary": return { type, rows: [] };
    case "chart": return { type, tags: [] };
    case "statistics": return { type, tags: [] };
    case "table": return { type, tags: [] };
    case "energy": return { type };
    case "alarms": return { type };
    case "text": return { type, text: "" };
  }
}

/** The sections that a report without `sections` has: the statistics of its
 *  tags, their trend table, and the alarms when they are on. */
export function sectionsFromLegacy(def: ReportDef): ReportSection[] {
  const out: ReportSection[] = [
    { type: "statistics", tags: [...def.tags] },
    def.intervallo_min != null
      ? { type: "table", tags: [...def.tags], interval_min: def.intervallo_min }
      : { type: "table", tags: [...def.tags] },
  ];
  if (def.allarmi !== false) out.push({ type: "alarms" });
  return out;
}

/** Moves the item `i` one place up (`-1`) or down (`+1`). The ends stay. */
export function moveItem<T>(list: T[], i: number, dir: -1 | 1): T[] {
  const j = i + dir;
  if (i < 0 || i >= list.length || j < 0 || j >= list.length) return list;
  const out = [...list];
  [out[i], out[j]] = [out[j], out[i]];
  return out;
}

/** The tags of a section: empty for the sections that read no tag. */
export function sectionTags(s: ReportSection): string[] {
  switch (s.type) {
    case "summary": return s.rows.map((r) => r.tag);
    case "chart":
    case "statistics":
    case "table": return s.tags;
    default: return [];
  }
}
