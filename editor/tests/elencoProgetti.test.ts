/** The projects page: search, engine filter, one saved sort, and the split
 *  of the other companies' projects (plan 2026-12-13-quattro-semi-in-una-sessione,
 *  part 2: no more groups by technology, the company is a column). */
import { beforeEach, describe, expect, it } from "vitest";
import type { ProjectListEntry } from "../src/types";
import { filtraProgetti, piuAziende, senzaRaggruppare } from "../src/components/WelcomeScreen";
import { sortProjects } from "../src/components/benvenuto/projectTable";
import {
  clickSort, DEFAULT_PROJECT_LIST, firstDir, readProjectList, resetProjectListCache, sortFromOldOrder, writeProjectList,
} from "../src/components/benvenuto/projectListPrefs";

function voce(name: string, extra: Partial<ProjectListEntry> = {}): ProjectListEntry {
  return {
    name, riferimento: `-/${name}`, path: `/p/${name}`, external: false,
    last_opened_ms: null, last_modified_ms: 1000, has_project_yaml: true, ...extra,
  } as ProjectListEntry;
}
const nomi = (l: ProjectListEntry[]) => l.map((p) => p.name);

describe("filtraProgetti and the sort", () => {
  const elenco = [
    voce("pompe", { motore: "web", last_modified_ms: 3000, last_opened_ms: 50 }),
    voce("caldaia", { motore: "lvgl", last_modified_ms: 1000, azienda: "Rossi" }),
    voce("serra", { motore: "web", last_modified_ms: 2000, last_opened_ms: 90 }),
  ];
  it("the default is the last opened first, never opened last", () => {
    expect(DEFAULT_PROJECT_LIST.sort).toEqual({ key: "opened", dir: "desc" });
    expect(nomi(sortProjects(elenco, DEFAULT_PROJECT_LIST.sort))).toEqual(["serra", "pompe", "caldaia"]);
  });
  it("sorts by name and by last saved", () => {
    expect(nomi(sortProjects(elenco, { key: "name", dir: "asc" }))).toEqual(["caldaia", "pompe", "serra"]);
    expect(nomi(sortProjects(elenco, { key: "saved", dir: "desc" }))).toEqual(["pompe", "serra", "caldaia"]);
  });
  it("sorts by company, a project without company last", () => {
    const l = [voce("a"), voce("b", { azienda: "Verdi" }), voce("c", { azienda: "Bianchi" })];
    expect(nomi(sortProjects(l, { key: "company", dir: "asc" }))).toEqual(["c", "b", "a"]);
  });
  it("filters by engine", () => {
    expect(nomi(filtraProgetti(elenco, "", "lvgl"))).toEqual(["caldaia"]);
  });
  it("searches the name and the company, ignoring case", () => {
    expect(nomi(filtraProgetti(elenco, "POM", "tutti"))).toEqual(["pompe"]);
    expect(nomi(filtraProgetti(elenco, "rossi", "tutti"))).toEqual(["caldaia"]);
  });
  it("the company column only with more than one company", () => {
    expect(piuAziende([voce("a"), voce("b")])).toBe(false);
    expect(piuAziende(elenco)).toBe(true);
  });
});

describe("the first click and the next", () => {
  it("dates and numbers from the largest, texts from A", () => {
    expect(firstDir("opened")).toBe("desc");
    expect(firstDir("size")).toBe("desc");
    expect(firstDir("name")).toBe("asc");
    expect(firstDir("company")).toBe("asc");
  });
  it("a click on the same column turns the direction; there is always a sort", () => {
    const s = clickSort({ key: "opened", dir: "desc" }, "name");
    expect(s).toEqual({ key: "name", dir: "asc" });
    expect(clickSort(s, "name")).toEqual({ key: "name", dir: "desc" });
    expect(clickSort(clickSort(s, "name"), "name")).toEqual({ key: "name", dir: "asc" });
  });
});

describe("the saved sort", () => {
  beforeEach(() => { localStorage.clear(); resetProjectListCache(); });
  it("without anything saved: the default", () => {
    expect(readProjectList()).toEqual(DEFAULT_PROJECT_LIST);
  });
  it("reads the order of before once, and removes the old keys", () => {
    localStorage.setItem("hmi.welcome.ordine", "nome");
    localStorage.setItem("hmi.welcome.raggruppa", "1");
    expect(readProjectList().sort).toEqual({ key: "name", dir: "asc" });
    expect(localStorage.getItem("hmi.welcome.ordine")).toBeNull();
    expect(localStorage.getItem("hmi.welcome.raggruppa")).toBeNull();
    expect(sortFromOldOrder("modifica")).toEqual({ key: "saved", dir: "desc" });
  });
  it("a change is saved, with the engine filter, and tells who listens", () => {
    let told = 0;
    window.addEventListener("hmi:project-list", () => { told++; });
    writeProjectList({ sort: { key: "size", dir: "desc" }, engine: "lvgl" });
    resetProjectListCache();
    expect(readProjectList()).toEqual({ sort: { key: "size", dir: "desc" }, engine: "lvgl" });
    expect(told).toBe(1);
  });
  it("a value not valid in the browser gives the default", () => {
    localStorage.setItem("hmi.welcome.list", JSON.stringify({ sort: { key: "boh", dir: "up" }, engine: "x" }));
    expect(readProjectList()).toEqual(DEFAULT_PROJECT_LIST);
  });
});

describe("senzaRaggruppare", () => {
  it("keeps other companies' projects apart", () => {
    const g = senzaRaggruppare([voce("a"), voce("b", { altra_azienda: true }), voce("c")]);
    expect(g.map((x) => [x.altra, nomi(x.elenco)])).toEqual([[false, ["a", "c"]], [true, ["b"]]]);
  });
  it("returns no group for an empty list", () => {
    expect(senzaRaggruppare([])).toEqual([]);
  });
});
