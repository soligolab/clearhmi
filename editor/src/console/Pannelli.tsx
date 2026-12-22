import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { api, PanelOfflineError } from "@/api/client";
import { scheda, titoletto } from "@/ui/base";
import { avviso, chiedi, conferma } from "@/finestraAvviso/finestraAvviso";
import { scegliVersione } from "@/components/sceltaVersione";
import { Icona } from "@/components/Icona";
import { FONT_IDE_MONO } from "@/ui/fontIde";
import { copiaEApriLink, FinestraLinkHost, linkCloud } from "@/components/LinkSchermo";

/**
 * I pannelli del gateway (11-10-2026, fetta D dell'abbinamento): chi è
 * abbinato col codice, a quale azienda, se è collegato adesso, e il suo stato.
 *
 * **Il ban sta sull'hardware**: un pannello bandito è rifiutato prima ancora di
 * guardare il token, e resta bandito anche se lo si riformatta e lo si abbina di
 * nuovo. Sospeso è lo stesso, ma pensato per tornare.
 *
 * **L'azienda si cambia solo da qui** (21-10-2026). Fino a quel giorno un
 * pannello sospeso lo poteva rivendicare chiunque avesse il codice, e quello era
 * l'unico modo di spostarlo: un effetto collaterale, non una decisione. Ora
 * sospeso vuol dire fermo, e lo spostamento è una scelta esplicita di chi
 * amministra la piattaforma — col tunnel che si stacca, perché gli stream
 * aperti erano stati autorizzati per l'azienda di prima.
 */
type Riga = {
  nome: string;
  azienda: string;
  hw: string;
  stato: "attivo" | "sospeso" | "bandito";
  abbinato_ms: number;
  ultimo_ms: number;
  collegato: boolean;
  /** Si è annunciato spento (ms), se dopo non è più tornato. */
  spento_ms?: number;
  /** Lo schermo remoto spento da qui (29-10-2026): acceso se manca. */
  schermo_spento?: boolean;
  /** Scollegato, ma la sua scatola chiama il gateway in attesa di abbinamento
   *  (02-11-2026): ha perso le credenziali del cloud, va riabbinato col codice. */
  da_riabbinare?: boolean;
  /** The version cap of the platform (26-11-2026): the panel does not go
   *  above it. No cap if it is missing. */
  blocco_versione?: string;
};

type Elenco = {
  abbinati: Riga[];
  dichiarati: { nome: string; azienda: string; collegato: boolean; spento_ms?: number }[];
  in_attesa: number;
};

export function Pannelli() {
  const { t } = useTranslation();
  const [elenco, setElenco] = useState<Elenco | null>(null);
  const [aziende, setAziende] = useState<{ segmento: string; nome: string }[]>([]);
  const [err, setErr] = useState<string | null>(null);

  const carica = useCallback(() => {
    api.pannelliAmministrazione()
      .then((e) => { setElenco(e as Elenco); setErr(null); })
      .catch((e: unknown) => setErr(e instanceof Error ? e.message : String(e)));
  }, []);
  useEffect(() => { carica(); }, [carica]);
  // The «connected» dot follows the tunnel while the page is open
  // (21-12-2026): a plx800 without network stayed green until a click. A
  // failed read keeps the last list: the error shows on the next action.
  useEffect(() => {
    const id = window.setInterval(() => {
      api.pannelliAmministrazione()
        .then((e) => setElenco(e as Elenco))
        .catch(() => { /* keep the last list */ });
    }, 15_000);
    return () => window.clearInterval(id);
  }, []);
  // Le aziende servono per il menù «sposta»: il segmento è come il gateway le
  // nomina, ed è quello che la riga del pannello tiene in `azienda`. Lo porta
  // già il sinottico delle risorse, quindi niente rotta nuova.
  useEffect(() => {
    api.amministrazioneRisorse()
      .then((r) => setAziende(r.aziende.map((a) => ({
        segmento: a.segmento ?? "-",
        // L'azienda implicita ha un nome scritto nel database in italiano:
        // nell'IDE in inglese si traduce, come fa il sinottico delle risorse.
        nome: a.implicita ? t("console.persone.questaInstallazione") : a.nome,
      }))))
      .catch(() => setAziende([]));
  }, [t]);

  const cambia = async (nome: string, stato: Riga["stato"]) => {
    if (stato === "bandito" && !(await conferma({ testo: t("console.pannelli.confermaBan", { nome }), pericolo: true }))) return;
    try {
      await api.statoPannello(nome, stato);
      carica();
    } catch (e: unknown) {
      setErr(e instanceof Error ? e.message : String(e));
    }
  };

  const sposta = async (nome: string, azienda: string) => {
    if (!(await conferma(t("console.pannelli.confermaSposta", { nome, azienda })))) return;
    try {
      await api.spostaPannelloAzienda(nome, azienda);
      carica();
    } catch (e: unknown) {
      setErr(e instanceof Error ? e.message : String(e));
    }
  };

  const rinomina = async (nome: string) => {
    const nuovo = await chiedi({ testo: t("console.pannelli.nuovoNome", { nome }), iniziale: nome });
    if (!nuovo || nuovo.trim() === nome) return;
    try {
      await api.rinominaPannelloGateway(nome, nuovo.trim());
      carica();
    } catch (e: unknown) {
      setErr(e instanceof Error ? e.message : String(e));
    }
  };

  const impostaSchermo = async (nome: string, acceso: boolean) => {
    try {
      await api.schermoPannello(nome, acceso);
      carica();
    } catch (e: unknown) {
      setErr(e instanceof Error ? e.message : String(e));
    }
  };

  // The version cap (26-11-2026): a list of the published versions and «No
  // cap». The cap never updates the panel: the dialog says so.
  const versionCap = async (r: Riga) => {
    let published: string[];
    try {
      published = (await api.publishedVersions()).versions;
    } catch (e: unknown) {
      setErr(e instanceof Error ? e.message : String(e));
      return;
    }
    // A drop-down list, newest first (27-11-2026): before, 30 buttons in
    // rows with no visible order.
    const versions = r.blocco_versione && !published.includes(r.blocco_versione)
      ? [...published, r.blocco_versione] : published;
    const NONE = "";
    const picked = await scegliVersione({
      titolo: t("console.pannelli.bloccoTitolo", { nome: r.nome }),
      testo: t("console.pannelli.bloccoTesto"),
      versioni: versions,
      iniziale: r.blocco_versione ?? NONE,
      nessuna: t("console.pannelli.bloccoRimuovi"),
    });
    if (picked === null) return;
    try {
      const answer = await api.versionCapPanel(r.nome, picked === NONE ? null : picked);
      if (!answer.sent) {
        void avviso(t("console.pannelli.bloccoNonInviato", { detail: answer.detail ?? "" }));
      }
      carica();
    } catch (e: unknown) {
      setErr(e instanceof Error ? e.message : String(e));
    }
  };

  // Lo schermo remoto (29-10-2026): la scheda si apre dentro il clic, poi
  // riceve l'indirizzo col biglietto — aperta dopo l'attesa, il browser la
  // bloccherebbe come finestra non richiesta.
  const apriSchermo = async (nome: string) => {
    const w = window.open("about:blank", "_blank");
    try {
      const { url } = await api.bigliettoSchermo(nome);
      const dove = new URL(url, window.location.origin).toString();
      if (w) {
        w.opener = null;
        w.location.href = dove;
      } else {
        window.open(dove, "_blank", "noopener");
      }
    } catch (e: unknown) {
      w?.close();
      // The list said «connected», the gateway says no (21-12-2026): read
      // the list again, so the dot shows the real state.
      if (e instanceof PanelOfflineError) carica();
      void avviso({ testo: e instanceof Error ? e.message : String(e), livello: "errore" });
    }
  };

  if (err) return <div style={scheda}>{err}</div>;
  if (!elenco) return <div style={scheda}>{t("console.verifica")}</div>;
  const quando = (ms: number) => (ms > 0 ? new Date(ms).toLocaleString() : "—");
  // Tre stati (ramo 7 dei residui): vivo, spento annunciato, perso.
  const pallino = (c: boolean, spento?: number) => (
    <span data-testid="pallino"
      title={c ? t("console.pannelli.collegato") : spento ? t("console.pannelli.spento", { quando: quando(spento) }) : t("console.pannelli.scollegato")}
      style={{ display: "inline-block", width: 8, height: 8, borderRadius: 4, background: c ? "var(--hmi-success-border, #22c55e)" : spento ? "var(--hmi-warning-border, #eab308)" : "var(--hmi-muted, #64748b)", marginRight: 6 }} />
  );

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
      <div style={scheda}>
        <span style={titoletto}>{t("console.pannelli.abbinati")}</span>
        <p style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)", margin: "4px 0 10px" }}>
          {t("console.pannelli.inAttesa", { n: elenco.in_attesa })}
        </p>
        {elenco.abbinati.length === 0 ? (
          <div style={{ fontSize: 13, color: "var(--brand-text-subtle, #64748b)" }}>{t("console.pannelli.nessuno")}</div>
        ) : (
          <table style={{ width: "100%", fontSize: 13, borderCollapse: "collapse" }}>
            <thead>
              <tr style={{ textAlign: "left", color: "var(--brand-text-muted, #94a3b8)" }}>
                <th>{t("console.pannelli.nome")}</th><th>{t("console.pannelli.azienda")}</th>
                <th>{t("console.pannelli.hardware")}</th><th>{t("console.pannelli.ultimo")}</th>
                <th>{t("console.pannelli.stato")}</th>
                <th>{t("console.pannelli.schermo")}</th>
                <th>{t("console.pannelli.blocco")}</th>
              </tr>
            </thead>
            <tbody>
              {elenco.abbinati.map((r) => (
                <tr key={r.hw} style={{ borderTop: "1px solid var(--brand-surface-2, #334155)" }}>
                  <td style={{ padding: "6px 4px" }}>
                    {pallino(r.collegato, r.spento_ms)}{r.nome}
                    <button onClick={() => rinomina(r.nome)} title={t("console.pannelli.rinomina")}
                      style={{ marginLeft: 6, background: "transparent", border: "none", cursor: "pointer", color: "var(--brand-text-muted, #94a3b8)", fontSize: 12 }}><Icona emoji="✎" /></button>
                    {r.da_riabbinare && (
                      <div data-testid={`da-riabbinare-${r.nome}`}
                        style={{ fontSize: 11, color: "var(--brand-warning-soft, #fbbf24)", marginTop: 2, maxWidth: 360 }}>
                        {t("console.pannelli.daRiabbinare")}
                      </div>
                    )}
                  </td>
                  <td>
                    {aziende.length > 0 ? (
                      <select value={r.azienda} title={t("console.pannelli.spostaAiuto")}
                        onChange={(e) => void sposta(r.nome, e.target.value)}
                        style={{ background: "var(--brand-bg, #0f172a)", color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, fontSize: 12 }}>
                        {/* Il segmento di oggi c'è sempre, anche se l'azienda
                            non è più nell'elenco: altrimenti il menù mostrerebbe
                            un'azienda diversa da quella vera. */}
                        {!aziende.some((a) => a.segmento === r.azienda) && (
                          <option value={r.azienda}>{r.azienda}</option>
                        )}
                        {aziende.map((a) => (
                          <option key={a.segmento} value={a.segmento}>{a.nome}</option>
                        ))}
                      </select>
                    ) : r.azienda}
                  </td>
                  <td style={{ fontFamily: FONT_IDE_MONO, fontSize: 11 }}>{r.hw}</td>
                  <td style={{ fontSize: 11 }}>{quando(r.ultimo_ms)}</td>
                  <td>
                    <select value={r.stato} onChange={(e) => cambia(r.nome, e.target.value as Riga["stato"])}
                      style={{ background: "var(--brand-bg, #0f172a)", color: r.stato === "bandito" ? "var(--hmi-danger-text, #fca5a5)" : "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, fontSize: 12 }}>
                      <option value="attivo">{t("console.pannelli.attivo")}</option>
                      <option value="sospeso">{t("console.pannelli.sospeso")}</option>
                      <option value="bandito">{t("console.pannelli.bandito")}</option>
                    </select>
                  </td>
                  <td style={{ whiteSpace: "nowrap" }}>
                    <label title={t("console.pannelli.schermoAiuto")} style={{ fontSize: 12, display: "inline-flex", alignItems: "center", gap: 4 }}>
                      <input type="checkbox" checked={!r.schermo_spento}
                        data-testid={`schermo-acceso-${r.nome}`}
                        onChange={(e) => void impostaSchermo(r.nome, e.target.checked)} />
                      {r.schermo_spento ? t("console.pannelli.schermoSpento") : t("console.pannelli.schermoAcceso")}
                    </label>
                    {!r.schermo_spento && r.collegato && r.stato === "attivo" && (
                      <button onClick={() => void apriSchermo(r.nome)} title={t("console.pannelli.schermoApri")}
                        data-testid={`schermo-apri-${r.nome}`}
                        style={{ marginLeft: 6, background: "transparent", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, cursor: "pointer", color: "var(--brand-text, #e2e8f0)", fontSize: 12, padding: "1px 6px" }}>
                        ↗
                      </button>
                    )}
                    {/* «Copy link» (phase L4 of the remote link): the link of the
                        gateway, `/open/<panel>`, with its login. It is a link to
                        keep, so it shows also while the panel is away; the
                        console has no open page, so the link opens the home. */}
                    {!r.schermo_spento && r.stato === "attivo" && (
                      <button onClick={() => copiaEApriLink(linkCloud(window.location.origin, r.nome), "cloud")}
                        title={t("linkSchermo.pulsanteTitolo")} aria-label={t("linkSchermo.pulsante")}
                        data-testid={`schermo-link-${r.nome}`}
                        style={{ marginLeft: 6, background: "transparent", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, cursor: "pointer", color: "var(--brand-text, #e2e8f0)", fontSize: 12, padding: "1px 6px" }}>
                        <Icona emoji="🔗" />
                      </button>
                    )}
                  </td>
                  <td style={{ whiteSpace: "nowrap", fontSize: 12 }}>
                    <span data-testid={`blocco-${r.nome}`}>{r.blocco_versione ?? t("console.pannelli.bloccoNessuno")}</span>
                    <button onClick={() => void versionCap(r)} title={t("console.pannelli.bloccoTesto")}
                      data-testid={`blocco-azione-${r.nome}`}
                      style={{ marginLeft: 6, background: "transparent", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, cursor: "pointer", color: "var(--brand-text, #e2e8f0)", fontSize: 12, padding: "1px 6px" }}>
                      {t("console.pannelli.bloccoAzione")}
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
      {elenco.dichiarati.length > 0 && (
        <div style={scheda}>
          <span style={titoletto}>{t("console.pannelli.dichiarati")}</span>
          {elenco.dichiarati.map((d) => (
            <div key={d.nome} style={{ fontSize: 13, padding: "3px 0" }}>{pallino(d.collegato, d.spento_ms)}{d.nome} · {d.azienda}</div>
          ))}
        </div>
      )}
      <FinestraLinkHost />
    </div>
  );
}
