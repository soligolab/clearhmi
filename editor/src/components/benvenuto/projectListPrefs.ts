/** The saved order and engine filter of the projects page (plan
 *  docs/plans/2026-12-13-quattro-semi-in-una-sessione.md, part 2).
 *
 *  One sort for the table and for the narrow list. It lives in the account
 *  preferences (`accountPreferences.ts`, keys `projectSort` and
 *  `projectEngine`) and in this browser, which is the only place when there is
 *  no account. The first time: the last opened project first.
 *
 *  The keys of before (`hmi.welcome.ordine`, `hmi.welcome.raggruppa`) are read
 *  once and removed. */
import { useSyncExternalStore } from "react";
import type { Sort, SortKey } from "@/components/benvenuto/projectTable";
import { SORT_KEYS } from "@/components/benvenuto/projectTable";

export type EngineFilter = "tutti" | "web" | "lvgl";
export type ProjectListPrefs = { sort: Sort; engine: EngineFilter };

export const DEFAULT_PROJECT_LIST: ProjectListPrefs = { sort: { key: "opened", dir: "desc" }, engine: "tutti" };

const KEY = "hmi.welcome.list";
const OLD_ORDER = "hmi.welcome.ordine";
const OLD_GROUP = "hmi.welcome.raggruppa";
/** The event of a change, for the account preferences and the page. */
export const PROJECT_LIST_EVENT = "hmi:project-list";

export function validSort(v: unknown): v is Sort {
  if (!v || typeof v !== "object") return false;
  const s = v as Record<string, unknown>;
  return (SORT_KEYS as readonly string[]).includes(s.key as string) && (s.dir === "asc" || s.dir === "desc");
}

export function validEngine(v: unknown): v is EngineFilter {
  return v === "tutti" || v === "web" || v === "lvgl";
}

/** The order of the select of before, as a sort. */
export function sortFromOldOrder(v: string | null): Sort | null {
  if (v === "nome") return { key: "name", dir: "asc" };
  if (v === "modifica") return { key: "saved", dir: "desc" };
  if (v === "apertura") return { key: "opened", dir: "desc" };
  return null;
}

let cache: ProjectListPrefs | null = null;

function readStorage(): ProjectListPrefs {
  try {
    const raw = localStorage.getItem(KEY);
    if (raw) {
      const v = JSON.parse(raw) as Record<string, unknown>;
      return {
        sort: validSort(v.sort) ? v.sort : DEFAULT_PROJECT_LIST.sort,
        engine: validEngine(v.engine) ? v.engine : DEFAULT_PROJECT_LIST.engine,
      };
    }
    const old = sortFromOldOrder(localStorage.getItem(OLD_ORDER));
    const prefs = { ...DEFAULT_PROJECT_LIST, sort: old ?? DEFAULT_PROJECT_LIST.sort };
    localStorage.removeItem(OLD_ORDER);
    localStorage.removeItem(OLD_GROUP);
    if (old) localStorage.setItem(KEY, JSON.stringify(prefs));
    return prefs;
  } catch {
    return DEFAULT_PROJECT_LIST;
  }
}

export function readProjectList(): ProjectListPrefs {
  return (cache ??= readStorage());
}

/** Saves a change in this browser and tells who listens (the account). */
export function writeProjectList(p: Partial<ProjectListPrefs>): void {
  const next = { ...readProjectList(), ...p };
  if (next.sort.key === readProjectList().sort.key && next.sort.dir === readProjectList().sort.dir
    && next.engine === readProjectList().engine) return;
  cache = next;
  try { localStorage.setItem(KEY, JSON.stringify(next)); } catch { /* private window */ }
  try { window.dispatchEvent(new Event(PROJECT_LIST_EVENT)); } catch { /* tests without a window */ }
}

/** For the tests: forget the cached value. */
export function resetProjectListCache(): void {
  cache = null;
}

export function useProjectList(): ProjectListPrefs {
  return useSyncExternalStore(
    (f) => {
      window.addEventListener(PROJECT_LIST_EVENT, f);
      return () => window.removeEventListener(PROJECT_LIST_EVENT, f);
    },
    readProjectList,
  );
}

/** The direction of the first click on a column: dates and numbers from the
 *  largest, texts from A (decision of the maintainer, 13-12-2026). */
export function firstDir(key: SortKey): "asc" | "desc" {
  return key === "name" || key === "engine" || key === "screen" || key === "company" || key === "version" ? "asc" : "desc";
}

/** A click on a column: the first gives `firstDir`, the next turns it. There is
 *  always a sort. */
export function clickSort(current: Sort, key: SortKey): Sort {
  if (current.key !== key) return { key, dir: firstDir(key) };
  return { key, dir: current.dir === "asc" ? "desc" : "asc" };
}
