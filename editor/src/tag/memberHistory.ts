// The history choice per leaf of an instance (phase C2 of the plan
// docs/archive/2026-12-01-assistente-pipe-e-foglie.md, 02-12-2026).
//
// The twin of `registra_foglia` in hmi-historian/src/registry.rs: an entry of
// `member_history` wins; without one, the leaf records when the root has
// history on and the member does not turn it off.

import type { Membro, TagDef } from "@/types";

/** The path of a leaf from its tag: `motor1.phase1.voltage` → `phase1.voltage`. */
export function relativePath(tagId: string, leafPath: string): string {
  const rest = leafPath.startsWith(tagId) ? leafPath.slice(tagId.length) : leafPath;
  return rest.startsWith(".") ? rest.slice(1) : rest;
}

/** The default of a leaf, without an entry in the map. */
export function leafHistoryDefault(tag: TagDef, member: Membro | undefined): boolean {
  return !!tag.history && (member?.history ?? true);
}

/** True when the leaf records. */
export function leafHistory(tag: TagDef, rel: string, member: Membro | undefined): boolean {
  return tag.member_history?.[rel] ?? leafHistoryDefault(tag, member);
}

/** The new map after the user sets the leaf. A value equal to the default
 *  removes the entry, so the map keeps only the real exceptions; an empty map
 *  becomes `undefined`. */
export function setLeafHistory(
  tag: TagDef,
  rel: string,
  on: boolean,
  member: Membro | undefined,
): Record<string, boolean> | undefined {
  const map = { ...(tag.member_history ?? {}) };
  if (on === leafHistoryDefault(tag, member)) delete map[rel];
  else map[rel] = on;
  return Object.keys(map).length ? map : undefined;
}
