import { describe, expect, it } from "vitest";
import { filterColumns, formatSize, matchesNumber, NO_FILTERS, screensOf, sortProjects } from "../src/components/benvenuto/projectTable";
import type { ProjectListEntry } from "../src/types";

const p = (name: string, extra: Partial<ProjectListEntry> = {}) =>
  ({ name, last_modified_ms: null, ...extra }) as ProjectListEntry;
const names = (l: ProjectListEntry[]) => l.map((x) => x.name);

describe("project table", () => {
  const list = [
    p("b", { tag_count: 5, version: "1.10.0", risoluzione: "800×480" }),
    p("a", { tag_count: 40, version: "1.2.0", risoluzione: "1280×800", size_bytes: 3 * 1024 ** 2 }),
    p("c"),
  ];

  it("sorts numbers and versions, and keeps a missing value last both ways", () => {
    expect(names(sortProjects(list, { key: "tags", dir: "asc" }))).toEqual(["b", "a", "c"]);
    expect(names(sortProjects(list, { key: "tags", dir: "desc" }))).toEqual(["a", "b", "c"]);
    expect(names(sortProjects(list, { key: "version", dir: "asc" }))).toEqual(["a", "b", "c"]);
    expect(names(sortProjects(list, null))).toEqual(["b", "a", "c"]);
  });

  it("reads a numeric filter as «at least», or with < and >", () => {
    expect(matchesNumber(10, "10")).toBe(true);
    expect(matchesNumber(9, "10")).toBe(false);
    expect(matchesNumber(9, "<10")).toBe(true);
    expect(matchesNumber(10, ">10")).toBe(false);
    expect(matchesNumber(undefined, "1")).toBe(false);
    expect(matchesNumber(undefined, "")).toBe(true);
    expect(matchesNumber(3, "abc")).toBe(true);
  });

  it("filters by column, size in MB", () => {
    const date = () => "07/12/2026";
    expect(names(filterColumns(list, { ...NO_FILTERS, version: "v1.2" }, date))).toEqual(["a"]);
    expect(names(filterColumns(list, { ...NO_FILTERS, screen: "800×480" }, date))).toEqual(["b"]);
    expect(names(filterColumns(list, { ...NO_FILTERS, size: "2" }, date))).toEqual(["a"]);
  });

  it("offers the screen sizes once, and writes a size a person can read", () => {
    expect(screensOf(list)).toEqual(["800×480", "1280×800"]);
    expect(formatSize(2048)).toBe("2 KB");
    expect(formatSize(3 * 1024 ** 2)).toBe("3.0 MB");
    expect(formatSize(undefined)).toBe("—");
  });
});
