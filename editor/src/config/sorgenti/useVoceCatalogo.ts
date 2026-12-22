// The full catalog entry of a device model (17-12-2026, plan
// docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md, phase 1).
// The device card fetches it once and passes it down to the module
// configuration and, later, to the commissioning window.

import { useEffect, useState } from "react";
import { api } from "@/api/client";
import type { VoceCatalogo } from "@/types";

/** The catalog id of a project model: `modello` is `"<id>@<version>"`. */
export function idDelModello(modello: string): string {
  return modello.split("@")[0];
}

/** The full catalog entry of `modello`, or `null` while it loads, when the
 *  device has no model, or when the model is not in the catalog. */
export function useVoceCatalogo(modello: string | undefined): VoceCatalogo | null {
  const [caricata, setCaricata] = useState<{ modello: string; voce: VoceCatalogo } | null>(null);
  useEffect(() => {
    if (!modello) return;
    let vivo = true;
    api.voceCatalogo(idDelModello(modello))
      .then((voce) => { if (vivo) setCaricata({ modello, voce }); })
      .catch(() => { /* not in the catalog: no entry */ });
    return () => { vivo = false; };
  }, [modello]);
  // An entry of the previous model never shows on the new one.
  return modello && caricata?.modello === modello ? caricata.voce : null;
}
