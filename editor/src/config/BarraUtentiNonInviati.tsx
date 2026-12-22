// The users that the last deploy did not bring (plan
// docs/archive/2026-12-19-utenti-password-del-pannello.md, decision 2). With
// «Sostituisci anche gli utenti» off, the deploy said «done» and a change to
// the users stayed in the IDE (collaudo of the dev.53 on the TC620,
// 19-12-2026). The bar says it, with «Invia solo gli utenti».
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { api } from "@/api/client";
import { useAppStore } from "@/store";
import { S } from "@/config/comuni";
import { chiediInvioUtenti } from "@/config/inviaUtenti";

export function BarraUtentiNonInviati() {
  const { t } = useTranslation();
  const utenti = useAppStore((s) => s.utentiNonInviati);
  const connesso = useAppStore((s) => s.remoteConnected);
  const [esito, setEsito] = useState<string | null>(null);
  const [invio, setInvio] = useState(false);
  if (!connesso || !utenti || utenti.length === 0) return null;
  const invia = async () => {
    const tieni = await chiediInvioUtenti();
    if (tieni === null) return;
    setInvio(true);
    try {
      const r = await api.pushUsersToRuntime(tieni);
      useAppStore.setState({ utentiNonInviati: null });
      setEsito(t("cfgUi.usersSent", { count: r.users }));
    } catch (e) {
      setEsito(`✗ ${e instanceof Error ? e.message : String(e)}`);
    } finally {
      setInvio(false);
    }
  };
  return (
    <div role="status" className="sws-save-result" data-testid="barra-utenti-non-inviati" style={{
      display: "flex", alignItems: "center", gap: 10, minHeight: 40, padding: "0 12px", borderRadius: 6, fontSize: 13,
      fontWeight: 600, boxSizing: "border-box",
      background: "var(--brand-warning-bg, #78350f)", color: "var(--brand-warning-soft, #fcd34d)",
      border: "1px solid var(--brand-warning, #f59e0b)",
    }}>
      <span style={{ flex: 1 }}>{esito ?? t("cfg.usersNotSent", { utenti: utenti.join(", ") })}</span>
      <button type="button" data-testid="barra-utenti-invia" disabled={invio} onClick={() => void invia()}
        style={{ ...S.btnXs, color: "inherit", borderColor: "currentColor" }}>{t("cfgUi.updateUsersOnTheDevice")}</button>
      <button type="button" aria-label={t("common.close")} onClick={() => useAppStore.setState({ utentiNonInviati: null })}
        style={{ ...S.btnXs, color: "inherit", borderColor: "currentColor" }}>✕</button>
    </div>
  );
}
