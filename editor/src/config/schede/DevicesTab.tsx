import { CampoPassword } from "@/components/CampoPassword";
import React, { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { api, RuntimeUnavailableError, type DispositivoRete } from "@/api/client";
import { TabellaDispositivi } from "@/config/installazione/TabellaDispositivi";
import { modoAccesso, spiegaCredenzialiMancanti } from "@/config/credenzialiDispositivo";
import { CHIAVE_LEGACY, chiaveUrl, dispositivoDaRete, eGiaInLista, leggiListaLegacy, unisciDispositivo } from "@/config/dispositiviRegistrati";
import type { SavedDevice } from "@/types";
import { selectIsDirty, useAppStore } from "@/store";
import { confermaDopo428, NESSUNA_CONFERMA } from "@/store/conferme428";
import i18n from "@/i18n";
import { RT_URL_KEY, RT_USER_KEY } from "@/config/schede/RuntimeConnectionTab";
import { FONT_IDE_MONO } from "@/ui/fontIde";

// ── T-24 DevicesTab ───────────────────────────────────────────────────────────

// Q50: la lista sta sul server (`/api/devices`). Chi la aggiunge da fuori la
// scheda (i pulsanti «+ Dispositivi» del discovery) passa da qui: legge, unisce,
// scrive. Piccola e rara: due richieste vanno bene.
export async function registraDispositivo(nuovo: SavedDevice): Promise<SavedDevice[]> {
  const attuale = await api.listDevices();
  return api.saveDevices(unisciDispositivo(attuale, nuovo));
}

/** Core deploy logic, reusable from RuntimeConnectionTab and DevicesTab. */
/**
 * Svuota le modifiche non salvate prima di un deploy.
 *
 * Entrambi i percorsi di deploy costruiscono lo ZIP leggendo il progetto **da
 * disco** (`/api/project/export` lato server), quindi senza questo passaggio un
 * deploy con modifiche pendenti spedisce lo stato precedente: i log dicono
 * "completato" e sul dispositivo si continua a vedere la versione vecchia.
 *
 * Ritorna false se il salvataggio è fallito: in quel caso il deploy va annullato
 * invece di pubblicare qualcosa di diverso da ciò che l'autore vede.
 */
export async function flushBeforeDeploy(onLog: (msg: string) => void): Promise<boolean> {
  const st0 = useAppStore.getState();
  if (!selectIsDirty(st0) && st0.saveStatus !== "saving") return true;
  onLog(i18n.t("cfgUi.savingUnsavedChanges"));
  // Not `saveAll()`: with «deploy on save» on, that save started a deploy of
  // its own, and the explicit one got 409 (test of the rc.29, 23-11-2026).
  // This one also waits for a save already running.
  const ok = await useAppStore.getState().saveBeforeDeploy();
  const st = useAppStore.getState();
  if (!ok) {
    onLog(i18n.t("cfgUi.saveFailedDeployCancelled", { reason: st.saveError ?? i18n.t("cfgUi.unknownError") }));
    return false;
  }
  onLog(i18n.t("cfgUi.saved2"));
  return true;
}

/** Il deploy dalla scheda Dispositivi (04-10-2026): **lo stesso del pulsante
 *  Deploy in testata**, passando dal server dell'IDE (`/api/remote/deploy`).
 *
 *  Prima il browser caricava lo ZIP direttamente sul pannello, con regole sue:
 *  un progetto con un altro nome restava sul pannello e il nuovo veniva attivato
 *  senza una domanda; lo stesso nome chiedeva «sovrascrivere?» e poi lo
 *  **cancellava per intero, storico compreso** — al collaudo del 04-10 ha tolto
 *  dal TC620 lo storico di `tc620-sistema` rimandando lo stesso progetto. Ora:
 *  stesso nome → pagine sostituite, database e backup conservati; altro nome →
 *  la domanda che nomina il progetto e il peso del suo storico. */
async function deployToTarget(
  target: string,
  user: string,
  pass: string,
  onLog: (msg: string) => void,
): Promise<boolean> {
  try {
    if (!await flushBeforeDeploy(onLog)) return false;
    // Il server dell'IDE fa il deploy verso il dispositivo **collegato**: lo si
    // collega, come fa il pulsante «Connetti» di questa scheda.
    const conn = await api.remoteConnect(target, user || undefined, pass || undefined);
    if (!conn.ok) {
      if (modoAccesso(undefined, user, pass) === "credenziali-mancanti") throw new Error(spiegaCredenzialiMancanti());
      throw new Error(conn.error ?? i18n.t("cfgUi.unknownError"));
    }
    useAppStore.getState().setRemoteConnected(true, target);
    // Users and secrets only when they need to travel: first deploy, or users
    // changed since last sent (16-11-2026). Unknown: they travel, as before.
    const completo = await api.remoteUsersPending().then((r) => r.send).catch(() => true);
    let conferme = NESSUNA_CONFERMA;
    for (;;) {
      const res = await api.deployToRuntime({ replaceUsers: completo, conSegreti: completo, ...conferme });
      if (res.status === 428) {
        // La stessa catena di conferme della testata e di Connessione.
        const esito = await confermaDopo428(await res.clone().json().catch(() => ({})), conferme);
        if (esito.tipo === "riprova") { conferme = esito.conferme; continue; }
        if (esito.tipo === "annullato") throw new Error(i18n.t("cfg.deployAnnullato"));
        if (esito.tipo === "serve-admin") throw new Error(i18n.t("abbinamento.serveAdminBreve"));
      }
      if (!res.ok || !res.body) {
        const dett = (await res.text().catch(() => "")).trim();
        throw new Error(dett || `${res.status} ${res.statusText}`);
      }
      const rdr = res.body.getReader();
      const dec = new TextDecoder();
      let fallito = false;
      for (;;) {
        const { done, value } = await rdr.read();
        if (done) break;
        dec.decode(value).split("\n").filter(Boolean).forEach((riga) => {
          if (riga.startsWith("✗")) fallito = true;
          onLog(riga);
        });
      }
      return !fallito;
    }
  } catch (e: any) {
    onLog(`✗ ${e?.message ?? String(e)}`);
    return false;
  }
}

interface DeviceState {
  checking: boolean;
  online: boolean;
  fingerprint: string | null;
}

export function DevicesTab() {
  const { t } = useTranslation();
  const setRemoteConnected = useAppStore((s) => s.setRemoteConnected);
  const remoteConnected = useAppStore((s) => s.remoteConnected);
  const remoteUrl = useAppStore((s) => s.remoteUrl);
  // Q50: la lista arriva dal server. Al primo avvio dopo l'aggiornamento, se il
  // server non ha niente e il browser ha la vecchia lista, la si porta su una
  // volta sola (senza il campo password) e si toglie dal browser.
  const [devices, setDevices] = useState<SavedDevice[]>([]);
  const [avvisoLista, setAvvisoLista] = useState<string | null>(null);
  const [caricata, setCaricata] = useState(false);
  useEffect(() => {
    let vivo = true;
    (async () => {
      try {
        let lista = await api.listDevices();
        const legacy = leggiListaLegacy(localStorage.getItem(CHIAVE_LEGACY));
        if (lista.length === 0 && legacy.length > 0) {
          lista = await api.saveDevices(legacy);
          if (vivo) setAvvisoLista(t("cfg.devicesMigrated", { n: lista.length }));
        }
        if (legacy.length > 0 || localStorage.getItem(CHIAVE_LEGACY) !== null) localStorage.removeItem(CHIAVE_LEGACY);
        if (vivo) setDevices(lista);
      } catch (e) {
        if (vivo) setAvvisoLista(t("cfg.devicesLoadFailed", { err: String(e) }));
      } finally {
        if (vivo) setCaricata(true);
      }
    })();
    return () => { vivo = false; };
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
  // Q50: «Cerca dispositivi in rete» anche qui, per registrare ciò che si trova.
  const [rete, setRete] = useState<DispositivoRete[] | null>(null);
  const [cercandoRete, setCercandoRete] = useState(false);
  const [erroreRete, setErroreRete] = useState<"unreachable" | "generic" | null>(null);
  const [states, setStates] = useState<Record<string, DeviceState>>({});
  // Le password dei dispositivi, per URL: **solo in memoria**. Al reload si
  // richiedono, con il campo nella riga. Il controllo periodico le legge da una
  // ref perché la sua callback non deve rinascere a ogni tasto battuto.
  const [passwords, setPasswords] = useState<Record<string, string>>({});
  // L'utente scritto nella riga, tasto per tasto (17-10-2026): prima il campo era
  // non controllato e si salvava solo uscendo, quindi scrivere e premere Connect
  // non mandava niente. Si salva nel dispositivo uscendo dal campo o connettendo.
  const [utenti, setUtenti] = useState<Record<string, string>>({});
  const passwordsRef = useRef(passwords);
  passwordsRef.current = passwords;
  const [localFp, setLocalFp] = useState<string | null>(null);
  const [addForm, setAddForm] = useState({ label: "", url: "", user: "admin", pass: "" });
  const [deployingUrl, setDeployingUrl] = useState<string | null>(null);
  const [connettendo, setConnettendo] = useState<string | null>(null);
  const [esitoConnessione, setEsitoConnessione] = useState<{ url: string; testo: string | null; errore: boolean } | null>(null);
  const [deployLog, setDeployLog] = useState<string[]>([]);

  // Ottimista: la lista si aggiorna subito, e se il server rifiuta (URL non
  // valido, doppione) si torna a quella di prima e si dice perché.
  const saveDevices = (list: SavedDevice[]) => {
    const prima = devices;
    setDevices(list);
    setAvvisoLista(null);
    api.saveDevices(list)
      .then((salvata) => setDevices(salvata))
      .catch((e) => { setDevices(prima); setAvvisoLista(t("cfg.devicesSaveFailed", { err: String(e) })); });
  };

  const cercaRete = async () => {
    setCercandoRete(true); setRete(null); setErroreRete(null);
    try { setRete(await api.discoverDispositivi()); }
    catch (e) { setErroreRete(e instanceof RuntimeUnavailableError ? "unreachable" : "generic"); }
    finally { setCercandoRete(false); }
  };

  const checkDevice = useCallback(async (device: SavedDevice) => {
    const url = device.url;
    setStates((s) => ({ ...s, [url]: { ...s[url], checking: true, online: s[url]?.online ?? false, fingerprint: s[url]?.fingerprint ?? null } }));
    let online = false;
    try {
      const r = await fetch(`${url}/health`, { signal: AbortSignal.timeout(3000) });
      online = r.ok;
    } catch { /* offline */ }

    if (!online) {
      setStates((s) => ({ ...s, [url]: { checking: false, online: false, fingerprint: null } }));
      return;
    }

    let fingerprint: string | null = null;
    // Con un utente ma senza password in memoria non si tenta il login: la
    // firma resta «n/d» finché non la si inserisce nella riga.
    const password = passwordsRef.current[url];
    if (device.user && password === undefined) {
      setStates((s) => ({ ...s, [url]: { checking: false, online: true, fingerprint: null } }));
      return;
    }
    try {
      const loginR = await fetch(`${url}/api/auth/login`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ username: device.user, password: password ?? "" }),
        signal: AbortSignal.timeout(5000),
      });
      if (loginR.ok) {
        const { token } = await loginR.json();
        const fpR = await fetch(`${url}/api/project/fingerprint`, {
          headers: { "Authorization": `Bearer ${token}` },
          signal: AbortSignal.timeout(5000),
        });
        if (fpR.ok) {
          const fp = await fpR.json();
          fingerprint = fp.sha256 ?? null;
        }
      }
    } catch { /* auth failed or no project */ }

    setStates((s) => ({ ...s, [url]: { checking: false, online: true, fingerprint } }));
  }, []);

  const checkAll = useCallback((list: SavedDevice[]) => {
    list.forEach((d) => void checkDevice(d));
  }, [checkDevice]);

  useEffect(() => {
    api.getProjectFingerprint().then((fp) => setLocalFp(fp.sha256)).catch(() => {});
  }, []);

  useEffect(() => {
    if (devices.length > 0) checkAll(devices);
    const timer = setInterval(() => checkAll(devices), 30_000);
    return () => clearInterval(timer);
  }, [devices, checkAll]);

  const handleConnect = async (device: SavedDevice) => {
    const pass = passwords[device.url];
    const user = (utenti[device.url] ?? device.user).trim();
    if (user !== device.user) saveDevices(devices.map((x) => (x.url === device.url ? { ...x, user } : x)));
    localStorage.setItem(RT_URL_KEY, device.url);
    // Un utente vuoto non sovrascrive quello della sezione «Connessione al
    // runtime remoto»: lì serve, e al montaggio successivo spariva.
    if (user) localStorage.setItem(RT_USER_KEY, user);
    // Prima non chiamava mai l'API di connessione — scriveva solo le
    // credenziali in localStorage e sparava l'evento, quindi "Connetti" non
    // connetteva davvero nulla (vedi anche RuntimeConnectionTab.handleConnect,
    // stesso schema).
    setConnettendo(device.url); setEsitoConnessione(null);
    try {
      const result = await api.remoteConnect(device.url, user || undefined, pass || undefined);
      if (!result.ok) throw new Error(result.error ?? t("cfgUi.connectionFailed"));
      setRemoteConnected(true, device.url);
      setEsitoConnessione({ url: device.url, testo: result.nota ?? null, errore: false });
      window.dispatchEvent(new CustomEvent("hmi:runtime-connected", { detail: { url: device.url } }));
    } catch (e: any) {
      // Prima finiva in `console.warn` e a schermo non cambiava niente: si
      // premeva «Connetti» e non si capiva se avesse fatto qualcosa.
      setEsitoConnessione({ url: device.url, testo: String(e?.message ?? e), errore: true });
      setRemoteConnected(false);
    } finally {
      setConnettendo(null);
    }
  };

  const handleDisconnect = async () => {
    await api.remoteDisconnect().catch(() => {});
    setRemoteConnected(false);
    setEsitoConnessione(null);
    window.dispatchEvent(new CustomEvent("hmi:runtime-disconnected"));
  };

  const handleDeploy = async (device: SavedDevice) => {
    setDeployingUrl(device.url);
    setDeployLog([]);
    await deployToTarget(device.url, (utenti[device.url] ?? device.user).trim(), passwords[device.url] ?? "", (msg) =>
      setDeployLog((l) => [...l, msg])
    );
    setDeployingUrl(null);
    // Refresh fingerprint after deploy
    setTimeout(() => void checkDevice(device), 1500);
  };

  const INPUT: React.CSSProperties = {
    background: "var(--brand-bg, #020617)", color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)",
    borderRadius: 4, padding: "5px 8px", fontSize: 12,
  };
  const BTN: React.CSSProperties = {
    padding: "4px 10px", borderRadius: 4, cursor: "pointer", fontSize: 12,
    border: "1px solid var(--brand-surface-2, #334155)", background: "var(--brand-surface, #1e293b)", color: "var(--brand-text, #e2e8f0)",
  };

  return (
    <div style={{ padding: 24, display: "flex", flexDirection: "column", gap: 20, maxWidth: 800 }}>
      <div style={{ fontSize: 13, fontWeight: 600, color: "var(--brand-text-muted, #94a3b8)", textTransform: "uppercase", letterSpacing: 1 }}>
        {t("cfg.devicesRegistered")}
      </div>
      <div style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)", marginTop: -12 }}>{t("cfg.devicesStoredWhere")}</div>
      {avvisoLista && (
        <div style={{ fontSize: 12, color: "var(--brand-warning-soft, #fbbf24)" }}>{avvisoLista}</div>
      )}

      {/* Device table */}
      {devices.length === 0 ? (
        <p style={{ fontSize: 12, color: "var(--brand-text-subtle, #94a3b8)", margin: 0 }}>
          {caricata ? t("cfg.devicesNoneSaved") : "…"}
        </p>
      ) : (
        <div style={{ overflowX: "auto" }}>
          <table style={{ width: "100%", borderCollapse: "collapse", fontSize: 12 }}>
            <thead>
              <tr style={{ borderBottom: "1px solid var(--brand-surface-2, #334155)", color: "var(--brand-text-subtle, #64748b)" }}>
                <th style={{ textAlign: "left", padding: "6px 8px" }}>{t("cfg.labelWord")}</th>
                <th style={{ textAlign: "left", padding: "6px 8px" }}>URL</th>
                {/* T-68 — l'utente si vede e si cambia qui. Prima non
                    compariva affatto: un dispositivo preso dal discovery nasce
                    senza utente, e non c'era modo di accorgersene né di
                    aggiungerlo se non cancellandolo e rifacendolo. */}
                <th style={{ textAlign: "left", padding: "6px 8px" }}>{t("cfg.swsUser")}</th>
                <th style={{ textAlign: "center", padding: "6px 8px" }}>{t("cfg.state")}</th>
                <th style={{ textAlign: "center", padding: "6px 8px" }}>{t("cfg.fingerprint")}</th>
                <th style={{ textAlign: "right", padding: "6px 8px" }}>{t("cfg.actions")}</th>
              </tr>
            </thead>
            <tbody>
              {devices.map((d) => {
                const st = states[d.url];
                const checking = st?.checking ?? false;
                const online = st?.online ?? null;
                const fp = st?.fingerprint ?? null;
                const match = localFp && fp ? (localFp === fp ? "sync" : "diff") : "unknown";
                // Utente e password si scrivono sempre nella riga, anche quando il
                // dispositivo nasce senza utente da «+ Dispositivi» — il caso
                // normale. Se mancano, lo dice il server alla connessione: un
                // pannello senza utenti si connette anche senza.
                const utenteRiga = utenti[d.url] ?? d.user;
                const mancaUtente = !utenteRiga.trim();
                // Verde solo per il dispositivo a cui si è davvero connessi,
                // non per tutti quando una connessione è aperta da qualche parte.
                const connessoQui = remoteConnected && chiaveUrl(remoteUrl ?? "") === chiaveUrl(d.url);
                return (
                  <tr key={d.url} style={{ borderBottom: "1px solid var(--brand-surface, #1e293b)" }}>
                    <td style={{ padding: "8px", color: "var(--brand-text, #e2e8f0)", fontWeight: 600 }}>{d.label}</td>
                    <td style={{ padding: "8px", color: "var(--brand-text-muted, #94a3b8)", fontFamily: FONT_IDE_MONO, fontSize: 11 }}>{d.url}</td>
                    <td style={{ padding: "8px" }}>
                      <input
                        style={{ ...INPUT, width: 100, borderColor: mancaUtente ? "var(--brand-warning, #f59e0b)" : undefined }}
                        placeholder={t("cfg.swsUserPlaceholder")}
                        title={mancaUtente ? t("cfg.deviceUserMissing") : t("cfg.swsCredentialsHint")}
                        value={utenteRiga}
                        data-testid={`device-user-${d.label}`}
                        onChange={(e) => setUtenti((u) => ({ ...u, [d.url]: e.target.value }))}
                        onBlur={(e) => {
                          const v = e.target.value.trim();
                          if (v !== d.user) saveDevices(devices.map((x) => (x.url === d.url ? { ...x, user: v } : x)));
                        }}
                      />
                    </td>
                    <td style={{ padding: "8px", textAlign: "center" }}>
                      {online === null || checking
                        ? <span style={{ color: "var(--brand-text-subtle, #64748b)" }}>…</span>
                        : online
                          ? <span style={{ color: "var(--hmi-success-text, #34d399)" }}>● online</span>
                          : <span style={{ color: "var(--brand-danger-soft, #f87171)" }}>● offline</span>}
                    </td>
                    <td style={{ padding: "8px", textAlign: "center" }}>
                      {!online ? <span style={{ color: "var(--brand-text-subtle, #94a3b8)" }}>—</span>
                        : match === "sync"    ? <span style={{ color: "var(--hmi-success-text, #34d399)" }}>{t("cfgUi.inSync")}</span>
                        : match === "diff"    ? <span style={{ color: "var(--hmi-warning-text, #fb923c)" }}>{t("cfgUi.diffVersione")}</span>
                        : <span style={{ color: "var(--brand-text-subtle, #64748b)" }}>? n/d</span>}
                    </td>
                    <td style={{ padding: "8px", textAlign: "right" }}>
                      <div style={{ display: "flex", gap: 4, justifyContent: "flex-end", alignItems: "center" }}>
                        <CampoPassword style={{ ...INPUT, width: 150 }} autoComplete="off"
                          data-testid={`device-password-${d.label}`}
                          placeholder={t("cfg.passwordSession")} title={t("cfg.passwordSessionTitle")}
                          value={passwords[d.url] ?? ""}
                          onChange={(e) => {
                            const v = e.target.value;
                            setPasswords((p) => { const n = { ...p }; if (v) n[d.url] = v; else delete n[d.url]; return n; });
                          }}
                          onBlur={() => { if (passwords[d.url]) void checkDevice(d); }}
                          onKeyDown={(e) => { if (e.key === "Enter" && !connessoQui) void handleConnect(d); }} />
                        {connessoQui ? (
                          <button
                            style={{ ...BTN, background: "var(--brand-success-bg, #14532d)", borderColor: "var(--brand-success, #22c55e)", color: "var(--brand-success-soft, #86efac)" }}
                            onClick={() => void handleDisconnect()}
                            title={t("cfg.disconnect")}>● {t("cfg.disconnect")}</button>
                        ) : (
                          <button style={BTN} disabled={connettendo === d.url}
                            data-testid={`device-connect-${d.label}`}
                            onClick={() => void handleConnect(d)}
                            title={t("cfg.setTargetConnect")}>
                            {connettendo === d.url ? t("cfg.connecting") : t("cfg.connect")}
                          </button>
                        )}
                        <button style={{ ...BTN, background: "var(--hmi-select-bg, #1e3a5f)", borderColor: "var(--brand-primary-hover, #2563eb)", color: "var(--hmi-select-text, #93c5fd)" }}
                          disabled={deployingUrl === d.url}
                          onClick={() => void handleDeploy(d)}>
                          {deployingUrl === d.url ? t("cfg.deployRunning") : "Deploy"}
                        </button>
                        <button style={{ ...BTN, color: "var(--brand-danger-soft, #f87171)", borderColor: "var(--brand-danger-bg, #7f1d1d)" }}
                          onClick={() => saveDevices(devices.filter((x) => x.url !== d.url))}>✕</button>
                      </div>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}

      {/* L'esito dell'ultima connessione. Prima finiva in console.warn: si
          premeva «Connetti» e a schermo non cambiava niente. */}
      {esitoConnessione && (
        <div style={{
          fontSize: 11, lineHeight: 1.4, padding: "6px 10px", borderRadius: 4,
          background: esitoConnessione.errore ? "var(--brand-danger-bg, #7f1d1d)" : "var(--brand-success-bg, #14532d)",
          color: esitoConnessione.errore ? "var(--brand-danger-soft, #fca5a5)" : "var(--brand-success-soft, #86efac)",
        }}>
          {esitoConnessione.errore ? `✗ ${t("cfg.connectFailed")}` : `✓ ${t("cfg.connectOk")}`}
          {esitoConnessione.testo ? ` ${esitoConnessione.testo}` : ""}
          <span style={{ opacity: 0.8 }}> — {esitoConnessione.url}</span>
        </div>
      )}

      {/* Deploy log */}
      {deployLog.length > 0 && (
        <div style={{ background: "var(--brand-bg, #020617)", border: "1px solid var(--brand-surface, #1e293b)", borderRadius: 4,
          padding: "8px 10px", maxHeight: 150, overflowY: "auto", fontFamily: FONT_IDE_MONO, fontSize: 11 }}>
          {deployLog.map((l, i) => (
            <div key={i} style={{ color: l.startsWith("✗") ? "var(--brand-danger-soft, #f87171)" : l.startsWith("🚀") ? "var(--brand-success-soft, #4ade80)" : "var(--brand-text-muted, #94a3b8)" }}>{l}</div>
          ))}
        </div>
      )}

      {/* Add device form */}
      <div>
        <div style={{ fontSize: 13, fontWeight: 600, color: "var(--brand-text-muted, #94a3b8)", textTransform: "uppercase", letterSpacing: 1, marginBottom: 10 }}>
          {t("cfg.devicesAdd")}
        </div>
        {/* Q50: ciò che c'è in rete, con un «+» per registrarlo. Stessa tabella
            di «Installa su dispositivo» (Q52). */}
        <div style={{ display: "flex", flexDirection: "column", gap: 6, marginBottom: 12 }}>
          <div>
            <button style={BTN} disabled={cercandoRete} onClick={() => void cercaRete()}>
              {cercandoRete ? t("cfg.devicesSearching") : t("cfg.devicesSearch")}
            </button>
          </div>
          <TabellaDispositivi dispositivi={rete} inCorso={cercandoRete} errore={erroreRete}
            onScegli={(h) => setAddForm((f) => ({ ...f, url: f.url || `https://${h}:7444`, label: f.label || h.replace(/\.local$/i, "") }))}
            onAggiungi={(d) => { const n = dispositivoDaRete(d); saveDevices(unisciDispositivo(devices, n)); void checkDevice(n); }}
            giaPresenti={(d) => eGiaInLista(devices, dispositivoDaRete(d).url)} />
        </div>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "flex-end" }}>
          <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            <label style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>{t("cfg.labelWord")}</label>
            <input style={{ ...INPUT, width: 120 }} placeholder="PLC-01"
              value={addForm.label} onChange={(e) => setAddForm((f) => ({ ...f, label: e.target.value }))} />
          </div>
          <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            <label style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>{t("cfg.adminUrl")}</label>
            <input style={{ ...INPUT, width: 200 }} placeholder="https://10.0.1.10:7444"
              value={addForm.url} onChange={(e) => setAddForm((f) => ({ ...f, url: e.target.value.trim() }))} />
          </div>
          {/* «Utente»/«password» non dicevano quali: sono le credenziali
              applicative SWS, non quelle SSH del sistema — stessa distinzione
              già fatta nei pannelli «Connetti» e «Installa» (T-57). */}
          <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            <label style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>{t("cfg.swsUser")}</label>
            <input style={{ ...INPUT, width: 110 }} placeholder="admin"
              value={addForm.user} onChange={(e) => setAddForm((f) => ({ ...f, user: e.target.value }))} />
          </div>
          <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            <label style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }} title={t("cfg.passwordSessionTitle")}>
              {t("cfg.swsPassword")} <span style={{ color: "var(--brand-text-subtle, #94a3b8)" }}>({t("cfg.passwordSession")})</span>
            </label>
            <CampoPassword style={{ ...INPUT, width: 160 }} autoComplete="off" placeholder="••••••••"
              value={addForm.pass} onChange={(e) => setAddForm((f) => ({ ...f, pass: e.target.value }))} />
          </div>
          <button
            style={{ ...BTN, background: "var(--hmi-select-bg, #1e3a5f)", borderColor: "var(--brand-primary-hover, #2563eb)", color: "var(--hmi-select-text, #93c5fd)", padding: "5px 14px" }}
            disabled={!addForm.url || !addForm.user}
            onClick={() => {
              const label = addForm.label.trim() || addForm.url;
              const newDevice: SavedDevice = { label, url: addForm.url, user: addForm.user };
              const updated = [...devices.filter((d) => d.url !== newDevice.url), newDevice];
              // La password resta in memoria, non nella lista salvata.
              setPasswords((p) => ({ ...p, [newDevice.url]: addForm.pass }));
              saveDevices(updated);
              setAddForm({ label: "", url: "", user: "admin", pass: "" });
              void checkDevice(newDevice);
            }}
          >{t("cfg.add")}</button>
        </div>
        <span style={{ display: "block", marginTop: 6, fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", lineHeight: 1.4 }}>
          {t("cfg.swsCredentialsHint")}
        </span>
        {localFp && (
          <div style={{ marginTop: 10, fontSize: 11, color: "var(--brand-text-subtle, #94a3b8)" }}>
            {t("cfgUi.firmaLocale")} <span style={{ fontFamily: FONT_IDE_MONO, color: "var(--brand-text-subtle, #64748b)" }}>{localFp.substring(0, 16)}…</span>
          </div>
        )}
      </div>
    </div>
  );
}
