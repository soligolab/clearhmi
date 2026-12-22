// The live values of a Modbus device before its tags exist (05-12-2026, plan
// docs/plans/2026-12-05-valori-live-dei-dispositivi.md, phase 2). The
// maintainer: «vorrei vedere subito live i dati delle variabili lette […] così
// posso identificare subito chi sono le variabili».
//
// A test read every 2 s while the card is open and the page is visible; one
// request at a time (the next starts 2 s after the answer); a button stops it.
// The runtime that sees the field does the read (`suImpianto`): on the cloud,
// the linked panel.

import { useEffect, useRef, useState } from "react";
import { api } from "@/api/client";
import type { DispositivoModbus, ModbusTestRow, ModbusTestRowResult, ProjectInfo, RegisterMapping } from "@/types";
import { registriMappatura } from "@/config/sorgenti/modbusRegistri";

/** How often the device is read. */
export const TEST_READ_EVERY_MS = 2000;

const SCALAR = ["i16", "u16", "i32", "u32", "f32", "i64", "u64", "f64"];

/** A mapping row as the runtime reads it: the wire format resolved here,
 *  also for a row «from type» (the IDE knows the types of the draft). */
export function testRow(r: RegisterMapping, project: Pick<ProjectInfo, "tags" | "types"> | null | undefined): ModbusTestRow {
  const row: ModbusTestRow = { area: r.area ?? "holding", address: r.address, scale: r.scale ?? 1 };
  if (r.testi) row.testi = r.testi;
  if (r.bit !== undefined) return { ...row, bit: r.bit };
  if (r.formato) return { ...row, formato: r.formato };
  const t = registriMappatura(r.tag, r.area, project, r).dettaglio.trim().toLowerCase();
  return { ...row, formato: SCALAR.includes(t) ? t : "u16" };
}

export interface TestReadState {
  /** One result per row, in order; `null` before the first answer. */
  results: ModbusTestRowResult[] | null;
  /** Why the whole device cannot be read (port, connection, no panel). */
  error: string | null;
  running: boolean;
  setRunning: (on: boolean) => void;
}

/** The test read of device `d` of `bus` (the bus as in the draft).
 *  `paused`: no request while it is true, and the read starts again when it
 *  goes back to false (the commissioning window holds the line, 17-12-2026). */
export function useTestRead(
  bus: unknown,
  d: DispositivoModbus | undefined,
  project: Pick<ProjectInfo, "tags" | "types"> | null | undefined,
  paused = false,
): TestReadState {
  const [results, setResults] = useState<ModbusTestRowResult[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [running, setRunning] = useState(true);
  // The request of the moment: a change of a row is read at the next turn.
  const request = d
    ? {
        source: bus,
        unit_id: d.unit_id,
        ordine: d.ordine,
        timeout_ms: d.timeout_ms,
        rows: d.registers.map((r) => testRow(r, project)),
      }
    : null;
  const key = JSON.stringify(request);
  const latest = useRef(request);
  latest.current = request;

  useEffect(() => {
    if (paused || !running || !latest.current || latest.current.rows.length === 0) return;
    let alive = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const turn = async () => {
      if (!alive) return;
      if (typeof document !== "undefined" && document.hidden) {
        timer = setTimeout(turn, TEST_READ_EVERY_MS);
        return;
      }
      const req = latest.current;
      if (!req) return;
      try {
        const r = await api.modbusTestRead(req);
        if (!alive) return;
        setResults(r.rows ?? null);
        setError(r.error ?? null);
      } catch (e) {
        if (!alive) return;
        setError(e instanceof Error ? e.message : String(e));
      }
      if (alive) timer = setTimeout(turn, TEST_READ_EVERY_MS);
    };
    void turn();
    return () => {
      alive = false;
      if (timer) clearTimeout(timer);
    };
    // `key`: a change of the rows starts again at once.
  }, [running, paused, key]);

  return { results, error, running, setRunning };
}
