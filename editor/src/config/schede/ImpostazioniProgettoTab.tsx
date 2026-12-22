// Configuration → Project → Project settings (04-12-2026, plan
// docs/archive/2026-12-04-impostazioni-progetto-preferenze-account.md): the one
// place for what applies to the whole project. Before, the same settings were
// in three places: a window («Project settings…»), the Device leaf «Screen and
// access», and this tab, which was a read-only summary. The maintainer: «il
// bottone "Project settings" porti alla pagina […] e in quella pagina ci siano
// tutte le impostazioni del progetto».
//
// Every field saves at once (no draft: the Save of the header is not used).
// Only an Admin writes the project: for the other roles the fields are off.

import { useTranslation } from "react-i18next";
import { useAppStore } from "@/store";
import { CampoCornice } from "@/cornici/CampoCornice";
import { DeviceScreenSettings } from "@/editor/DeviceScreenSettings";
import {
  FormatoPredefinitoProgetto, ProjectPageLayoutSettings, ProjectTargetSettings, chiudiImpostazioneIniziale,
} from "@/editor/ProjectSettingsSections";
import type { IdScheda } from "@/config/schede";

const BLOCCO: React.CSSProperties = {
  display: "flex", flexDirection: "column", gap: 4, paddingTop: 10, borderTop: "1px solid var(--brand-surface-2, #334155)",
};
const TITOLO: React.CSSProperties = {
  fontSize: 11, fontWeight: 700, color: "var(--brand-text-muted, #94a3b8)", letterSpacing: 0.5, textTransform: "uppercase",
};

export function ImpostazioniProgettoTab(_: { scheda: IdScheda }) {
  const { t } = useTranslation();
  const admin = useAppStore((s) => s.authRole === "Admin");
  const iniziale = useAppStore((s) => !!s.project?.impostazione_iniziale);
  const setMode = useAppStore((s) => s.setAppMode);
  // The first setup of a new empty project: «Done» puts the chosen format on
  // the pages the project was born with, saves, and goes back to the editor.
  const fineIniziale = async () => {
    await chiudiImpostazioneIniziale();
    setMode("edit");
  };
  return (
    <div data-testid="scheda-impostazioni-progetto" style={{ maxWidth: 600, display: "flex", flexDirection: "column", gap: 12 }}>
      {iniziale && admin && (
        <div data-testid="impostazione-iniziale" style={{
          border: "1px solid var(--brand-primary, #3b82f6)", borderRadius: 6, padding: "10px 12px",
          display: "flex", gap: 12, alignItems: "center",
        }}>
          <span style={{ flex: 1, fontSize: 13, color: "var(--brand-text-2, #cbd5e1)" }}>{t("shell.impostazioneInizialeTesto")}</span>
          <button type="button" data-testid="impostazione-iniziale-fine" onClick={() => void fineIniziale()}
            style={{ background: "var(--brand-primary, #3b82f6)", color: "var(--brand-on-primary, #fff)", border: "none", borderRadius: 5,
              padding: "8px 16px", fontSize: 13, fontWeight: 600, cursor: "pointer" }}>
            {t("shell.impostazioneInizialeFine")}
          </button>
        </div>
      )}
      <p style={{ fontSize: 13, color: "var(--brand-text-2, #cbd5e1)", margin: 0 }}>{t("impostazioniTab.testo")}</p>
      {!admin && <p data-testid="impostazioni-solo-admin" style={{ fontSize: 12, color: "var(--brand-warning, #f59e0b)", margin: 0 }}>{t("shell.soloAdminProgetto")}</p>}
      <fieldset disabled={!admin} style={{ border: "none", padding: 0, margin: 0, minWidth: 0, display: "flex", flexDirection: "column", gap: 12, opacity: admin ? 1 : 0.7 }}>
        <div style={BLOCCO} data-testid="impostazioni-motore">
          <div style={TITOLO}>{t("props.targetKind")}</div>
          <ProjectTargetSettings />
        </div>
        <div style={BLOCCO} data-testid="impostazioni-formato">
          <FormatoPredefinitoProgetto />
        </div>
        <div style={BLOCCO} data-testid="impostazioni-cornice">
          <div style={TITOLO}>{t("cornici.campoTitolo")}</div>
          <CampoCornice />
        </div>
        <div style={BLOCCO} data-testid="impostazioni-visualizzazione">
          <div style={TITOLO}>{t("shell.visualizzazioneProgetto")}</div>
          <ProjectPageLayoutSettings />
        </div>
        <div style={BLOCCO} data-testid="impostazioni-schermo">
          <div style={TITOLO}>{t("impostazioniTab.schermoTitolo")}</div>
          <DeviceScreenSettings />
        </div>
      </fieldset>
    </div>
  );
}
