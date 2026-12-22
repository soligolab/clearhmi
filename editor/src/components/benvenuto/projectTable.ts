/** Sorting and per-column filtering of the project table (07-12-2026). */
import type { ProjectListEntry } from "@/types";

export const SORT_KEYS = ["name", "saved", "opened", "company", "version", "engine", "screen", "tags", "sources", "size"] as const;
export type SortKey = (typeof SORT_KEYS)[number];
export type Sort = { key: SortKey; dir: "asc" | "desc" };

/** The filters of the columns that have no filter of their own in the page.
 *  The name and the engine use the state of the search and of the engine
 *  filter, so one value has one place. */
export type ColumnFilters = { saved: string; opened: string; company: string; version: string; screen: string; tags: string; sources: string; size: string };
export const NO_FILTERS: ColumnFilters = { saved: "", opened: "", company: "", version: "", screen: "", tags: "", sources: "", size: "" };

export function formatSize(bytes: number | undefined): string {
  if (bytes === undefined) return "—";
  if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  if (bytes < 1024 ** 3) return `${(bytes / 1024 ** 2).toFixed(1)} MB`;
  return `${(bytes / 1024 ** 3).toFixed(1)} GB`;
}

/** A numeric filter: `10` means «at least 10», `<10` means «less than 10».
 *  An empty or unreadable text filters nothing. A project without the number
 *  does not pass a filter that is set. */
export function matchesNumber(value: number | undefined, text: string): boolean {
  const m = text.trim().replace(",", ".").match(/^([<>]?)=?\s*(\d+(?:\.\d+)?)$/);
  if (!m) return true;
  if (value === undefined) return false;
  const n = Number(m[2]);
  return m[1] === "<" ? value < n : m[1] === ">" ? value > n : value >= n;
}

export function filterColumns(list: ProjectListEntry[], f: ColumnFilters, date: (ms: number | null) => string): ProjectListEntry[] {
  const has = (value: string, text: string) => value.toLowerCase().includes(text.trim().toLowerCase());
  return list.filter((p) =>
    (!f.saved.trim() || has(date(p.last_modified_ms), f.saved))
    && (!f.opened.trim() || has(date(p.last_opened_ms), f.opened))
    && (!f.company.trim() || has(p.azienda ?? "", f.company))
    && (!f.version.trim() || has(p.version ?? "", f.version.replace(/^v/i, "")))
    && (!f.screen || (p.risoluzione ?? "") === f.screen)
    && matchesNumber(p.tag_count, f.tags)
    && matchesNumber(p.source_count, f.sources)
    && matchesNumber(p.size_bytes === undefined ? undefined : p.size_bytes / 1024 ** 2, f.size));
}

/** The screen sizes in the list, for the choice of that column. */
export function screensOf(list: ProjectListEntry[]): string[] {
  return [...new Set(list.map((p) => p.risoluzione).filter((r): r is string => !!r))]
    .sort((a, b) => a.localeCompare(b, undefined, { numeric: true }));
}

/** A project without the value goes last, in both directions: a project never
 *  opened is at the bottom of «Opened». */
export function sortProjects(list: ProjectListEntry[], sort: Sort | null): ProjectListEntry[] {
  if (!sort) return list;
  const value = (p: ProjectListEntry): string | number | undefined => ({
    name: p.name,
    saved: p.last_modified_ms ?? undefined,
    opened: p.last_opened_ms ?? undefined,
    company: p.azienda,
    version: p.version,
    engine: p.motore ?? undefined,
    screen: p.risoluzione ?? undefined,
    tags: p.tag_count,
    sources: p.source_count,
    size: p.size_bytes,
  })[sort.key];
  const way = sort.dir === "asc" ? 1 : -1;
  return [...list].sort((a, b) => {
    const x = value(a), y = value(b);
    if (x === undefined || y === undefined) return x === y ? 0 : x === undefined ? 1 : -1;
    const d = typeof x === "number" && typeof y === "number" ? x - y : String(x).localeCompare(String(y), undefined, { numeric: true });
    return d * way || a.name.localeCompare(b.name);
  });
}
