import { CampoPassword } from "@/components/CampoPassword";
import { AbbinaPannelloCloud } from "@/config/schede/AbbinaPannelloCloud";
import React, { useCallback, useEffect, useRef, useState } from "react";
import { Trans, useTranslation } from "react-i18next";
import { api, getAuthToken, getBaseUrl, RuntimeUnavailableError, type DiscoveredRuntime, dimenticaVersioneProgetto } from "@/api/client";
import { confermaDopo428, NESSUNA_CONFERMA } from "@/store/conferme428";
import { conferma, modulo } from "@/finestraAvviso/finestraAvviso";
import { chiediInvioUtenti } from "@/config/inviaUtenti";
import { dispositivoDaRuntime } from "@/config/dispositiviRegistrati";
import { segnaUtentiNonInviati, selectIsDirty, useAppStore } from "@/store";
import { INSTALL_HOST, ricorda } from "@/config/campiDispositivo";
import { StatoBootImage } from "@/boot/StatoBootImage";
import { StatoDisplay } from "@/boot/StatoDisplay";
import { ConfigurazioneServizio } from "@/boot/ConfigurazioneServizio";
import { LogicaPlcDelProgetto, OpenplcSulPannello } from "@/boot/OpenplcSulPannello";
import { OriginiIframe } from "@/boot/OriginiIframe";
import { StoricoDispositivo } from "@/boot/StoricoDispositivo";
import { TRANS_COMP } from "@/config/comuni";
import { DevicesTab, registraDispositivo, flushBeforeDeploy } from "@/config/schede/DevicesTab";
import { prefissoGateway } from "@/api/prefisso";
import { Icona } from "@/components/Icona";
import { pannelloDelTunnel } from "@/components/ViewerLink";
import { FONT_IDE_MONO } from "@/ui/fontIde";

const CAMPO_PULL: React.CSSProperties = {
  background: "var(--brand-bg, #020617)", color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)",
  borderRadius: 4, padding: "6px 8px", fontSize: 13,
};
const BOTTONE_PULL: React.CSSProperties = {
  padding: "6px 14px", borderRadius: 5, cursor: "pointer", fontSize: 13,
  border: "1px solid var(--brand-surface-2, #334155)", background: "var(--brand-surface, #1e293b)", color: "var(--brand-text, #e2e8f0)",
};

/** Il modulo del pull (passo 1 → 2): il nome con cui aprire il progetto del
 *  dispositivo, l'omonimo che c'è già, e cosa fare delle modifiche non
 *  salvate. Dentro la cornice della Finestra di avviso (`modulo`, F3). */
function ModuloPull({ iniziale, fine }: { iniziale: PullPrompt; fine: (v: PullPrompt | null) => void }) {
  const { t } = useTranslation();
  const [ask, setAsk] = useState(iniziale);
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 10, width: 528, maxWidth: "100%" }}>
      {ask.savedBy && ask.localVersion && ask.savedBy !== ask.localVersion && (
        <div style={{ fontSize: 12, color: "var(--brand-warning-soft, #fbbf24)", background: "var(--brand-warning-bg, #78350f)", border: "1px solid var(--brand-warning, #f59e0b)", borderRadius: 4, padding: "6px 8px" }}>
          {t("header.migrateConfirm", { savedBy: ask.savedBy, runtime: ask.localVersion })}
          {" "}{t("cfgUi.aggiornamentoDopoApertura")}
        </div>
      )}

      <label style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)", display: "flex", flexDirection: "column", gap: 4 }}>
        {t("cfgUi.importAs")}
        <input
          style={CAMPO_PULL}
          value={ask.name}
          autoFocus
          onChange={(e) => setAsk({ ...ask, name: e.target.value })}
          spellCheck={false}
        />
      </label>
      {ask.localNames.includes(ask.name.trim()) ? (
        <div style={{ fontSize: 12, color: "var(--brand-danger-soft, #fca5a5)" }}>
          <Trans i18nKey="cfgUi.pullExists" values={{ name: ask.name.trim() }} components={TRANS_COMP} />
        </div>
      ) : (
        <div style={{ fontSize: 12, color: "var(--brand-text-subtle, #64748b)" }}>
          {t("cfgUi.noLocalProjectWithThis")}
        </div>
      )}

      <div style={{ fontSize: 12, color: "var(--brand-warning-soft, #fbbf24)" }}>
        <Trans i18nKey="cfgUi.pullBundleCreds" components={TRANS_COMP} />
      </div>

      {ask.dirty && (
        <div style={{ borderTop: "1px solid var(--brand-surface-2, #334155)", paddingTop: 10, display: "flex", flexDirection: "column", gap: 6 }}>
          <div style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)" }}>
            {t("cfgUi.theCurrentlyOpenProjectHas")}
          </div>
          <label style={{ fontSize: 12, color: "var(--brand-text-2, #cbd5e1)", cursor: "pointer" }}>
            <input type="radio" checked={ask.saveFirst} onChange={() => setAsk({ ...ask, saveFirst: true })} style={{ marginRight: 6 }} />
            {t("cfgUi.saveBeforeClosing")}
          </label>
          <label style={{ fontSize: 12, color: "var(--brand-danger-soft, #fca5a5)", cursor: "pointer" }}>
            <input type="radio" checked={!ask.saveFirst} onChange={() => setAsk({ ...ask, saveFirst: false })} style={{ marginRight: 6 }} />
            {t("cfgUi.closeWithoutSavingChangesAre")}
          </label>
        </div>
      )}

      <div style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>
        {t("cfgUi.theZipCopyOfThe")}
      </div>

      <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
        <button type="button" style={BOTTONE_PULL} onClick={() => fine(null)}>{t("common.cancel")}</button>
        <button type="button" data-testid="pull-apri"
          style={{ ...BOTTONE_PULL, background: "var(--brand-primary, #1d4ed8)", border: "1px solid var(--brand-primary-hover, #2563eb)",
            color: "var(--brand-on-primary, #fff)", fontWeight: 600, opacity: ask.name.trim() ? 1 : 0.6 }}
          onClick={() => fine(ask)} disabled={!ask.name.trim()}>
          {t("cfgUi.openInTheIde")}
        </button>
      </div>
    </div>
  );
}

// ── RuntimeConnectionTab ─────────────────────────────────────────────────────

export const RT_URL_KEY  = "hmi.runtime.targetUrl";
export const RT_USER_KEY = "hmi.runtime.targetUser";
const RT_CONN_KEY = "hmi.runtime.connected";

/** URL admin di un device scoperto, con l'host sostituito dall'hostname mDNS
 *  quando disponibile (stabile nel tempo, a differenza dell'IP che può
 *  cambiare per DHCP) — scheme/porta restano quelli di `r.admin_url`, così
 *  non li si duplica/hardcoda qui. Nota: risolto dal browser (fetch/WS), non
 *  dal backend come "Host SSH" — l'affidabilità di `.local` qui dipende dal
 *  sistema dell'utente, non è garantita come lato server. */
function discoveredAdminUrl(r: DiscoveredRuntime): string {
  if (!r.hostname) return r.admin_url;
  try {
    const u = new URL(r.admin_url);
    return `${u.protocol}//${r.hostname}:${u.port}`;
  } catch {
    return r.admin_url;
  }
}

/** Dati raccolti dal pull prima di scrivere qualcosa, in attesa che il modale
 *  di conferma li completi. Il bundle è già in mano e già archiviato: qui si
 *  decide solo con che nome importarlo e cosa fare delle modifiche non salvate. */
type PullPrompt = {
  blob: Blob;
  /** Proposto dal manifest del bundle, modificabile dal maintainer. */
  name: string;
  /** Progetti già presenti in locale: serve a dire "questo lo sostituisci". */
  localNames: string[];
  /** Versione che ha salvato il progetto SUL DISPOSITIVO. */
  savedBy: string | null;
  /** Versione di QUESTO IDE. */
  localVersion: string;
  dirty: boolean;
  saveFirst: boolean;
};

function downloadBlob(blob: Blob, filename: string) {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = filename;
  a.click();
  URL.revokeObjectURL(a.href);
}

export function RuntimeConnectionTab() {
  const { t } = useTranslation();
  const setRemoteConnected = useAppStore((s) => s.setRemoteConnected);
  const remoteConnectedStore = useAppStore((s) => s.remoteConnected);
  // The panel is out of the cloud tunnel now (21-12-2026, App.tsx poll).
  const remoteReachable = useAppStore((s) => s.remoteReachable);
  // A deploy of the header or of a save is running: this one would get 409,
  // as the header's buttons know (test of the rc.29, 23-11-2026).
  const otherDeployRunning = useAppStore((s) => s.remoteDeployStatus === "syncing");
  // Rientro nell'editor dopo il pull: stesse due azioni che App.tsx usa in
  // `onProjectOpened`, prese dallo store invece che passate giù per props.
  const resetProjectState = useAppStore((s) => s.resetProjectState);
  const setNoActiveProject = useAppStore((s) => s.setNoActiveProject);

  const [targetUrl,  setTargetUrl]  = useState(() => localStorage.getItem(RT_URL_KEY)  ?? "");
  const [targetUser, setTargetUser] = useState(() => localStorage.getItem(RT_USER_KEY) ?? "");
  // La password resta qui, nello stato: mai in localStorage (2026-09-09).
  const [targetPass, setTargetPass] = useState("");
  // Il codice di abbinamento (11-10-2026): compare solo quando il target ha
  // risposto che è un pannello nuovo, in attesa. Come la password, mai salvato.
  const [codiceAbbinamento, setCodiceAbbinamento] = useState("");
  const [chiedeCodice, setChiedeCodice] = useState(false);
  const [status, setStatus]         = useState<"idle" | "connecting" | "connected" | "error">("idle");
  const [statusMsg, setStatusMsg]   = useState<string | null>(null);
  // Q49: «Connetti» si è fermato perché il certificato del dispositivo non è
  // quello memorizzato. Il pulsante che segue è l'unico modo di andare avanti,
  // ed è un gesto umano: la fiducia non si rinnova da sola.
  const [certificatoCambiato, setCertificatoCambiato] = useState(false);
  // L'impronta del certificato del dispositivo, e se è stata memorizzata
  // adesso. **Si mostra** (decisione del maintainer, 23-10-2026, domanda di
  // riga 64 del piano CRA): la fiducia al primo contatto era muta — l'impronta
  // entrava in `dispositivi_conosciuti.yaml` prima ancora che il codice di
  // abbinamento venisse chiesto, e al primissimo «Connetti» ci si fidava di
  // chiunque rispondesse. È il modello di SSH: il pannello la dice sul suo
  // schermo, chi vuole confronta. Niente da digitare, nessuna cerimonia nuova.
  const [impronta, setImpronta] = useState<{ valore: string; nuova: boolean } | null>(null);
  const [dimenticandoCert, setDimenticandoCert] = useState(false);
  const [deployLog, setDeployLog]   = useState<string[]>([]);
  // Gli utenti appartengono al progetto: il deploy li porta sul dispositivo come
  // porta le pagine (2026-09-11). Since 16-11-2026 the box starts checked only
  // when they need to travel: first deploy to a panel without users, or users
  // changed since last sent (`/api/remote/users-pending`). Checked until the
  // answer arrives, as before.
  const [sostituisciUtenti, setSostituisciUtenti] = useState(true);
  const [usersReason, setUsersReason] = useState<string | null>(null);
  const [deploying, setDeploying]   = useState(false);
  const [deployDone, setDeployDone] = useState(false);
  const [deletingRemote, setDeletingRemote] = useState(false);
  const [pushingUsers, setPushingUsers] = useState(false);
  const [remoteMsg, setRemoteMsg]   = useState<string | null>(null);
  // Pull: riapertura nell'IDE del progetto che gira sul dispositivo. Il bundle
  // sta qui in attesa della conferma perché scaricarlo NON è distruttivo, e
  // averlo già in mano permette di mostrare nel modale il nome vero letto dal
  // manifest, la collisione coi progetti locali e lo scarto di versione —
  // tutto prima che si tocchi qualcosa.
  const [pullLog, setPullLog]       = useState<string[]>([]);
  const [pulling, setPulling]       = useState(false);
  const [pullDone, setPullDone]     = useState(false);
  const [discovering, setDiscovering] = useState(false);
  const [discovered, setDiscovered]   = useState<DiscoveredRuntime[] | null>(null);
  // "unreachable" = la fetch verso il runtime a cui l'IDE punta e' fallita
  // (tipicamente: cert self-signed non accettato in questo browser, o host
  // giu') — NON significa "zero runtime sulla rete". Prima veniva collassato
  // in discovered=[] e la UI diceva "Nessun runtime trovato": sembrava rotto.
  const [discoverError, setDiscoverError] = useState<"unreachable" | "generic" | null>(null);

  // On mount: remove stale localStorage key, sync actual state from server.
  useEffect(() => {
    localStorage.removeItem(RT_CONN_KEY);
    api.remoteStatus().then((s) => {
      if (s.connected && s.url) {
        setStatus("connected");
        setRemoteConnected(true, s.url);
      }
    }).catch(() => { /* not critical — start as idle */ });
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  // Vero quando il dispositivo e' raggiungibile ma le credenziali non valgono
  // piu': il collegamento non e' «connesso» e non e' «caduto», e chiamarlo in
  // un modo o nell'altro sarebbe mentire in una delle due direzioni.
  const [daRiautenticare, setDaRiautenticare] = useState(false);

  // Risincronizza lo stato locale quando la connessione cambia da FUORI
  // questo componente — es. il pulsante Deploy nell'header (App.tsx) che
  // riconnette/disconnette all'ultimo dispositivo agendo solo sullo store.
  // Senza questo, se la tab è già montata quando succede, `status` resta
  // bloccato sul valore di quando aveva montato (il suo unico sync è
  // l'effetto one-shot sopra), mentre il pulsante Deploy (che legge lo
  // store direttamente) mostra già lo stato corretto — da qui il
  // disallineamento fra i due.
  useEffect(() => {
    if (remoteConnectedStore && status !== "connected") {
      setStatus("connected"); setStatusMsg(null);
    } else if (!remoteConnectedStore && status === "connected") {
      setStatus("idle");
    }
  }, [remoteConnectedStore]); // eslint-disable-line react-hooks/exhaustive-deps

  // Live tag panel: tag-id → {value, quality, ts} from /ws/remote/tags relay.
  type LiveTagEntry = { value: unknown; quality: string; ts: number };
  const [liveTags, setLiveTags] = useState<Map<string, LiveTagEntry>>(new Map());
  const liveWsRef = useRef<WebSocket | null>(null);


  const target = targetUrl.trim().replace(/\/$/, "");

  const saveForm = () => {
    localStorage.setItem(RT_URL_KEY,  target);
    localStorage.setItem(RT_USER_KEY, targetUser.trim());
  };

  const handleDisconnect = useCallback(() => {
    void api.remoteDisconnect().catch(() => {});
    setStatus("idle"); setStatusMsg(null); setDeployLog([]); setDeployDone(false);
    setImpronta(null);
    setRemoteConnected(false);
    window.dispatchEvent(new CustomEvent("hmi:runtime-disconnected"));
  }, [setRemoteConnected]);

  const handleDimenticaCertificato = async () => {
    const host = (() => { try { return new URL(target).hostname; } catch { return ""; } })();
    if (!host) return;
    setDimenticandoCert(true);
    try {
      const r = await api.remoteCertForget(host);
      setStatusMsg(r.messaggio);
      setCertificatoCambiato(false);
      await handleConnect();
    } catch (e: any) {
      setStatusMsg(String(e?.message ?? e));
    } finally {
      setDimenticandoCert(false);
    }
  };

  const handleConnect = async () => {
    if (!target) { setStatusMsg(t("cfgUi.enterTheRuntimeUrl")); return; }
    saveForm();
    setStatus("connecting"); setStatusMsg(null);
    try {
      // Credentials are optional: if the remote has no users defined it
      // accepts connections without authentication.
      const user = targetUser.trim() || undefined;
      const pass = targetPass || undefined;
      const result = await api.remoteConnect(target, user, pass, codiceAbbinamento.trim() || undefined);
      setCertificatoCambiato(result.azione === "certificato-cambiato");
      // Assente su `http://`: non c'è nessuna identità da verificare, e una
      // riga vuota direbbe il contrario.
      setImpronta(result.impronta ? { valore: result.impronta, nuova: result.impronta_nuova === true } : null);
      if (result.azione === "abbinamento-richiesto") setChiedeCodice(true);
      if (result.ok) { setChiedeCodice(false); setCodiceAbbinamento(""); }
      if (!result.ok) throw new Error(result.error ?? t("cfgUi.connectionFailed"));
      setStatus("connected");
      // La nota dice cosa è successo quando è riuscita ma non come chiedevi:
      // p.es. il dispositivo non ha utenti e le credenziali sono state ignorate.
      setStatusMsg(result.nota ?? null);
      setRemoteConnected(true, target);
      window.dispatchEvent(new CustomEvent("hmi:runtime-connected", { detail: { url: target } }));
    } catch (e: any) {
      setStatus("error");
      setStatusMsg(String(e?.message ?? e));
      setRemoteConnected(false);
      window.dispatchEvent(new CustomEvent("hmi:runtime-disconnected"));
    }
  };

  // Poll /api/remote/status every 5 s while connected. Clears state if the
  // local runtime loses the session (restart, token expiry).
  //
  // Guarda anche `autenticato`: un deploy che porta gli utenti del progetto
  // cambia le credenziali del dispositivo, e da quel momento il collegamento
  // c'e' ma non vale piu'. Prima restava verde e ogni azione rispondeva 401
  // senza che niente lo dicesse (16-10-2026).
  useEffect(() => {
    if (status !== "connected") return;
    const id = setInterval(async () => {
      try {
        const s = await api.remoteStatus();
        if (!s.connected) handleDisconnect();
        else setDaRiautenticare(s.autenticato === false);
      } catch { /* network error — keep current state, will retry */ }
    }, 5000);
    return () => clearInterval(id);
  }, [status, handleDisconnect]);

  // Open the /ws/remote/tags relay when connected; close on disconnect.
  useEffect(() => {
    if (status !== "connected") {
      liveWsRef.current?.close();
      liveWsRef.current = null;
      setLiveTags(new Map());
      return;
    }
    const scheme = window.location.protocol === "https:" ? "wss" : "ws";
    const token  = getAuthToken();
    const url    = `${scheme}://${window.location.host}/ws/remote/tags${token ? `?token=${encodeURIComponent(token)}` : ""}`;
    const ws = new WebSocket(url);
    liveWsRef.current = ws;
    ws.onopen = () => ws.send(JSON.stringify({ type: "subscribe", tags: ["*"] }));
    ws.onmessage = (ev) => {
      try {
        type WireEntry = { id: string; value: unknown; quality: string; ts: number };
        type WireMsg = { type: string; tags?: WireEntry[]; changed?: WireEntry[] };
        const msg = JSON.parse(ev.data as string) as WireMsg;
        if (msg.type === "snapshot" && msg.tags) {
          const m = new Map<string, LiveTagEntry>();
          for (const t of msg.tags) m.set(t.id, { value: t.value, quality: t.quality, ts: t.ts });
          setLiveTags(m);
        } else if (msg.type === "delta" && msg.changed) {
          setLiveTags((prev) => {
            const m = new Map(prev);
            for (const t of msg.changed!) m.set(t.id, { value: t.value, quality: t.quality, ts: t.ts });
            return m;
          });
        }
      } catch { /* ignore malformed frames */ }
    };
    ws.onerror = () => { ws.close(); };
    return () => { ws.close(); liveWsRef.current = null; };
  }, [status]);

  const handleDownloadCert = async () => {
    // Via backend (proxy /api/remote/cert), non fetch diretta browser->target:
    // quella fallirebbe proprio finche' il cert non e' gia' accettato, che e'
    // l'unico momento in cui questo pulsante serve. curl resta solo come
    // ultima spiaggia nel messaggio d'errore (backend che non raggiunge l'host).
    try {
      const res = await api.downloadRemoteCert(target);
      const blob = await res.blob();
      const a = document.createElement("a");
      a.href = URL.createObjectURL(blob);
      a.download = "sws.crt";
      a.click();
      URL.revokeObjectURL(a.href);
    } catch (e: any) {
      setStatusMsg(t("cfgUi.certDownloadFailed", { message: e?.message ?? e, target }));
    }
  };

  const handleDiscover = async () => {
    setDiscovering(true);
    setDiscovered(null);
    setDiscoverError(null);
    try {
      const found = await api.discoverRuntimes();
      setDiscovered(found);
    } catch (e) {
      setDiscoverError(e instanceof RuntimeUnavailableError ? "unreachable" : "generic");
    } finally {
      setDiscovering(false);
    }
  };



  // Q51: prima si chiede al server se c'è il repo; solo allora si caricano i
  // Gli effetti dell'installazione — il flag del repo, la destinazione
  // proposta dal dispositivo connesso, la variante immagine, l'azzeramento
  // del sondaggio — sono passati a InstallTab il 25-09-2026 con la scheda.

  /** L'host scelto dalla ricerca in rete si propone anche all'Installazione,
   *  che è un'altra scheda dal 25-09-2026 (decisione del maintainer: è
   *  l'unica scrittura incrociata voluta — lì il dispositivo è lo stesso, e
   *  ridigitarlo sarebbe solo fastidio). */
  const scegliHost = (h: string) => {
    ricorda(INSTALL_HOST, h);
  };





  /** Toglie dal known_hosts di questo PC le chiavi del dispositivo e rilancia
   *  il deploy. Ci si arriva solo dal pulsante che compare quando ssh si è
   *  fermato per quel motivo: la chiave non si cancella mai da sola. */



  /** La metà che parla col server. Dopo un 428 si chiede a chi guarda
   *  (`confermaDopo428`, la stessa catena della testata e di Dispositivi) e si
   *  rifà la richiesta con la conferma data: il server non chiede due volte la
   *  stessa cosa. */
  const eseguiDeploy = async (): Promise<void> => {
      let conferme = NESSUNA_CONFERMA;
      let res: Response;
      // 428: il server ha guardato e si è fermato **prima** di toccare qualcosa.
      // La decisione è di chi guarda lo schermo, non del codice.
      for (;;) {
        res = await api.deployToRuntime({ replaceUsers: sostituisciUtenti, ...conferme });
        if (res.status !== 428) break;
        const esito = await confermaDopo428(await res.clone().json().catch(() => ({})), conferme);
        if (esito.tipo === "riprova") { conferme = esito.conferme; continue; }
        if (esito.tipo === "annullato") { setDeployLog((l) => [...l, "✗ " + t("cfg.deployAnnullato")]); return; }
        if (esito.tipo === "serve-admin") { setDeployLog((l) => [...l, "✗ " + t("abbinamento.serveAdminBreve")]); return; }
        break;
      }

      if (!res.ok || !res.body) {
        // Il corpo è dove il server mette la frase utile: «Un deploy è già in
        // corso», «Nessun runtime remoto connesso», «Nessun progetto attivo».
        // Buttarlo via lasciava a schermo un «409 Conflict» che non dice niente
        // a nessuno — successo il 2026-09-08, e la diagnosi è costata più della
        // causa. Lo stato resta, in coda: serve a chi legge un registro.
        const dett = await res.text().catch(() => "");
        const spiegazione = dett.trim();
        throw new Error(spiegazione
          ? t("cfgUi.deployFailedReason", { reason: spiegazione, status: res.status })
          : t("cfgUi.deployFailedStatus", { status: res.status, statusText: res.statusText }));
      }
      const reader = res.body.getReader();
      const dec = new TextDecoder();
      while (true) {
        const { done, value } = await reader.read();
        if (done) break;
        dec.decode(value).split("\n").filter(Boolean).forEach((line) =>
          setDeployLog((l) => [...l, line])
        );
      }
  };

  const handleDeploy = async () => {
    setDeploying(true); setDeployLog([]); setDeployDone(false);
    useAppStore.setState({ utentiNonInviati: null });
    try {
      const ok = await flushBeforeDeploy((m) => setDeployLog((l) => [...l, m]));
      if (!ok) { setDeploying(false); return; }
      await eseguiDeploy();
      setDeployDone(true);
      // The box «Replace users too» is here: with it off, the bar says which
      // users differ on the panel (collaudo on the test runtime, 19-12-2026:
      // this button had no bar, only the header deploy had it).
      if (!sostituisciUtenti) void segnaUtentiNonInviati();
    } catch (e: any) {
      setDeployLog((l) => [...l, `✗ ${e?.message ?? String(e)}`]);
    } finally {
      setDeploying(false);
    }
  };

  /** Passo 1 del pull: solo letture. Scarica il bundle, lo archivia subito come
   *  .zip, e apre il modale di conferma. Niente qui tocca il progetto locale. */
  const handlePullProject = async () => {
    setPulling(true); setPullLog([]); setPullDone(false);
    const log = (m: string) => setPullLog((l) => [...l, m]);
    try {
      // Scarto di versione: `project_saved_by` è del progetto SUL DISPOSITIVO,
      // `runtime_version` è di QUESTO IDE. È lo stesso confronto del pulsante
      // "⚠ Aggiorna progetto", mostrato qui prima e non dopo.
      let savedBy: string | null = null;
      let localVersion = "";
      try {
        const [remote, local] = await Promise.all([
          api.remoteGetSystemStatus(),
          api.getSystemStatus(),
        ]);
        savedBy = remote.project_saved_by;
        localVersion = local.runtime_version;
        if (remote.active_project) log(t("cfgUi.deviceProject", { name: remote.active_project }));
      } catch { /* non bloccante: l'avviso di versione è un di più, non il flusso */ }

      log(t("cfgUi.downloadingTheProjectFromThe"));
      const res = await api.pullRemoteProject();
      const suggested = res.headers.get("X-Project-Name") || t("cfgUi.project2");
      const blob = await res.blob();
      log(t("cfgUi.scaricatoKb", { nome: suggested, kb: (blob.size / 1024).toFixed(1) }));

      // ARCHIVIO, subito: il .zip esce dal browser prima che qualsiasi cosa
      // tocchi il disco. Se il resto del flusso va storto — o se l'aggiornamento
      // di formato che l'IDE offrirà dopo rovina qualcosa — questa copia del
      // progetto com'era sul dispositivo esiste già.
      const stamp = new Date().toISOString().slice(0, 10);
      downloadBlob(blob, `${suggested}-dal-runtime-${stamp}.zip`);
      log(t("cfgUi.copiaSicurezzaScaricata", { file: `${suggested}-dal-runtime-${stamp}.zip` }));

      const locals = await api.listProjects().catch(() => []);
      // Una finestra e non tre `confirm()` di fila: il nome, l'avviso che c'è
      // già in locale e la scelta sulle modifiche non salvate vanno visti
      // insieme. Dal 05-11-2026 sta nella cornice della Finestra di avviso (F3).
      const ask = await modulo<PullPrompt>({
        titolo: t("cfgUi.reopenTheDeviceSProject"),
        corpo: (fine) => (
          <ModuloPull fine={fine} iniziale={{
            blob,
            name: suggested,
            // Solo quelli in RADICE: l'importazione crea li, quindi solo li puo
            // esserci un omonimo da sostituire. Un progetto con lo stesso nome in
            // una cartella d'azienda non e in conflitto con niente, e offrirsi di
            // cancellarlo sarebbe offrirsi di cancellare il progetto sbagliato.
            localNames: locals.filter((p) => p.riferimento?.startsWith("-/")).map((p) => p.name),
            savedBy,
            localVersion,
            dirty: selectIsDirty(useAppStore.getState()),
            saveFirst: true,
          }} />
        ),
      });
      if (!ask) { setPullDone(true); return; }
      await handlePullConfirm(ask);
    } catch (e: any) {
      log(`✗ ${e?.message ?? String(e)}`);
      setPullDone(true);
    } finally {
      setPulling(false);
    }
  };

  /** Passo 2 del pull: da qui in poi si scrive. Confermato dal modulo. */
  const handlePullConfirm = async (ask: PullPrompt) => {
    const name = ask.name.trim();
    setPulling(true);
    const log = (m: string) => setPullLog((l) => [...l, m]);
    try {
      if (ask.dirty && ask.saveFirst) {
        if (!await flushBeforeDeploy(log)) { setPulling(false); return; }
      } else if (ask.dirty) {
        log(t("cfgUi.modificheScartate"));
      }

      log(t("cfgUi.closingTheOpenProject"));
      await api.closeProject();

      // L'upload rifiuta con 409 se la cartella esiste già: per sovrascrivere
      // bisogna rimuoverla. Si può farlo solo ora, a progetto chiuso — a
      // progetto attivo la delete risponderebbe 409 a sua volta.
      if (ask.localNames.includes(name)) {
        log(t("cfgUi.removingLocalSameName", { name }));
        // L'import da un dispositivo arriva sempre nella radice, cioe
        // nell'azienda implicita: e da li che va tolto l'omonimo.
        await api.deleteProject(`-/${name}`);
      }

      log(`Import come "${name}"…`);
      const created = await api.uploadProjectZip(ask.blob, name);
      log(t("cfgUi.aperturaDi", { nome: created.name }));
      await api.openProject(created.riferimento);
      // Q30: la versione vista è quella del progetto di **prima**. Tenerla
      // farebbe rifiutare il primo salvataggio su quello nuovo con un 409 che
      // non ha nessuna corsa dietro — un conflitto inventato insegna a
      // ignorare i conflitti veri.
      dimenticaVersioneProgetto();

      // Backup lato IDE dello stato appena importato: integro, prima di
      // qualunque modifica e prima dell'aggiornamento di formato che il
      // pulsante "⚠ Aggiorna progetto" offrirà se le versioni divergono.
      try {
        const b = await api.createBackup();
        log(t("cfgUi.backupNelRuntimeIde", { nome: b.name }));
      } catch (e: any) {
        log(t("cfgUi.backupFailedOpen", { message: e?.message ?? String(e) }));
      }

      log(t("cfgUi.deviceProjectOpenedInThe"));
      setPullDone(true);

      // Stessa sequenza di `onProjectOpened` in App.tsx: si svuota lo stato del
      // progetto precedente PRIMA di dichiarare che ce n'è uno attivo, così
      // l'editor rimonta vuoto invece di mostrare per un istante le pagine di
      // quello vecchio mentre arrivano quelle nuove.
      resetProjectState();
      setNoActiveProject(false);
    } catch (e: any) {
      log(`✗ ${e?.message ?? String(e)}`);
      setPullDone(true);
    } finally {
      setPulling(false);
    }
  };

  const handleDeleteRemoteProject = async () => {
    if (!(await conferma({ testo: t("cfg.deleteRemoteProjectConfirm"), pericolo: true, si: t("cfgUi.deleteProjectOnTheRuntime") }))) return;
    setDeletingRemote(true); setRemoteMsg(null);
    try {
      await api.remoteDeleteProject();
      setRemoteMsg(t("cfgUi.projectDeletedFromTheRuntime"));
    } catch (e: any) {
      setRemoteMsg(`✗ ${e?.message ?? String(e)}`);
    } finally {
      setDeletingRemote(false);
    }
  };

  // Allinea gli account **senza** ridistribuire il progetto: dall'11-09-2026 il
  // deploy li porta già (gli utenti appartengono al progetto), ma qui si mandano
  // da soli — utile quando sul dispositivo gira lo stesso progetto e sono
  // cambiate solo le password. Chiede conferma perché invalida le sessioni
  // aperte sul dispositivo.
  const handlePushUsers = async () => {
    // The panel compares first, and the person chooses (19-12-2026).
    const tieni = await chiediInvioUtenti();
    if (tieni === null) return;
    setPushingUsers(true); setRemoteMsg(null);
    try {
      const res = await api.pushUsersToRuntime(tieni);
      setRemoteMsg(t("cfgUi.usersSent", { count: res.users }) + (res.note ? " " + res.note : ""));
    } catch (e: any) {
      setRemoteMsg(`✗ ${e?.message ?? String(e)}`);
    } finally {
      setPushingUsers(false);
    }
  };

  const INPUT: React.CSSProperties = {
    background: "var(--brand-bg, #020617)", color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)",
    borderRadius: 4, padding: "6px 8px", fontSize: 13,
  };
  const BTN: React.CSSProperties = {
    padding: "6px 14px", borderRadius: 5, cursor: "pointer", fontSize: 13,
    border: "1px solid var(--brand-surface-2, #334155)", background: "var(--brand-surface, #1e293b)", color: "var(--brand-text, #e2e8f0)",
  };
  const BTN_PRIMARY: React.CSSProperties = {
    ...BTN, background: "var(--hmi-accent, #1d4ed8)", border: "1px solid var(--brand-primary-hover, #2563eb)", color: "var(--hmi-on-accent, #fff)", fontWeight: 600,
  };
  const BTN_RED: React.CSSProperties = {
    ...BTN, background: "var(--hmi-danger-bg, #450a0a)", border: "1px solid var(--hmi-danger-border, #dc2626)", color: "var(--brand-danger-soft, #fca5a5)",
  };

  const connected = status === "connected";
  const avvisoConnessione = connected && (daRiautenticare || !remoteReachable);
  useEffect(() => {
    if (status !== "connected") return;
    let live = true;
    api.remoteUsersPending()
      .then((r) => { if (live) { setSostituisciUtenti(r.send); setUsersReason(r.reason); } })
      .catch(() => { /* unknown: the box stays checked */ });
    return () => { live = false; };
  }, [status, deployDone]);
  let hostLabel = target;
  try { hostLabel = new URL(target).host; } catch { /* keep raw */ }

  return (
    <div style={{ padding: 24, maxWidth: 600, display: "flex", flexDirection: "column", gap: 20 }}>
      {/* L'abbinamento dal cloud (11-10-2026): solo dietro il gateway. Abbinato
          il pannello, il suo indirizzo e l'utente finiscono qui sotto: resta
          «Connetti». */}
      <AbbinaPannelloCloud onAbbinato={(url) => {
        if (connected) handleDisconnect();
        setTargetUrl(url);
        setTargetUser("");
        setStatusMsg(t("abbinamento.cloudOraConnetti"));
      }} />
      {/* Connection config */}
      <section>
        <div style={{ fontSize: 13, fontWeight: 600, color: "var(--brand-text-muted, #94a3b8)", marginBottom: 12, textTransform: "uppercase", letterSpacing: 1 }}>
          {t("cfgUi.remoteRuntimeConnection")}
        </div>
        <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
          <label style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>{t("cfg.targetRuntimeUrl")}</label>
          <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
            <input style={{ ...INPUT, flex: 1, boxSizing: "border-box" }}
              placeholder="https://10.0.1.10:7444"
              value={targetUrl}
              onChange={(e) => { setTargetUrl(e.target.value); if (connected) handleDisconnect(); }}
            />
            <button
              style={{ ...BTN, whiteSpace: "nowrap", flexShrink: 0 }}
              title={t("cfg.openHealthTls")}
              disabled={!target}
              onClick={() => { if (target) window.open(`${target}/health`, "_blank"); }}
            >{t("cfgUi.accettaCertTls")}</button>
            <button
              style={{ ...BTN, whiteSpace: "nowrap", flexShrink: 0 }}
              title={t("cfg.discoverMdns")}
              disabled={discovering}
              onClick={handleDiscover}
            >{discovering ? t("cfgUi.cerco") : t("cfgUi.findRuntime")}</button>
          </div>
          {discoverError && (
            <div style={{ background: "var(--brand-bg, #0f172a)", border: "1px solid var(--brand-warning, #f59e0b)", borderRadius: 4, padding: "8px 10px", display: "flex", flexDirection: "column", gap: 6 }}>
              <span style={{ fontSize: 12, color: "var(--brand-warning, #f59e0b)" }}>
                {discoverError === "unreachable" ? t("cfg.discoverUnreachable") : t("cfg.discoverFailed")}
              </span>
              {discoverError === "unreachable" && (
                <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                  <button
                    style={{ ...BTN, whiteSpace: "nowrap" }}
                    onClick={() => window.open(`${getBaseUrl()}/health`, "_blank")}
                  >{t("cfg.discoverAcceptCert")}</button>
                  <button
                    style={{ ...BTN, whiteSpace: "nowrap" }}
                    onClick={() => window.location.reload()}
                  >{t("cfg.discoverReload")}</button>
                </div>
              )}
            </div>
          )}
          {discovered !== null && (
            <div style={{ background: "var(--brand-bg, #0f172a)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, padding: "6px 8px" }}>
              {discovered.length === 0
                ? <span style={{ fontSize: 12, color: "var(--brand-text-subtle, #64748b)" }}>{t("cfg.noRuntimeFound")}</span>
                : discovered.map((r) => (
                    <div
                      key={r.admin_url}
                      style={{ display: "flex", alignItems: "center", gap: 8, padding: "3px 0",
                        borderBottom: "1px solid var(--brand-surface, #1e293b)", cursor: "pointer" }}
                      onClick={() => {
                        setTargetUrl(discoveredAdminUrl(r));
                        // L'hostname mDNS (stabile, a differenza dell'IP che può
                        // cambiare per DHCP) va bene per Host SSH — risolto dal
                        // resolver del sistema operativo del backend, non dal
                        // browser. Se assente (runtime più vecchio di questo
                        // campo), ripiega sull'IP come prima.
                        if (r.tunnel) {
                          // Dal tunnel non c'è un host da raggiungere in SSH:
                          // l'host dell'URL sarebbe il gateway.
                        } else if (r.hostname) {
                          scegliHost(r.hostname);
                        } else {
                          try { scegliHost(new URL(r.admin_url).hostname); } catch { /* invalid URL — leave Host SSH untouched */ }
                        }
                        if (connected) handleDisconnect();
                        setDiscovered(null);
                      }}
                    >
                      <span style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)", flex: 1 }}>
                        {r.hostname || r.name}{r.version ? ` v${r.version}` : ""}
                      </span>
                      {/* Pill solo sui runtime in container: dice quale procedura
                          di aggiornamento usare (install-container.sh / immagine)
                          invece del deploy del binario nudo. Un runtime nativo
                          non ha pill — e nemmeno uno più vecchio di questo
                          campo, che non lo annuncia: l'assenza non afferma
                          niente. */}
                      {r.tunnel && (
                        <span
                          title={t("cfg.discoverTunnelTitle")}
                          style={{
                            fontSize: 10, lineHeight: 1.6, padding: "0 6px", borderRadius: 999,
                            whiteSpace: "nowrap", flexShrink: 0,
                            color: "var(--brand-primary-testo, #38bdf8)",
                            background: "var(--brand-surface, #1e293b)",
                            border: "1px solid var(--brand-surface-2, #334155)",
                          }}
                        >{t("cfg.discoverTunnel")}</span>
                      )}
                      {r.container && (
                        <span
                          title={t("cfgUi.containerRuntime", { name: r.container })}
                          style={{
                            fontSize: 10, lineHeight: 1.6, padding: "0 6px", borderRadius: 999,
                            whiteSpace: "nowrap", flexShrink: 0,
                            color: "var(--brand-primary-testo, #38bdf8)",
                            background: "var(--brand-surface, #1e293b)",
                            border: "1px solid var(--brand-surface-2, #334155)",
                          }}
                        ><Icona emoji="📦" /> {r.container}</span>
                      )}
                      <span style={{ fontSize: 11, color: "var(--brand-text-subtle, #94a3b8)" }}>{discoveredAdminUrl(r)}</span>
                      {/* Q50: il discovery non butta più via quello che trova. */}
                      <button
                        style={{ padding: "1px 8px", borderRadius: 4, cursor: "pointer", fontSize: 11, flexShrink: 0, border: "1px solid var(--brand-primary-hover, #2563eb)", background: "var(--hmi-select-bg, #1e3a5f)", color: "var(--hmi-select-text, #93c5fd)" }}
                        title={t("cfg.devicesAddToListTitle")}
                        onClick={(e) => {
                          e.stopPropagation();
                          const n = dispositivoDaRuntime(r, discoveredAdminUrl(r));
                          registraDispositivo(n)
                            .then(() => setStatusMsg(t("cfg.devicesAdded", { label: n.label })))
                            .catch((err) => setStatusMsg(t("cfg.devicesSaveFailed", { err: String(err) })));
                        }}>
                        {t("cfg.devicesAddToList")}
                      </button>
                    </div>
                  ))
              }
            </div>
          )}
          <span style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)" }}>
            {t("cfgUi.porteSpiega")}
          </span>
          {/* «SWS» nell'etichetta, e il perché sotto: questi sono gli utenti
              applicativi del progetto (users.yaml), non l'utente SSH del
              dispositivo che il wizard di installazione chiede poche righe più
              giù. Le due coppie di campi si chiamavano tutte «Utente» e
              «Password»: il 2026-09-11 il maintainer ha messo qui le credenziali
              SSH e si è visto rifiutare la connessione. */}
          <div style={{ display: "flex", gap: 8 }}>
            <div style={{ flex: 1 }}>
              <label style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)", display: "block", marginBottom: 4 }}>{t("cfg.swsUser")} <span style={{ color: "var(--brand-text-subtle, #94a3b8)" }}>{t("cfg.optional")}</span></label>
              <input style={{ ...INPUT, width: "100%", boxSizing: "border-box" }}
                placeholder={t("cfg.emptyIfNoUsers")} value={targetUser}
                onChange={(e) => setTargetUser(e.target.value)} />
            </div>
            <div style={{ flex: 1 }}>
              <label style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)", display: "block", marginBottom: 4 }}>{t("cfg.swsPassword")} <span style={{ color: "var(--brand-text-subtle, #94a3b8)" }}>{t("cfg.optional")}</span></label>
              <CampoPassword style={{ ...INPUT, width: "100%", boxSizing: "border-box" }}
                placeholder="••••••••" value={targetPass}
                onChange={(e) => setTargetPass(e.target.value)}
                onKeyDown={(e) => e.key === "Enter" && !connected && handleConnect()} />
            </div>
          </div>
          <span style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", lineHeight: 1.4 }}>
            {t("cfg.swsCredentialsHint")}
          </span>
          {chiedeCodice && !connected && (
            <div>
              <label style={{ fontSize: 11, color: "var(--brand-warning-soft, #fbbf24)", display: "block", marginBottom: 4 }}>
                {t("abbinamento.codiceConnetti")}
              </label>
              <input
                data-testid="codice-abbinamento-connetti"
                style={{ ...INPUT, width: "100%", boxSizing: "border-box", fontFamily: FONT_IDE_MONO, letterSpacing: 1 }}
                placeholder="XXXX-XXXX-XXXX-XXXX" value={codiceAbbinamento} spellCheck={false}
                onChange={(e) => setCodiceAbbinamento(e.target.value)}
                onKeyDown={(e) => e.key === "Enter" && handleConnect()} />
              <span style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", lineHeight: 1.4 }}>
                {t("abbinamento.codiceConnettiAiuto")}
              </span>
            </div>
          )}
          <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
            {!connected && (
              <button style={BTN_PRIMARY} onClick={handleConnect} disabled={status === "connecting"}>
                {status === "connecting" ? t("cfgUi.connecting") : t("cfgUi.connetti")}
              </button>
            )}
            {connected && (
              <button style={BTN_RED} onClick={handleDisconnect}>{t("cfg.disconnect")}</button>
            )}
            <button style={BTN} onClick={handleDownloadCert} disabled={!target} title={t("cfg.downloadTargetCert")}>
              {t("cfgUi.downloadTlsCert")}
            </button>
          </div>
        </div>
      </section>

      {/* The address book of panels, under the address (04-12-2026, phase E of
          docs/archive/2026-12-04-deploy-utenti-e-connessione.md): it was the
          menu entry «Devices», easy to confuse with this one. Not in the
          cloud, where panels enter by pairing and the book stays empty. */}
      {!prefissoGateway() && (
        <details data-testid="saved-panels">
          <summary style={{ cursor: "pointer", fontSize: 13, fontWeight: 600, color: "var(--brand-text-muted, #94a3b8)" }}>
            {t("cfgUi.savedPanels")}
          </summary>
          <div style={{ marginTop: 8 }}>
            <DevicesTab />
          </div>
        </details>
      )}

      {/* Status. «Not connected now» (21-12-2026): the target stays, the
          panel comes back by itself through the tunnel. */}
      <section data-testid="stato-connessione" style={{
        padding: "10px 14px", borderRadius: 6,
        background: avvisoConnessione ? "var(--hmi-warning-bg, #2a1a02)" : connected ? "var(--hmi-success-bg, #052e16)" : status === "error" ? "var(--hmi-danger-bg, #1c0a0a)" : "var(--brand-bg, #0f172a)",
        border: `1px solid ${avvisoConnessione ? "var(--brand-warning, #f59e0b)" : connected ? "var(--hmi-success-border, #16a34a)" : status === "error" ? "var(--hmi-danger-border, #dc2626)" : "var(--brand-surface, #1e293b)"}`,
      }}>
        {connected && (
          !remoteReachable ? (
            <span style={{ color: "var(--brand-warning, #f59e0b)", fontWeight: 600, fontSize: 13 }}>
              ▲ {t("cfg.pannelloNonCollegato", { host: pannelloDelTunnel(target, window.location.origin) ?? hostLabel })}
            </span>
          ) : daRiautenticare ? (
            <span style={{ color: "var(--brand-warning, #f59e0b)", fontWeight: 600, fontSize: 13 }}>
              ▲ {t("cfg.daRiautenticare", { host: hostLabel })}
            </span>
          ) : (
            <span style={{ color: "var(--brand-success-soft, #4ade80)", fontWeight: 600, fontSize: 13 }}>
              {t("cfgUi.connessoA", { host: hostLabel })}
            </span>
          )
        )}
        {status === "idle" && (
          <span style={{ color: "var(--brand-text-subtle, #94a3b8)", fontSize: 13 }}>{t("cfg.notConnected")}</span>
        )}
        {status === "connecting" && (
          <span style={{ color: "var(--brand-text-muted, #94a3b8)", fontSize: 13 }}>{t("cfgUi.connecting2")}</span>
        )}
        {status === "error" && (
          <span style={{ color: "var(--brand-danger-soft, #fca5a5)", fontSize: 13, whiteSpace: "pre-wrap" }}>✗ {statusMsg}</span>
        )}
          {status === "error" && certificatoCambiato && (
            <div style={{ marginTop: 8 }}>
              <button
                style={{ ...BTN_PRIMARY, opacity: dimenticandoCert ? 0.6 : 1 }}
                disabled={dimenticandoCert}
                onClick={() => void handleDimenticaCertificato()}>
                {dimenticandoCert ? t("cfg.certForgetting") : t("cfg.certForget")}
              </button>
            </div>
          )}
        {status !== "error" && statusMsg && (
          <span style={{ color: "var(--brand-danger-soft, #fca5a5)", fontSize: 12, display: "block", marginTop: 4, whiteSpace: "pre-wrap" }}>{statusMsg}</span>
        )}
        {status === "connected" && impronta && (
          <div style={{ marginTop: 10, fontSize: 12, lineHeight: 1.5 }}>
            <div style={{ color: "var(--brand-text-muted, #94a3b8)" }}>{t("cfgUi.improntaTitolo")}</div>
            <code style={{ display: "block", fontFamily: FONT_IDE_MONO, fontSize: 11, wordBreak: "break-all", color: "var(--brand-text, #e2e8f0)", margin: "2px 0 4px" }}>
              {impronta.valore}
            </code>
            <div style={{ color: impronta.nuova ? "var(--brand-warning-soft, #fcd34d)" : "var(--brand-text-subtle, #64748b)" }}>
              {impronta.nuova ? t("cfgUi.improntaNuova") : t("cfgUi.improntaNota")}
            </div>
          </div>
        )}
      </section>

      {/* Deploy */}
      {connected && (
        <section>
          <div style={{ fontSize: 13, fontWeight: 600, color: "var(--brand-text-muted, #94a3b8)", marginBottom: 12, textTransform: "uppercase", letterSpacing: 1 }}>
            {t("cfgUi.deployProject")}
          </div>
          <p style={{ fontSize: 12, color: "var(--brand-text-subtle, #94a3b8)", margin: "0 0 10px" }}>
            {t("cfgUi.exportsTheActiveProjectAnd")}
          </p>
          <label style={{ display: "flex", alignItems: "flex-start", gap: 6, cursor: "pointer", margin: "0 0 10px" }}>
            <input type="checkbox" checked={sostituisciUtenti}
              onChange={(e) => setSostituisciUtenti(e.target.checked)} />
            <span style={{ fontSize: 12, color: "var(--brand-text-2, #cbd5e1)" }}>
              {t("cfg.deployReplaceUsers")}
              <span style={{ display: "block", fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)" }}>
                {t("cfg.deployReplaceUsersHint")}
                {usersReason && <> {t(`cfg.deployUsersReason.${usersReason}`)}</>}
              </span>
            </span>
          </label>
          {!deployDone && (
            <button style={{ ...BTN_PRIMARY, opacity: deploying || otherDeployRunning ? 0.6 : 1 }}
              onClick={handleDeploy} disabled={deploying || otherDeployRunning}>
              {deploying ? t("cfgUi.deployInCorso") : t("cfgUi.deployActiveProject")}
            </button>
          )}
          {deployLog.length > 0 && (
            <div style={{
              marginTop: 10, background: "var(--brand-bg, #020617)", border: "1px solid var(--brand-surface, #1e293b)",
              borderRadius: 4, padding: "8px 10px", maxHeight: 180, overflowY: "auto",
              fontFamily: FONT_IDE_MONO, fontSize: 12,
            }}>
              {deployLog.map((l, i) => (
                <div key={i} style={{ color: l.startsWith("✗") ? "var(--brand-danger-soft, #f87171)" : l.startsWith("🚀") ? "var(--brand-success-soft, #4ade80)" : "var(--brand-text-muted, #94a3b8)" }}>{l}</div>
              ))}
            </div>
          )}
          {deployDone && (
            <button style={{ ...BTN, marginTop: 8 }} onClick={() => { setDeployLog([]); setDeployDone(false); }}>
              {t("cfgUi.newDeploy")}
            </button>
          )}

          {/* Danger: rimuovi il progetto attivo dal runtime */}
          <div style={{ marginTop: 16, paddingTop: 12, borderTop: "1px solid var(--brand-surface, #1e293b)" }}>
            <p style={{ fontSize: 12, color: "var(--brand-text-subtle, #94a3b8)", margin: "0 0 8px" }}>
              {t("cfgUi.deletesTheProjectCurrentlyActive")}
            </p>
            <button style={{ ...BTN, opacity: pushingUsers ? 0.6 : 1 }}
              title={t("cfg.pushUsersOnlyTitle")}
              onClick={handlePushUsers} disabled={pushingUsers}>
              {pushingUsers ? t("common.invio") : t("cfgUi.updateUsersOnTheDevice")}
            </button>
            <button style={{ ...BTN_RED, opacity: deletingRemote ? 0.6 : 1 }}
              onClick={handleDeleteRemoteProject} disabled={deletingRemote}>
              {deletingRemote ? t("cfgUi.eliminazione") : t("cfgUi.deleteProjectOnTheRuntime")}
            </button>
            {remoteMsg && (
              <div style={{ marginTop: 8, fontSize: 12, color: remoteMsg.startsWith("✗") ? "var(--brand-danger-soft, #f87171)" : "var(--brand-success-soft, #4ade80)" }}>
                {remoteMsg}
              </div>
            )}
          </div>
        </section>
      )}

      {/* Pull — il verso opposto del Deploy. Sezione separata di proposito: il
          Deploy manda via il progetto locale, questo lo SOSTITUISCE con quello
          del dispositivo, e i due non devono stare a un pixel di distanza. */}
      {connected && (
        <section>
          <div style={{ fontSize: 13, fontWeight: 600, color: "var(--brand-text-muted, #94a3b8)", marginBottom: 12, textTransform: "uppercase", letterSpacing: 1 }}>
            {t("cfgUi.reopenTheDeviceSProject")}
          </div>
          <p style={{ fontSize: 12, color: "var(--brand-text-subtle, #94a3b8)", margin: "0 0 10px" }}>
            {t("cfgUi.downloadsTheProjectRunningOn")}
          </p>
          {!pullDone && (
            <button style={{ ...BTN, opacity: pulling ? 0.6 : 1 }}
              onClick={handlePullProject} disabled={pulling || deploying}>
              {pulling ? t("cfgUi.letturaInCorso") : t("cfgUi.reopenTheDeviceSProject2")}
            </button>
          )}
          {pullLog.length > 0 && (
            <div style={{
              marginTop: 10, background: "var(--brand-bg, #020617)", border: "1px solid var(--brand-surface, #1e293b)",
              borderRadius: 4, padding: "8px 10px", maxHeight: 180, overflowY: "auto",
              fontFamily: FONT_IDE_MONO, fontSize: 12,
            }}>
              {pullLog.map((l, i) => (
                <div key={i} style={{ color: l.startsWith("✗") ? "var(--brand-danger-soft, #f87171)" : l.startsWith("⚠") ? "var(--brand-warning-soft, #fbbf24)" : l.startsWith("🚀") ? "var(--brand-success-soft, #4ade80)" : "var(--brand-text-muted, #94a3b8)" }}>{l}</div>
              ))}
            </div>
          )}
          {pullDone && (
            <button style={{ ...BTN, marginTop: 8 }} onClick={() => { setPullLog([]); setPullDone(false); }}>
              {t("cfgUi.close")}
            </button>
          )}
        </section>
      )}


      {/* Remote logs: non più un pannello a parte — confluiscono nello stesso
          log viewer dei log locali (cassetto in basso, ☰ Menu → Log), con
          target prefissato dal nome del dispositivo (18-10-2026) così il filtro esistente li isola. Vedi
          useRemoteLogStream (editor/src/ws/remoteLogStream.ts). */}
      {connected && (
        <section>
          <div style={{ fontSize: 13, fontWeight: 600, color: "var(--brand-text-muted, #94a3b8)", marginBottom: 8, textTransform: "uppercase", letterSpacing: 1 }}>
            {t("cfgUi.logRemoti")}
          </div>
          <span style={{ fontSize: 12, color: "var(--brand-text-subtle, #64748b)" }}>
            <Trans i18nKey="cfgUi.remoteLogsHint" components={TRANS_COMP} />
          </span>
        </section>
      )}

      {/* T-72 F5 — com'è andata l'installazione dell'immagine di boot. */}
      {/* The runtime update and the confirmation after it moved to the entry
          «Update» (04-12-2026, phase E of docs/archive/2026-12-04-deploy-utenti-e-connessione.md). */}
      {connected && (
        <div data-testid="update-moved" style={{ fontSize: 12, color: "var(--brand-text-subtle, #64748b)" }}>
          {t("cfgUi.updateMoved")}
        </div>
      )}

      {/* Il quadlet che viaggia (02-10-2026): la configurazione del servizio. */}
      {connected && <ConfigurazioneServizio />}
      {connected && <OpenplcSulPannello />}
      {/* La logica PLC del progetto (03-11-2026): c'è anche senza pannello. */}
      <LogicaPlcDelProgetto />

      {/* Chi può mostrare il dispositivo in un iframe (C6, 17-10-2026). */}
      {connected && <OriginiIframe />}

      {/* Lo storico del pannello in CSV (18-10-2026): il trend del pannello non
          ha dove salvarlo. */}
      {connected && <StoricoDispositivo />}

      {/* Fase 4: cosa c'è sullo schermo del pannello, e perché. */}
      {connected && <StatoDisplay />}

      {connected && <StatoBootImage />}

      {/* Live tag panel via /ws/remote/tags relay */}
      {connected && (
        <section>
          <div style={{ fontSize: 13, fontWeight: 600, color: "var(--brand-text-muted, #94a3b8)", marginBottom: 8, textTransform: "uppercase", letterSpacing: 1 }}>
            Variabili live ({liveTags.size})
          </div>
          <div style={{
            background: "var(--brand-bg, #020617)", border: "1px solid var(--brand-surface, #1e293b)", borderRadius: 4,
            padding: "6px 8px", maxHeight: 220, overflowY: "auto",
            fontFamily: FONT_IDE_MONO, fontSize: 11,
          }}>
            {liveTags.size === 0
              ? <span style={{ color: "var(--brand-text-subtle, #94a3b8)" }}>{t("cfgUi.noVariablesReceived")}</span>
              : Array.from(liveTags.entries()).slice(0, 50).map(([id, t]) => {
                  const qColor = t.quality === "Good" ? "var(--brand-success-soft, #4ade80)" : t.quality === "Bad" ? "var(--brand-danger-soft, #f87171)" : "var(--hmi-warning-text, #fb923c)";
                  return (
                    <div key={id} style={{ display: "flex", gap: 8, borderBottom: "1px solid var(--brand-bg, #0f172a)", padding: "1px 0" }}>
                      <span style={{ color: "var(--brand-text-subtle, #64748b)", width: 180, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", flexShrink: 0 }} title={id}>{id}</span>
                      <span style={{ color: "var(--brand-text, #e2e8f0)", flex: 1 }}>{JSON.stringify(t.value)}</span>
                      <span style={{ color: qColor, width: 36, textAlign: "right", flexShrink: 0 }}>{t.quality === "Good" ? "OK" : t.quality === "Bad" ? "BAD" : "UNC"}</span>
                    </div>
                  );
                })
            }
          </div>
        </section>
      )}

      {/* L'installazione su dispositivo e la scelta del pacchetto sono una
          scheda sua dal 25-09-2026 (Device › Installazione): è un flusso in
          cinque passi che si percorre una volta, mentre questa scheda serve
          tutti i giorni a parlare con un dispositivo già installato. */}
    </div>
  );
}
