/** What the save bar says after the Save, about the connected panel
 *  (collaudo of the dev.52, 18-12-2026). The green bar said «the changes
 *  apply now» while the deploy on save was refused on the panel, and the
 *  refusal opened a window at every Save. Now the bar says what happened to
 *  the deploy that followed the save: green only when the panel has them;
 *  a warning, with the reason and a Deploy button, when it does not. Pure,
 *  for the tests. */
import type { TFunction } from "i18next";

/** The deploy that followed the last save (`deployDopoSalvataggio` in the
 *  store): `null` = no deploy followed it. */
export type EsitoDeploySalvataggio = "in-corso" | "ok" | "fermo" | "errore" | null;

export interface StatoDopoSalvataggio {
  remoteConnected: boolean;
  deployOnSave: boolean;
  esito: EsitoDeploySalvataggio;
  /** The reason of the last failed deploy (`remoteDeployErrore`). */
  errore: string | null;
}

export interface FraseDopoSalvataggio {
  testo: string;
  /** The changes are not on the panel: a warning, not a confirmation. */
  avviso: boolean;
  /** Offer the Deploy button (the window with hot deploy and restart). */
  deploy: boolean;
}

export function fraseDopoSalvataggio(st: StatoDopoSalvataggio, t: TFunction): FraseDopoSalvataggio {
  if (!st.remoteConnected) return { testo: t("cfgUi.savedNextApplied"), avviso: false, deploy: false };
  if (!st.deployOnSave) return { testo: t("cfgUi.savedNextDeploy"), avviso: false, deploy: false };
  switch (st.esito) {
    case "in-corso":
      return { testo: t("cfgUi.savedNextSending"), avviso: false, deploy: false };
    case "ok":
      return { testo: t("cfgUi.savedNextOnPanel"), avviso: false, deploy: false };
    case "errore": {
      // The reason often ends with its own full stop (the panel's ✗ line):
      // the sentence adds one, so a second would show «..».
      const motivo = (st.errore ?? "").trim().replace(/[.\s]+$/u, "");
      return {
        testo: motivo ? t("cfgUi.savedNextRefused", { motivo }) : t("cfgUi.savedNextRefusedNoReason"),
        avviso: true,
        deploy: true,
      };
    }
    default:
      return { testo: t("cfgUi.savedNextDeploy"), avviso: false, deploy: false };
  }
}
