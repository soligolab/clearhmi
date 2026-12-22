// The write role per leaf of an instance (phase C3 of the plan
// docs/archive/2026-12-01-assistente-pipe-e-foglie.md, 02-12-2026). The rule
// that reads it is `sogliaScritturaTag` (auth/permessoScrittura.ts), the
// twin of `soglie_di_scrittura` in hmi-core.

import type { TagDef } from "@/types";

export const WRITE_ROLES = ["Viewer", "Operator", "Supervisor", "Admin"] as const;

/** The new map after the user picks a role for the leaf. An empty role
 *  removes the entry (the leaf goes back to the member and the root); an
 *  empty map becomes `undefined`. */
export function setLeafWriteRole(tag: TagDef, rel: string, role: string): Record<string, string> | undefined {
  const map = { ...(tag.member_write_roles ?? {}) };
  if (role) map[rel] = role;
  else delete map[rel];
  return Object.keys(map).length ? map : undefined;
}
