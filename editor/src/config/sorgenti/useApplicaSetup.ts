// «Applica ora» (17-12-2026, plan
// docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md, phase 2).
// The module configuration sends the setup of the draft to the module now,
// with no restart. The runtime that sees the field writes it (`suImpianto`):
// on the cloud, the linked panel. The outcome of each parameter stays on
// screen until the setup or the unit id changes.

import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "@/api/client";
import type { DispositivoModbus, EsitoParametroSetup, ParametroSetup } from "@/types";

export interface ApplicaSetup {
  /** One outcome per parameter of the setup sent; `null` before an answer,
   *  and again when the setup or the unit id changes. */
  esiti: EsitoParametroSetup[] | null;
  /** Why the setup was not written (port, connection, no panel, busy line). */
  errore: string | null;
  /** A write is running. */
  inCorso: boolean;
  /** Send the setup now. */
  applica: () => void;
}

/** «Applica ora» for device `d` of `bus` (both as in the draft). `dopo` runs
 *  after an answer with outcomes: the card reads the module again. */
export function useApplicaSetup(
  bus: unknown,
  d: Pick<DispositivoModbus, "unit_id" | "timeout_ms">,
  setup: readonly ParametroSetup[] | undefined,
  dopo?: (esiti: EsitoParametroSetup[]) => void,
): ApplicaSetup {
  const [risposta, setRisposta] = useState<{ chiave: string; esiti: EsitoParametroSetup[] | null; errore: string | null } | null>(null);
  const [inCorso, setInCorso] = useState(false);
  const chiave = JSON.stringify([d.unit_id, setup ?? []]);
  const vivo = useRef(true);
  useEffect(() => {
    vivo.current = true;
    return () => { vivo.current = false; };
  }, []);
  // The request is built at click time, from the draft of that moment.
  const latest = useRef({ bus, d, setup, chiave, dopo });
  latest.current = { bus, d, setup, chiave, dopo };

  const applica = useCallback(() => {
    const { bus: source, d: dev, setup: s, chiave: k, dopo: poi } = latest.current;
    setInCorso(true);
    setRisposta(null);
    api.modbusApplySetup({ source, unit_id: dev.unit_id, timeout_ms: dev.timeout_ms, setup: [...(s ?? [])] })
      .then((r) => {
        if (!vivo.current) return;
        setRisposta({ chiave: k, esiti: r.results ?? null, errore: r.error ?? null });
        if (r.results) poi?.(r.results);
      })
      .catch((e: unknown) => {
        if (vivo.current) setRisposta({ chiave: k, esiti: null, errore: e instanceof Error ? e.message : String(e) });
      })
      .finally(() => { if (vivo.current) setInCorso(false); });
  }, []);

  const attuale = risposta?.chiave === chiave ? risposta : null;
  return { esiti: attuale?.esiti ?? null, errore: attuale?.errore ?? null, inCorso, applica };
}
