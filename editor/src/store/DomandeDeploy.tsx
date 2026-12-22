// The questions of a deploy in one window (plan
// docs/archive/2026-12-04-deploy-utenti-e-connessione.md, phase B, decision 1):
// what will happen — the panel project with another name, the users, the
// missing symbols, the screen that turns and restarts the device — each with
// its answer, and one «Proceed». Before, each question was a window of its
// own, in different styles, with the restart last (collaudo of the
// 2.27.0-dev.3 on the PLX800, 25-11-2026).
import { useEffect, useState } from "react";
import i18n from "i18next";
import { modulo } from "@/finestraAvviso/finestraAvviso";
import { api, type DeployMode, type HotDeployPreview } from "@/api/client";
import { useAppStore } from "@/store";
import { etichettaDispositivo } from "@/ws/remoteLogStream";
import {
  type ConfermeDeploy, type Dati428, type Esito428, type ModoSostituzione,
  testoSimboliMancanti, testoSostituzione, testoSostituzioneUtenti,
} from "./conferme428";
import { hotRefusalText, hotSummaryLines } from "./hotDeploy";

const MODI: readonly ModoSostituzione[] = ["same_plant", "keep_users", "delete_all"];

const blocco: React.CSSProperties = {
  border: "1px solid var(--brand-border, #475569)", borderRadius: 6, padding: "10px 12px",
  display: "flex", flexDirection: "column", gap: 6,
};
const pericoloso: React.CSSProperties = { ...blocco, borderColor: "var(--brand-danger, #ef4444)" };
const titolo: React.CSSProperties = { fontWeight: 600, fontSize: 13 };
const testo: React.CSSProperties = { fontSize: 12, whiteSpace: "pre-wrap", color: "var(--brand-text-2, #cbd5e1)" };

/** The panel that receives the deploy (04-12-2026, asked by the maintainer
 *  as one more safety: the window must say clearly which product it is
 *  connected to). The name and the address are in the store. The host name, the
 *  runtime version and the active project come from the panel; if that read
 *  fails, the name and the address stay. The host name of a Pixsys panel
 *  starts with its model (`wp630-…`): no API gives the model as a field. */
export function PannelloDelDeploy() {
  const url = useAppStore((s) => s.remoteUrl);
  const [registrati, setRegistrati] = useState<{ label?: string; url: string }[]>([]);
  const [sistema, setSistema] = useState<{ hostname?: string; versione?: string; progetto?: string } | null>(null);
  useEffect(() => {
    let vivo = true;
    api.listDevices().then((l) => { if (vivo) setRegistrati(l); }).catch(() => { /* the name from the address */ });
    api.remoteGetSystemStatus()
      .then((s) => {
        if (vivo) setSistema({ hostname: s.hostname, versione: s.runtime_version, progetto: s.active_project ?? undefined });
      })
      .catch(() => { /* the name and the address stay */ });
    return () => { vivo = false; };
  }, []);
  if (!url) return null;
  const riga = (chiave: string, valore: string | undefined, testid: string) => {
    if (!valore) return null;
    return (
      <div style={{ fontSize: 12 }} data-testid={testid}>
        <span style={{ color: "var(--brand-text-subtle, #94a3b8)" }}>{i18n.t(chiave)}: </span>{valore}
      </div>
    );
  };
  return (
    <div data-testid="deploy-pannello" style={{
      border: "2px solid var(--brand-primary, #3b82f6)", borderRadius: 6, padding: "10px 12px",
      display: "flex", flexDirection: "column", gap: 3,
    }}>
      <div style={{ fontSize: 11, textTransform: "uppercase", letterSpacing: 0.5, color: "var(--brand-text-subtle, #94a3b8)" }}>
        {i18n.t("cfg.deployPannelloTitolo")}
      </div>
      <div style={{ fontSize: 16, fontWeight: 700 }} data-testid="deploy-pannello-nome">🖳 {etichettaDispositivo(url, registrati)}</div>
      <div style={{ fontSize: 12, wordBreak: "break-all" }} data-testid="deploy-pannello-url">{url}</div>
      {riga("cfg.deployPannelloHostname", sistema?.hostname, "deploy-pannello-hostname")}
      {riga("cfg.deployPannelloVersione", sistema?.versione, "deploy-pannello-versione")}
      {riga("cfg.deployPannelloProgetto", sistema?.progetto, "deploy-pannello-progetto")}
    </div>
  );
}

/** The window. `domande` are the items of `conferme`; the answer is the set of
 *  confirmations to send again, or null for «Cancel». */
export function FinestraDomandeDeploy({ domande, fine }: { domande: Dati428[]; fine: (v: ConfermeDeploy | null) => void }) {
  const impianto = domande.find((d) => d.conferma === "sostituisce-progetti");
  const scelte = (impianto?.scelte ?? []).filter((x): x is ModoSostituzione => (MODI as readonly string[]).includes(x));
  const [modo, setModo] = useState<ModoSostituzione | null>(null);
  // Keep the passwords of the panel (19-12-2026): on by default.
  const [tieni, setTieni] = useState(true);
  // With «keep the users» the project's users do not travel: their question goes.
  const mostra = (d: Dati428) =>
    !(modo === "keep_users" && (d.conferma === "utenti-sostituiti" || d.conferma === "utenti-da-cambiare" || d.conferma === "utenti-vuoti"));
  const pronto = !impianto || scelte.length === 0 || modo !== null;

  const procedi = () => {
    const c: ConfermeDeploy = {
      confirmNoUsers: false, confirmReplace: false, confirmMissingSymbols: false,
      confirmUsersChange: false, confirmRotation: false, replaceMode: null, keepPasswords: tieni,
    };
    for (const d of domande.filter(mostra)) {
      if (d.conferma === "sostituisce-progetti") { c.confirmReplace = true; c.replaceMode = modo; }
      if (d.conferma === "utenti-vuoti") c.confirmNoUsers = true;
      if (d.conferma === "utenti-sostituiti" || d.conferma === "utenti-da-cambiare") c.confirmUsersChange = true;
      if (d.conferma === "simboli-mancanti") c.confirmMissingSymbols = true;
      if (d.conferma === "rotate-screen") c.confirmRotation = true;
    }
    fine(c);
  };

  return (
    <div data-testid="domande-deploy" style={{ display: "flex", flexDirection: "column", gap: 10, maxWidth: 560 }}>
      <PannelloDelDeploy />
      <div style={{ fontSize: 13 }}>{i18n.t("cfg.deployDomandeIntro")}</div>
      {domande.filter(mostra).map((d, i) => {
        if (d.conferma === "sostituisce-progetti" && scelte.length > 0) {
          const elenco = (d.progetti ?? []).map((p) => p.nome).join(", ");
          return (
            <div key={i} style={blocco} data-testid="domanda-impianto">
              <div style={titolo}>{i18n.t("cfg.deployImpiantoTitolo")}</div>
              <div style={testo}>{i18n.t("cfg.deployDomandaImpianto", { progetto: d.progetto ?? "?", elenco })}</div>
              {scelte.map((s) => (
                <label key={s} data-testid={`scelta-${s}`} style={{ display: "flex", gap: 8, alignItems: "flex-start", cursor: "pointer" }}>
                  <input type="radio" name="modo-impianto" checked={modo === s} onChange={() => setModo(s)} style={{ marginTop: 3 }} />
                  <span>
                    <span style={{ fontWeight: 600, fontSize: 12, color: s === "same_plant" ? undefined : "var(--brand-danger-soft, #fca5a5)" }}>
                      {i18n.t(`cfg.deployScelta.${s}.etichetta`)}
                    </span>
                    <br />
                    <span style={testo}>
                      {i18n.t(s === "same_plant" && d.sostituisci_utenti
                        ? "cfg.deployScelta.same_plant.aiutoUtentiProgetto" : `cfg.deployScelta.${s}.aiuto`, { erede: d.erede ?? "?" })}
                    </span>
                  </span>
                </label>
              ))}
            </div>
          );
        }
        if (d.conferma === "sostituisce-progetti") {
          return (
            <div key={i} style={pericoloso}>
              <div style={testo}>{testoSostituzione(d.progetto, d.progetti ?? [])}</div>
            </div>
          );
        }
        if (d.conferma === "utenti-sostituiti" || d.conferma === "utenti-da-cambiare") {
          return (
            <div key={i} style={blocco} data-testid="domanda-utenti">
              <div style={titolo}>{i18n.t("cfg.deployDomandaUtentiTitolo")}</div>
              <div style={testo}>{testoSostituzioneUtenti(d)}</div>
              {(d.password_diverse?.length ?? 0) > 0 && (
                <label data-testid="tieni-password" style={{ display: "flex", gap: 8, alignItems: "flex-start", cursor: "pointer" }}>
                  <input type="checkbox" checked={tieni} onChange={(e) => setTieni(e.target.checked)} style={{ marginTop: 3 }} />
                  <span>
                    <span style={{ fontWeight: 600, fontSize: 12 }}>{i18n.t("cfg.deployTieniPassword")}</span>
                    <br />
                    <span style={testo}>{i18n.t(tieni ? "cfg.deployTieniPasswordAiuto" : "cfg.deployPasswordDelProgettoAiuto")}</span>
                  </span>
                </label>
              )}
            </div>
          );
        }
        if (d.conferma === "utenti-vuoti") {
          const elenco = d.utenti_dispositivo?.length ? d.utenti_dispositivo.join(", ") : i18n.t("cfg.deployNoUsersUnknown");
          return (
            <div key={i} style={pericoloso}>
              <div style={titolo}>{i18n.t("cfg.deployNoUsersTitolo")}</div>
              <div style={testo}>{i18n.t("cfg.deployNoUsersConfirm", { utenti: elenco })}</div>
            </div>
          );
        }
        if (d.conferma === "simboli-mancanti") {
          return (
            <div key={i} style={blocco}>
              <div style={testo}>{testoSimboliMancanti(d.simboli ?? [], !!d.non_verificabile, d.versione_pannello)}</div>
            </div>
          );
        }
        if (d.conferma === "rotate-screen") {
          return (
            <div key={i} style={pericoloso} data-testid="domanda-rotazione">
              <div style={titolo}>{i18n.t("cfg.deployDomandaRotazioneTitolo")}</div>
              <div style={testo}>{i18n.t(d.portrait ? "cfg.deployRotateScreenPortrait" : "cfg.deployRotateScreenLandscape")}</div>
            </div>
          );
        }
        return null;
      })}
      <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
        <button type="button" data-testid="domande-annulla" onClick={() => fine(null)}>{i18n.t("cfg.deployDomandeAnnulla")}</button>
        <button type="button" data-testid="domande-procedi" disabled={!pronto} onClick={procedi}>
          {i18n.t("cfg.deployDomandeProcedi")}
        </button>
      </div>
    </div>
  );
}

/** Asks the questions of the list together, and says how to go on. */
export async function chiediDomandeDeploy(domande: Dati428[], gia: ConfermeDeploy): Promise<Esito428> {
  const c = await modulo<ConfermeDeploy>({
    titolo: i18n.t("cfg.deployDomandeTitolo"),
    corpo: (fine) => <FinestraDomandeDeploy domande={domande} fine={fine} />,
  });
  if (!c) return { tipo: "annullato" };
  if (c.replaceMode === "same_plant") {
    // «Same plant» on a project without identity writes `meta.plant_id`: the
    // next save must not take it for a conflict (as in the one-question path).
    const { dimenticaVersioneProgetto } = await import("@/api/client");
    dimenticaVersioneProgetto();
  }
  return {
    tipo: "riprova",
    conferme: {
      confirmNoUsers: gia.confirmNoUsers || c.confirmNoUsers,
      confirmReplace: gia.confirmReplace || c.confirmReplace,
      confirmMissingSymbols: gia.confirmMissingSymbols || c.confirmMissingSymbols,
      confirmUsersChange: gia.confirmUsersChange || c.confirmUsersChange,
      confirmRotation: gia.confirmRotation || c.confirmRotation,
      replaceMode: c.replaceMode ?? gia.replaceMode,
      keepPasswords: c.keepPasswords,
    },
  };
}

/** The two deploys, like the «online change» and the «download» of a PLC
 *  (13-12-2026): the hot one first. The panel compares the project before the
 *  window shows, and the window says what will restart — or why the hot
 *  deploy is not possible. */
export function FinestraModoDeploy({ completo, fine }: { completo: boolean; fine: (v: DeployMode | null) => void }) {
  const [anteprima, setAnteprima] = useState<HotDeployPreview | null>(null);
  const [errore, setErrore] = useState<string | null>(null);
  useEffect(() => {
    let vivo = true;
    api.previewHotDeploy({ replaceUsers: completo, conSegreti: completo })
      .then((p) => { if (vivo) setAnteprima(p); })
      .catch((e: unknown) => { if (vivo) setErrore(e instanceof Error ? e.message : String(e)); });
    return () => { vivo = false; };
  }, [completo]);
  const possibile = !!anteprima?.possible;
  const righe = hotSummaryLines(anteprima?.summary ?? null);
  return (
    <div data-testid="modo-deploy" style={{ display: "flex", flexDirection: "column", gap: 10, maxWidth: 560 }}>
      <PannelloDelDeploy />
      <div style={{ fontSize: 13 }}>{i18n.t("hotDeploy.intro")}</div>
      <div style={blocco} data-testid="modo-deploy-caldo">
        <div style={titolo}>{i18n.t("hotDeploy.hot")}</div>
        <div style={testo}>{i18n.t("hotDeploy.hotHelp")}</div>
        {!anteprima && !errore && <div style={testo} data-testid="modo-deploy-attesa">{i18n.t("hotDeploy.loading")}</div>}
        {errore && <div style={testo} data-testid="modo-deploy-errore">{i18n.t("hotDeploy.previewFailed", { motivo: errore })}</div>}
        {anteprima && !possibile && (
          <div data-testid="modo-deploy-motivi" style={{ ...testo, color: "var(--brand-danger-soft, #fca5a5)" }}>
            {i18n.t("hotDeploy.notPossible")}
            <ul style={{ margin: "4px 0 0 18px", padding: 0 }}>
              {anteprima.reasons.map((r, i) => <li key={i}>{hotRefusalText(r)}</li>)}
            </ul>
          </div>
        )}
        {anteprima && possibile && (
          <div data-testid="modo-deploy-riepilogo" style={testo}>
            {i18n.t("hotDeploy.summary")}
            <ul style={{ margin: "4px 0 0 18px", padding: 0 }}>
              {righe.map((r, i) => (
                <li key={i} style={r.warning ? { color: "var(--brand-warning, #f59e0b)" } : undefined}>{r.text}</li>
              ))}
            </ul>
          </div>
        )}
      </div>
      <div style={blocco}>
        <div style={titolo}>{i18n.t("hotDeploy.restart")}</div>
        <div style={testo}>{i18n.t("hotDeploy.restartHelp")}</div>
      </div>
      <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
        <button type="button" data-testid="modo-deploy-annulla" onClick={() => fine(null)}>{i18n.t("hotDeploy.cancel")}</button>
        <button type="button" data-testid="modo-deploy-riavvio" onClick={() => fine("restart")}>{i18n.t("hotDeploy.restart")}</button>
        <button type="button" data-testid="modo-deploy-a-caldo" disabled={!possibile} onClick={() => fine("hot")}>
          {i18n.t("hotDeploy.hot")}
        </button>
      </div>
    </div>
  );
}

/** Asks which deploy, with the hot one first. Null = «Cancel». */
export async function chiediModoDeploy(completo: boolean): Promise<DeployMode | null> {
  return modulo<DeployMode>({
    titolo: i18n.t("hotDeploy.title"),
    corpo: (fine) => <FinestraModoDeploy completo={completo} fine={fine} />,
  });
}
