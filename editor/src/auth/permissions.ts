// Frontend role gates. Mirror of the backend hierarchy in
// runtime/crates/hmi-auth/src/lib.rs (Viewer < Operator < Supervisor < Admin).
//
// Operator is a runtime-only role (read live values, write tag values
// from buttons/sliders, ACK alarms). Editor + project configuration are
// Supervisor+.

import type { Role } from "@/store";

export const canEditProject = (r: Role | null): boolean =>
  r === "Supervisor" || r === "Admin";

export const canConfigureProject = (r: Role | null): boolean =>
  r === "Supervisor" || r === "Admin";

// Shelving an alarm (put it «in silenzio», ISA-18.2) is Supervisor+, as the
// manual says (chapters 09 and 13; decision 17 of 18-12-2026). The server
// checks it too (`require_supervisor`). An Operator still sees the shelved
// alarms.
export const canShelveAlarms = (r: Role | null | undefined): boolean =>
  r === "Supervisor" || r === "Admin";
