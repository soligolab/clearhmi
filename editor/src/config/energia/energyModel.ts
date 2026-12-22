// The energy section, as the IDE edits it (05-12-2026, plan
// docs/plans/2026-11-01-gestione-energia.md, phase 1): the tree of the
// consumers, the ids, and the counter proposed for a power. Pure: the tab draws,
// this decides.

import type { EnergyConfig, EnergyNode, ProjectInfo } from "@/types";
import { tagCatalog } from "@/tagCatalog";

/** An id from a name: lower case, letters, digits and `_`. */
export function idFrom(name: string, taken: ReadonlySet<string>): string {
  const base = name.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase()
    .replace(/[^a-z0-9]+/g, "_").replace(/^_+|_+$/g, "") || "item";
  let id = base;
  for (let n = 2; taken.has(id); n++) id = `${base}_${n}`;
  return id;
}

/** Every id the section uses: the house, the grid, the productions, the
 *  storages, the consumers. */
export function usedIds(cfg: EnergyConfig): Set<string> {
  const out = new Set<string>(["house"]);
  if (cfg.grid) out.add(cfg.grid.id);
  for (const m of [...(cfg.production ?? []), ...(cfg.storage ?? [])]) out.add(m.id);
  const walk = (ns: EnergyNode[] | undefined) => ns?.forEach((n) => { out.add(n.id); walk(n.children); });
  walk(cfg.consumers);
  return out;
}

/** A node of the tree with its place: the path of indexes from the top. */
export interface Placed { node: EnergyNode; path: number[] }

/** The tree as a list, depth first. */
export function flatten(nodes: EnergyNode[] | undefined, base: number[] = []): Placed[] {
  return (nodes ?? []).flatMap((n, i) => [{ node: n, path: [...base, i] }, ...flatten(n.children, [...base, i])]);
}

/** The tree with `fn` applied to the list that holds the node at `path`. */
function atList(nodes: EnergyNode[], path: number[], fn: (list: EnergyNode[], i: number) => EnergyNode[]): EnergyNode[] {
  if (path.length === 1) return fn(nodes, path[0]);
  const [head, ...rest] = path;
  return nodes.map((n, i) => (i === head ? { ...n, children: atList(n.children ?? [], rest, fn) } : n));
}

export function updateNode(nodes: EnergyNode[], path: number[], patch: Partial<EnergyNode>): EnergyNode[] {
  return atList(nodes, path, (l, i) => l.map((n, k) => (k === i ? { ...n, ...patch } : n)));
}

export function removeNode(nodes: EnergyNode[], path: number[]): EnergyNode[] {
  return atList(nodes, path, (l, i) => l.filter((_, k) => k !== i));
}

export function addChild(nodes: EnergyNode[], path: number[], child: EnergyNode): EnergyNode[] {
  return atList(nodes, path, (l, i) => l.map((n, k) => (k === i ? { ...n, children: [...(n.children ?? []), child] } : n)));
}

/** Up (-1) or down (+1) among its brothers. */
export function moveNode(nodes: EnergyNode[], path: number[], by: -1 | 1): EnergyNode[] {
  return atList(nodes, path, (l, i) => {
    const j = i + by;
    if (j < 0 || j >= l.length) return l;
    const out = [...l];
    [out[i], out[j]] = [out[j], out[i]];
    return out;
  });
}

/** Into the brother before it, as its last child. */
export function indentNode(nodes: EnergyNode[], path: number[]): EnergyNode[] {
  const i = path[path.length - 1];
  if (i === 0) return nodes;
  const node = flatten(nodes).find((p) => p.path.join() === path.join())?.node;
  if (!node) return nodes;
  const without = removeNode(nodes, path);
  return addChild(without, [...path.slice(0, -1), i - 1], node);
}

/** Out of its parent, after it. */
export function outdentNode(nodes: EnergyNode[], path: number[]): EnergyNode[] {
  if (path.length < 2) return nodes;
  const node = flatten(nodes).find((p) => p.path.join() === path.join())?.node;
  if (!node) return nodes;
  const parent = path.slice(0, -1);
  const without = removeNode(nodes, path);
  return atList(without, parent, (l, i) => [...l.slice(0, i + 1), node, ...l.slice(i + 1)]);
}

/** The counters a power can use: the tags and leaves of the same device (the
 *  same parent path) whose name says energy. `plug.tv.power` → `plug.tv.energy`. */
export function counterFor(powerTag: string | undefined, project: ProjectInfo | null | undefined): string[] {
  if (!powerTag) return [];
  const dot = powerTag.lastIndexOf(".");
  if (dot < 0) return [];
  // Only a power of a device (`plug.tv.power`), not a tag that only shares a
  // prefix (`p10.heater_w` and `p10.lamp_kwh` are two devices: screenshots of
  // 05-12-2026, the heater was offered the counter of the lamp).
  if (!POWER_NAME.test(powerTag.slice(dot + 1))) return [];
  const parent = powerTag.slice(0, dot + 1);
  return tagCatalog(project)
    .map((e) => e.id)
    .filter((id) => id.startsWith(parent) && id !== powerTag && /energy|kwh|energia/i.test(id.slice(parent.length)))
    .sort((a, b) => score(a) - score(b) || a.localeCompare(b));
}

/** The last part of the name of a power. */
const POWER_NAME = /^(power|active_power|p_active|potenza|load_power|w|watt)$/i;

/** The plain counter first: `energy`, `energy_total`, then the rest. */
const score = (id: string) => {
  const last = id.slice(id.lastIndexOf(".") + 1);
  return last === "energy" ? 0 : last === "energy_total" ? 1 : last.includes("today") ? 3 : 2;
};
