// The discovery of a LogicLab PLC (phase 2a, session 3, 01-12-2026): the tree
// that `POST /api/logiclab/symbols` returns, and what «Link» creates from the
// chosen nodes — tags, types and the rows tag ↔ symbol of the source.
// Decisions of the maintainer: a structure becomes a structured tag with its
// type; the array indices are those of LogicLab (`array_start`); an enum is a
// number with the labels.

import type { LogicLabMapping, Membro, TagDef, TypeDef } from "@/types";

export interface NodoPlc {
  name: string;
  /** Path relative to the parent; the full symbol for a root. */
  rel: string;
  kind: "scalar" | "enum" | "struct" | "fb" | "array";
  iec: string;
  /** Bytes in memory. */
  size: number;
  sws?: string;
  unit?: string;
  labels?: Record<string, string>;
  dims?: [number, number][];
  elem?: NodoPlc;
  children?: NodoPlc[];
  type_name?: string;
  group?: string;
  system?: boolean;
}

export interface RispostaSimboli {
  source: "plugin" | "file";
  code_id: string;
  plc?: string;
  tree: NodoPlc[];
  missing: string[];
  values: Record<string, unknown>;
}

/** A node of the tree with its absolute path, as the window shows it. */
export interface NodoAssoluto {
  path: string;
  nodo: NodoPlc;
}

/** The most elements of one array the window lists. */
export const MAX_ELEMENTI = 256;

/** The most leaves one linked tag may have, and the most bytes one read of
 *  the plugin carries (`transport::MAX_READ`). The maintainer, 01-12-2026: an
 *  `ARRAY[0..100, 0..50, 0..25] OF INT` linked whole (133 926 leaves) made the
 *  IDE almost unusable. A bigger array is linked by parts. */
export const MAX_FOGLIE = 4096;
export const MAX_BYTE = 65504;

/** The leaves a node becomes in SWS. */
export function foglieDelNodo(nodo: NodoPlc): number {
  if (nodo.kind === "array" && nodo.elem && nodo.dims) {
    return nodo.dims.reduce((n, [lo, hi]) => n * Math.max(0, hi - lo + 1), 1) * foglieDelNodo(nodo.elem);
  }
  if (nodo.kind === "struct" || nodo.kind === "fb") {
    return (nodo.children ?? []).reduce((n, c) => n + foglieDelNodo(c), 0);
  }
  return 1;
}

/** Why a node cannot be linked whole, or null. */
export function troppoGrande(nodo: NodoPlc): "foglie" | "byte" | null {
  if (nodo.size > MAX_BYTE) return "byte";
  if (foglieDelNodo(nodo) > MAX_FOGLIE) return "foglie";
  return null;
}

/** The elements of an array node at `path`: `path[5]`…, in row order, at
 *  most `MAX_ELEMENTI`. An array with more dimensions opens one level at a
 *  time, like in LogicLab: `m[0]`, `m[1]`… are the sub-arrays of the other
 *  dimensions, which can be linked alone. */
export function elementi(path: string, nodo: NodoPlc): { figli: NodoAssoluto[]; altri: number } {
  const dims = nodo.dims ?? [];
  const elem = nodo.elem;
  if (!elem || dims.length === 0) return { figli: [], altri: 0 };
  if (dims.length > 1) {
    const [[lo, hi], ...resto] = dims;
    const n = Math.max(0, hi - lo + 1);
    const figli: NodoAssoluto[] = [];
    for (let i = lo; i <= hi && figli.length < MAX_ELEMENTI; i++) {
      const iec = `ARRAY[${resto.map(([a, b]) => `${a}..${b}`).join(", ")}] OF ${elem.iec}`;
      figli.push({
        path: `${path}[${i}]`,
        nodo: { ...nodo, name: `[${i}]`, rel: `[${i}]`, iec, dims: resto, size: Math.round(nodo.size / n) },
      });
    }
    return { figli, altri: Math.max(0, n - MAX_ELEMENTI) };
  }
  const tot = dims.reduce((n, [lo, hi]) => n * Math.max(0, hi - lo + 1), 1);
  const figli: NodoAssoluto[] = [];
  const idx = dims.map(([lo]) => lo);
  for (let k = 0; k < Math.min(tot, MAX_ELEMENTI); k++) {
    figli.push({ path: `${path}[${idx.join(",")}]`, nodo: { ...elem, name: `[${idx.join(",")}]` } });
    for (let d = dims.length - 1; d >= 0; d--) {
      idx[d]++;
      if (idx[d] <= dims[d][1]) break;
      idx[d] = dims[d][0];
    }
  }
  return { figli, altri: Math.max(0, tot - MAX_ELEMENTI) };
}

/** The children of a node at `path`. */
export function figliDi(path: string, nodo: NodoPlc): { figli: NodoAssoluto[]; altri: number } {
  if (nodo.kind === "array") return elementi(path, nodo);
  return { figli: (nodo.children ?? []).map((c) => ({ path: path + c.rel, nodo: c })), altri: 0 };
}

/** The name of a root without the program of a local: `main.tstSt` → `tstSt`
 *  (the maintainer, 01-12-2026: «main.» is not clear in the window; the tree
 *  shows the program as a group). The symbol of the source keeps `main.`. */
export function nomeVisibile(nodo: NodoPlc): string {
  return nodo.group && nodo.rel.startsWith(`${nodo.group}.`) ? nodo.rel.slice(nodo.group.length + 1) : nodo.rel;
}

/** A tag id from a symbol: `plc` + `main.tstM2[1,2]` → `plc_tstM2_1_2`. The
 *  program of a local (`main.`) is left out; no dots and no brackets: a
 *  structured tag cannot have them in its id. */
export function idProposto(
  sorgente: string,
  path: string,
  esistenti: ReadonlySet<string>,
  programma?: string,
): string {
  const senza = programma && path.startsWith(`${programma}.`) ? path.slice(programma.length + 1) : path;
  const base = `${sorgente}_${senza}`.replace(/[.[\],\s]+/g, "_").replace(/_+$/g, "");
  let id = base;
  for (let n = 2; esistenti.has(id); n++) id = `${base}_${n}`;
  return id;
}

/** The shape of a member or a tag from a node: type, array, start, labels. */
function forma(
  nodo: NodoPlc,
  tipi: Map<string, TypeDef>,
): Pick<Membro, "data_type" | "type_ref" | "array" | "array_start" | "unit" | "value_labels"> {
  if (nodo.kind === "array" && nodo.elem && nodo.dims) {
    const interno = forma(nodo.elem, tipi);
    const array = nodo.dims.map(([lo, hi]) => hi - lo + 1);
    const inizi = nodo.dims.map(([lo]) => lo);
    return {
      ...interno,
      array,
      // A negative lower bound has no `array_start` in SWS: the elements then
      // count from 0 (rare in a PLC program).
      array_start: inizi.some((x) => x !== 0) && inizi.every((x) => x >= 0) ? inizi : undefined,
    };
  }
  if ((nodo.kind === "struct" || nodo.kind === "fb") && nodo.type_name) {
    tipoDi(nodo, tipi);
    return { type_ref: nodo.type_name };
  }
  return {
    data_type: (nodo.sws ?? "f64") as Membro["data_type"],
    unit: nodo.unit,
    value_labels: nodo.labels,
  };
}

/** The SWS type of a structure or function block, made once (by name). */
function tipoDi(nodo: NodoPlc, tipi: Map<string, TypeDef>): void {
  const id = nodo.type_name!;
  if (tipi.has(id)) return;
  const td: TypeDef = { id, description: `LogicLab ${nodo.kind === "fb" ? "FB" : "STRUCT"} ${id}`, members: [] };
  tipi.set(id, td); // before the members: a member of the same type does not loop
  td.members = (nodo.children ?? []).map((c) => {
    const m: Membro = { name: c.name, description: c.iec, ...forma(c, tipi) };
    for (const k of Object.keys(m) as (keyof Membro)[]) if (m[k] === undefined) delete m[k];
    return m;
  });
}

export interface Collegamento {
  tags: TagDef[];
  types: TypeDef[];
  points: LogicLabMapping[];
}

/** What «Link» creates for the chosen nodes (path, node, tag id): the tags,
 *  the types that do not exist yet in `tipiEsistenti`, and the rows. */
export function collega(
  scelti: { path: string; nodo: NodoPlc; id: string }[],
  tipiEsistenti: readonly TypeDef[],
): Collegamento {
  const tipi = new Map<string, TypeDef>(tipiEsistenti.map((t) => [t.id, t]));
  const tags: TagDef[] = [];
  const points: LogicLabMapping[] = [];
  for (const s of scelti) {
    const tag: TagDef = {
      id: s.id,
      description: `LogicLab ${s.path} (${s.nodo.iec})`,
      history: false,
      ...forma(s.nodo, tipi),
    } as TagDef;
    for (const k of Object.keys(tag) as (keyof TagDef)[]) if (tag[k] === undefined) delete tag[k];
    tags.push(tag);
    points.push({ tag: s.id, symbol: s.path });
  }
  const nuovi = [...tipi.values()].filter((t) => !tipiEsistenti.some((e) => e.id === t.id));
  return { tags, types: nuovi, points };
}
