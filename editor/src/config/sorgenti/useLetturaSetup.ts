// «Leggi dal modulo» (17-12-2026, plan
// docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md, phase 1).
// The module configuration reads the setup parameters once when it opens, and
// again only on request: no polling. The runtime that sees the field does the
// read (`suImpianto`): on the cloud, the linked panel.

import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "@/api/client";
import type { DispositivoModbus, ModbusTestRowResult, RegistroCatalogo } from "@/types";
import { righeLetturaSetup } from "@/config/sorgenti/setupModulo";

export interface LetturaSetup {
  /** One result per parameter, in order; `null` before the first answer. */
  letti: ModbusTestRowResult[] | null;
  /** Why the module cannot be read (port, connection, no panel). */
  errore: string | null;
  /** A read is running. */
  inCorso: boolean;
  /** Read the module again. */
  rileggi: () => void;
}

/** The read of the setup `parametri` of device `d` of `bus` (the bus as in
 *  the draft). A new unit id reads again: its values are another module. */
export function useLetturaSetup(
  bus: unknown,
  d: Pick<DispositivoModbus, "unit_id" | "ordine" | "timeout_ms">,
  parametri: readonly RegistroCatalogo[],
): LetturaSetup {
  const [letti, setLetti] = useState<ModbusTestRowResult[] | null>(null);
  const [errore, setErrore] = useState<string | null>(null);
  const [inCorso, setInCorso] = useState(false);
  const [giro, setGiro] = useState(0);
  const rows = righeLetturaSetup(parametri);
  const chiave = JSON.stringify(rows);
  // The request is built at read time: a change of the draft bus does not
  // read again by itself, «Rileggi» does.
  const latest = useRef({ source: bus, unit_id: d.unit_id, ordine: d.ordine, timeout_ms: d.timeout_ms, rows });
  latest.current = { source: bus, unit_id: d.unit_id, ordine: d.ordine, timeout_ms: d.timeout_ms, rows };

  useEffect(() => {
    if (latest.current.rows.length === 0) return;
    let vivo = true;
    setInCorso(true);
    setLetti(null);
    setErrore(null);
    api.modbusTestRead(latest.current)
      .then((r) => {
        if (!vivo) return;
        setLetti(r.rows ?? null);
        setErrore(r.error ?? null);
      })
      .catch((e: unknown) => {
        if (vivo) setErrore(e instanceof Error ? e.message : String(e));
      })
      .finally(() => { if (vivo) setInCorso(false); });
    return () => { vivo = false; };
  }, [giro, d.unit_id, chiave]);

  const rileggi = useCallback(() => setGiro((g) => g + 1), []);
  return { letti, errore, inCorso, rileggi };
}
