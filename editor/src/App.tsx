import { lazy, Suspense, useEffect, useMemo, useRef, useState } from "react";
import { avviaProfiloUtente } from "@/auth/profiloUtente";
import { avviaPreferenzeAccount } from "@/auth/accountPreferences";
import { avviaPonteSimboliIde } from "@/symbols/editor/ponteSimboli";
import { useTranslation } from "react-i18next";
import { azioneDi } from "@/scorciatoie/registro";
import { api, AuthError, NoProjectError, PANEL_OFFLINE_EVENT, PasswordChangeRequiredError } from "@/api/client";
import { RIPROVA_RUNTIME_MS, RuntimeInRiavvio, runtimeSiStaRiavviando } from "@/components/RuntimeInRiavvio";
import { INDIRIZZO_LOGIN_CLOUD, percorsoFinestra, prefissoGateway } from "@/api/prefisso";
import { BarraAvviso } from "@/components/BarraAvviso";
import { outdated, reloadLibrary, updateFromLibrary, useCompanyLibrary } from "@/symbols/library/companyLibrary";
import { BannerProvaGit } from "@/components/BannerProvaGit";
import { ChangePasswordScreen } from "@/components/ChangePasswordScreen";
import { HDR_BTN, useHeaderSize } from "@/components/headerStyles";
import { MainMenu } from "@/components/MainMenu";
import { ProjectMenu } from "@/components/ProjectMenu";
import { DeployButton } from "@/components/DeployButton";
import { HeaderOverflow } from "@/components/HeaderOverflow";
import { StatusBar } from "@/components/StatusBar";
import { DENSE_HEIGHT } from "@/ui/base";
import { AssistantButton } from "@/components/AssistantButton";
import { RuntimeCtrl } from "@/components/RuntimeCtrl";
import { pannelloDelTunnel, ViewerLink } from "@/components/ViewerLink";
import { FinestraLinkHost } from "@/components/LinkSchermo";
import { UserMenu } from "@/components/UserMenu";
import { ChatPanel } from "@/components/ChatPanel";
import { LogPanel } from "@/components/LogPanel";
import { apriFinestra, sorvegliaChiusura } from "@/apriFinestra";
import { idEditore, Ponte } from "@/ai/ponte";
import { annunciaProgettoAllaChat, progettoAperto } from "@/ai/progettoAllaChat";
import { riassumi } from "@/ai/riassunto";
import { fotografa } from "@/ai/fotoDalBrowser";
import { LoginScreen } from "@/components/LoginScreen";
import { PrimoAmministratoreScreen } from "@/components/PrimoAmministratoreScreen";
import { ReAuthModal } from "@/components/ReAuthModal";
import { azionePerSessioneRifiutata, MOTIVO_AUTENTICAZIONE_ACCESA, ritardoRinnovo } from "@/auth/sessioneScaduta";
import { WelcomeScreen } from "@/components/WelcomeScreen";
import { EditorShell } from "@/editor/EditorShell";
import { LeftPanel } from "@/editor/LeftPanel";

/** La Configurazione si carica **quando serve**, non all'avvio.
 *
 *  `ConfigView.tsx` è il file più grande del progetto — diecimila righe, con
 *  dentro tutte le schede: variabili, protocolli, allarmi, utenti, backup,
 *  dispositivi, ricette. L'IDE però apre in modalità **Editor**, e chi disegna
 *  un sinottico può non aprire mai la Configurazione in tutta la sessione:
 *  metterla nel bundle iniziale fa pagare a tutti il costo di una schermata che
 *  molti non guardano.
 *
 *  Conta soprattutto sul dispositivo, dove la SPA arriva dal pannello e non da
 *  una CDN, e su una macchina che ha altro da fare.
 *
 *  Il modulo espone un export **nominato**, quindi va rimappato su `default`:
 *  `React.lazy` vuole un modulo con quello. */
import { Tenuta } from "@/components/Tenuta";
const ConfigView = lazy(() =>
  import("@/config/ConfigView").then((m) => ({ default: m.ConfigView })));
import { getBrand } from "@/branding";
import { selectIsDirty, useAppStore } from "@/store";
import { avviaSincroniaSimboli } from "@/symbols/lib/simboliDelProgetto";
import { eSchedaValida } from "@/config/schede";
import { pickInitialPageId } from "@/pageLayout";
import { ordinaPagine } from "@/pageTree";
import { useLogStream } from "@/ws/logStream";
import { useRemoteLogStream } from "@/ws/remoteLogStream";
import { useTagStream } from "@/ws/tagStream";
import { registraComandiChat } from "@/ai/comandiChat";
import { chiudiAiStream } from "@/ws/aiStream";
import { useProjectWatcher } from "@/ws/projectWatcher";
import { useBuildWatcher } from "@/ws/buildWatcher";
import { useCertWatcher } from "@/ws/certWatcher";
import { canEditProject, canConfigureProject } from "@/auth/permissions";
import { useMarchioDellAzienda } from "@/branding/perAzienda";
import { modulo, scegli } from "@/finestraAvviso/finestraAvviso";
import { Icona } from "@/components/Icona";
import { useDeviceMemory } from "@/config/deviceMemory";
import { useProjectLock, takeControl } from "@/projectLock/projectLock";
import { setPanelTimeZone } from "@/canvas/panelTime";
import { FONT_IDE } from "@/ui/fontIde";

// Port 7444 — full IDE (canvas editor + ConfigView + project management).
// Served via admin-main.tsx which calls setForceLocalApi(true) before render.
type Mode = "edit" | "config";

// ── Role gate for admin port ──────────────────────────────────────────────────

const HDR_BTN_DENY: React.CSSProperties = {
  padding: "8px 20px", background: "var(--brand-surface-2, #334155)", color: "var(--brand-text-2, #cbd5e1)",
  border: "1px solid var(--brand-border, #475569)", borderRadius: 4, cursor: "pointer", fontSize: 14,
};

function AccessDenied({ role, onLogout }: { role: string; onLogout: () => void }) {
  const { t } = useTranslation();
  return (
    <div style={{
      display: "flex", flexDirection: "column", alignItems: "center",
      justifyContent: "center", height: "100vh", background: "var(--brand-bg, #0f172a)",
      color: "var(--brand-text, #e2e8f0)", gap: 16, fontFamily: FONT_IDE,
    }}>
      <div style={{ fontSize: 48 }}><Icona emoji="🔒" /></div>
      <div style={{ fontSize: 20, fontWeight: 600 }}>{t("accessDenied.title")}</div>
      <div style={{ fontSize: 14, color: "var(--brand-text-muted, #94a3b8)", maxWidth: 400, textAlign: "center" }}>
        {t("accessDenied.requires")} {t("accessDenied.authenticatedAs", { role })}
      </div>
      <button style={HDR_BTN_DENY} onClick={onLogout}>{t("accessDenied.logout")}</button>
    </div>
  );
}

// ── Shared header-button style ────────────────────────────────────────────────

const LOG_PANEL_KEY = "hmi.logPanel.open";
const CHAT_PANEL_KEY = "hmi.chatPanel.open";


/** Dentro un `modulo`: aspetta `esito` e chiude con il suo valore. */
function AttesaDel({ esito, fine, testo }: { esito: Promise<boolean>; fine: (v: boolean) => void; testo: string }) {
  // Una volta sola: `fine` cambia a ogni disegno dell'host, `esito` no.
  useEffect(() => { void esito.then(fine); }, [esito]);
  return <div style={{ fontSize: 13, color: "var(--brand-text-muted, #94a3b8)", minWidth: 240 }}>{testo}</div>;
}

/** Salva tutto e dice se è andata: `true` a salvataggio riuscito, `false` se
 *  è fallito. Se un salvataggio era già in corso, aspetta quello. */
async function salvataggioRiuscito(): Promise<boolean> {
  await useAppStore.getState().saveAll();
  return new Promise((fine) => {
    const guarda = () => {
      const st = useAppStore.getState().saveStatus;
      if (st === "saving") return false;
      fine(st === "ok");
      return true;
    };
    if (guarda()) return;
    const smetti = useAppStore.subscribe(() => { if (guarda()) smetti(); });
  });
}

export function App() {
  const { t } = useTranslation();
  const mode             = useAppStore((s) => s.appMode);
  const setMode          = useAppStore((s) => s.setAppMode);
  const configTab        = useAppStore((s) => s.configTab);
  const configFocus      = useAppStore((s) => s.configFocus);
  const navigateToConfig = useAppStore((s) => s.navigateToConfig);
  const setRemoteAutenticato = useAppStore((s) => s.setRemoteAutenticato);
  const setRemoteReachable = useAppStore((s) => s.setRemoteReachable);
  // I simboli disegnati nel progetto: ricompilati quando cambiano le loro
  // descrizioni, così una proposta applicata si disegna prima del Salva.
  useEffect(() => avviaSincroniaSimboli(), []);
  // Who is signed in, for the `{{user.*}}` of the pages (22-11-2026).
  useEffect(() => avviaProfiloUtente(), []);
  useEffect(() => avviaPreferenzeAccount(), []);
  // The symbol editor's own windows talk to this IDE (22-11-2026).
  useEffect(() => avviaPonteSimboliIde(), []);
  // Each project remembers its panel; opening one asks to reconnect (20-11-2026).
  useDeviceMemory();
  // Log drawer: state stays here (App owns <LogPanel>), the toggle moved into
  // the ☰ menu — it is a diagnostic, not a per-minute control.
  //
  // Quella frase vale ancora per il **cassetto**, non più per gli errori: dal
  // 28-10-2026 `SpiaLog` li porta in barra e apre il cassetto sulla riga
  // (docs/archive/2026-10-28-cosa-sta-succedendo-nell-ide.md).
  const [logOpen, setLogOpen] = useState<boolean>(() => {
    try { return localStorage.getItem(LOG_PANEL_KEY) === "1"; } catch { return false; }
  });
  const [logVaiA, setLogVaiA] = useState<number | null>(null);
  const logNonVisti = useAppStore((s) => s.logNonVisti);
  const segnaLogVisti = useAppStore((s) => s.segnaLogVisti);
  // Col cassetto aperto la spia non deve contare niente: lo si sta guardando.
  useEffect(() => {
    if (logOpen && logNonVisti.errori + logNonVisti.avvisi > 0) segnaLogVisti();
  }, [logOpen, logNonVisti, segnaLogVisti]);
  const apriLogSu = (ts: number | null) => {
    setLogVaiA(ts);
    setLogOpen(true);
    try { localStorage.setItem(LOG_PANEL_KEY, "1"); } catch { /* ignore */ }
  };
  const toggleLog = () => {
    setLogOpen((prev) => {
      const next = !prev;
      try { localStorage.setItem(LOG_PANEL_KEY, next ? "1" : "0"); } catch { /* ignore */ }
      return next;
    });
  };

  // Chat dell'assistente (T-50): cassetto laterale, stesso schema del log —
  // stato qui, comandi nel menù IA (`ai/comandiChat.ts`), scelta ricordata in localStorage.
  const [chatOpen, setChatOpen] = useState<boolean>(() => {
    try { return localStorage.getItem(CHAT_PANEL_KEY) === "1"; } catch { return false; }
  });

  // I log staccati in una finestra propria. L'handle si tiene per **riusare**
  // la finestra invece di riaprirla: `window.open` sullo stesso URL ricarica il
  // documento, e per una console di log significa perdere il buffer che si
  // stava leggendo. Non serve nessun canale fra le finestre: `LogPanel` è sola
  // lettura verso il progetto, quindi quella finestra apre i propri stream e
  // vive da sé (vedi `components/LogWindow.tsx`).
  const finestraLog = useRef<Window | null>(null);
  const [logStaccatoErrore, setLogStaccatoErrore] = useState<string | null>(null);

  const staccaLog = () => {
    const esito = apriFinestra(percorsoFinestra("/index-log.html"), "sws-log", {
      larghezza: 900, altezza: 520, handle: finestraLog.current,
    });
    if (esito.bloccata) {
      // Rumoroso, e senza navigare via: qui c'è il progetto in memoria.
      setLogStaccatoErrore(t("logWindow.blocked"));
      return;
    }
    setLogStaccatoErrore(null);
    finestraLog.current = esito.win;
    if (esito.win && !esito.riusata) {
      // Quando la chiudono, si dimentica l'handle: al prossimo clic si riapre
      // invece di provare un `focus()` su una finestra morta.
      sorvegliaChiusura(esito.win, () => { finestraLog.current = null; });
    }
  };

  // ── La chat staccata, e il lato-editor del ponte ──────────────────────────
  //
  // Staccare la chat e' una **consegna**, non un duplicato: la conversazione
  // vive nel WebSocket lato runtime, quindi la finestra nuova ne apre uno suo e
  // ricomincia da zero. Per questo, appena la finestra si apre, qui il pannello
  // si chiude e resta disabilitato (`chatStaccata`) — averlo aperto in due posti
  // vorrebbe dire due conversazioni, entrambe a pagamento.
  //
  // Il ponte serve perche' `applyAiProposal` deve girare **qui**: scrive lo
  // store, la history e le `pendingSections`, che sono closure e non
  // attraversano nessun canale. Vedi `@/ai/ponte`.
  const finestraChat = useRef<Window | null>(null);
  const [chatStaccata, setChatStaccata] = useState(false);
  const [chatStaccataErrore, setChatStaccataErrore] = useState<string | null>(null);
  const ponte = useMemo(() => new Ponte(idEditore()), []);

  useEffect(() => {
    if (!ponte.vivo) return;

    // Le chat che si sono presentate: sono quelle a cui dire che il progetto
    // è cambiato (`annunciaProgettoAllaChat`).
    const chatPresentate = new Set<string>();
    const stopProgetto = annunciaProgettoAllaChat(ponte, () => chatPresentate);

    const stop = ponte.ascolta((m) => {
      switch (m.t) {
        case "ciao": {
          chatPresentate.add(m.da);
          // Una chat staccata si e' presentata: il pannello qui non deve
          // riaprirsi. Vale anche dopo un ricarico dell'editor, ed e' il modo in
          // cui l'IDE riparte sapendo di avere una chat fuori.
          setChatStaccata(true);
          const st = useAppStore.getState();
          ponte.manda({ t: "stato", a: m.da, progetto: progettoAperto(st) });
          break;
        }
        case "chat-chiusa":
          chatPresentate.delete(m.da);
          setChatStaccata(false);
          finestraChat.current = null;
          break;
        case "diff": {
          const st = useAppStore.getState();
          try {
            const diff = riassumi(m.proposta.project ?? null, m.proposta.pages ?? null,
                                  st.project, st.pages, m.proposta.faceplates, m.proposta.sfondi,
                                  m.proposta.floor_plans, m.proposta.replaced_floor_plans);
            ponte.manda({ t: "diff-ok", a: m.da, rid: m.rid, diff });
          } catch (e: any) {
            // Si **dice** che non si sa, invece di mandare un elenco vuoto: `[]`
            // sullo schermo diventa «questa proposta non cambia niente».
            ponte.manda({ t: "diff-no", a: m.da, rid: m.rid,
                          errore: String(e?.message ?? e) });
          }
          break;
        }
        case "fotografa": {
          // La foto di una pagina web per l'assistente (10-11-2026): la chat
          // staccata non ha lo store del progetto, questa finestra sì.
          void fotografa(m.richiesta).then(
            (foto) => ponte.manda({ t: "foto", a: m.da, rid: m.rid, foto }),
            (e: unknown) => ponte.manda({ t: "foto-no", a: m.da, rid: m.rid,
                                          errore: String((e as Error)?.message ?? e) }),
          );
          break;
        }
        case "applica": {
          void useAppStore.getState().applyAiProposal(m.proposta).then((esito) => {
            ponte.manda({ t: "applicato", a: m.da, rid: m.rid,
                          ok: esito.ok, motivo: esito.motivo, avviso: esito.avviso });
          });
          break;
        }
      }
    });

    // «Sono (ri)partito». Una chat viva risponde con `ciao`, e cosi' dopo un
    // ricarico l'editor ritrova il suo stato invece di riaprire il pannello.
    ponte.manda({ t: "editore-pronto" });

    const addio = () => ponte.manda({ t: "editore-chiuso" });
    window.addEventListener("pagehide", addio);
    return () => {
      window.removeEventListener("pagehide", addio);
      stop();
      stopProgetto();
    };
  }, [ponte]);

  const staccaChatQui = () => {
    const esito = apriFinestra(percorsoFinestra(`/index-chat.html#e=${encodeURIComponent(ponte.mio)}`),
                               "sws-chat", { larghezza: 460, altezza: 760,
                                             handle: finestraChat.current });
    if (esito.bloccata) {
      // Il pannello resta aperto e il socket **non** si chiude: la consegna non
      // e' avvenuta, e fingere il contrario perderebbe la conversazione.
      setChatStaccataErrore(t("chatWindow.blocked"));
      return;
    }
    setChatStaccataErrore(null);
    finestraChat.current = esito.win;
    if (esito.win && !esito.riusata) {
      sorvegliaChiusura(esito.win, () => {
        finestraChat.current = null;
        setChatStaccata(false);
      });
    }
    // Solo ora si chiude qui: la conversazione passa di la'.
    chiudiAiStream();
    setChatOpen(false);
    try { localStorage.setItem(CHAT_PANEL_KEY, "0"); } catch { /* ignore */ }
    setChatStaccata(true);
  };

  // I comandi della chat per il menù IA del pannello laterale (04-11-2026),
  // che da oggi è l'unico posto da cui si apre.
  useEffect(() => {
    registraComandiChat({
      apri: () => {
        if (chatStaccata) { finestraChat.current?.focus(); return; }
        setChatOpen(true);
        try { localStorage.setItem(CHAT_PANEL_KEY, "1"); } catch { /* ignore */ }
      },
      stacca: staccaChatQui,
      aperta: chatOpen,
      staccata: chatStaccata,
    });
  });
  useEffect(() => () => registraComandiChat(null), []);

  // Stream runtime logs and tag values whenever the user is authenticated.
  useLogStream();
  useRemoteLogStream();
  useTagStream();

  const authToken              = useAppStore((s) => s.authToken);
  const authUser               = useAppStore((s) => s.authUser);
  const authRole               = useAppStore((s) => s.authRole);
  const expiresAtMs            = useAppStore((s) => s.expiresAtMs);
  const setExpiresAtMs         = useAppStore((s) => s.setExpiresAtMs);
  const mustChangePassword     = useAppStore((s) => s.mustChangePassword);
  const setMustChangePassword  = useAppStore((s) => s.setMustChangePassword);
  const setAuth                = useAppStore((s) => s.setAuth);
  const clearAuth              = useAppStore((s) => s.clearAuth);
  const noActiveProject        = useAppStore((s) => s.noActiveProject);
  const setNoActiveProject     = useAppStore((s) => s.setNoActiveProject);
  const reAuthNeeded           = useAppStore((s) => s.reAuthNeeded);
  // Il marchio segue l'azienda di chi e entrato, non l'installazione.
  useMarchioDellAzienda(authToken);
  const setReAuthNeeded        = useAppStore((s) => s.setReAuthNeeded);
  const setProgettoHaUtenti    = useAppStore((s) => s.setProgettoHaUtenti);
  const setPages       = useAppStore((s) => s.setPages);
  const resetProjectState = useAppStore((s) => s.resetProjectState);
  const project             = useAppStore((s) => s.project);
  const setProject          = useAppStore((s) => s.setProject);
  const setProjectLoadError = useAppStore((s) => s.setProjectLoadError);
  const isDirty             = useAppStore(selectIsDirty);
  const resetDirty          = useAppStore((s) => s.resetDirty);
  const saveStatus          = useAppStore((s) => s.saveStatus);
  // The width class of the header (phase 2c) and the status bar switch.
  const headerSize          = useHeaderSize();
  const barraStato          = useAppStore((s) => s.barraStato);
  const layoutIde           = useAppStore((s) => s.disposizioneIde);
  const treeOver            = useAppStore((s) => s.overPanels.tree);

  // Role-gated UI surfaces. Supervisor + Admin get editor and config;
  // Viewer/Operator should use the runtime SPA (port 7443) instead.
  const canEdit = canEditProject(authRole);

  // True while the initial getProject()+whoami() bootstrap is in flight.
  // Prevents LoginScreen from flashing before we know the auth state.
  const [bootstrapping, setBootstrapping] = useState(true);

  // Il runtime non risponde (10-11-2026): si sta riavviando — un
  // aggiornamento, un riavvio a mano, il container del progetto nel cloud che
  // riparte. Prima l'IDE lo leggeva come «nessun progetto» e portava alla
  // WelcomeScreen, da cui si doveva riaprire il progetto a mano. Ora si
  // aspetta: una schermata lo dice, si riprova ogni 2 s (`tentativoAvvio`
  // rifà il giro del montaggio) e al ritorno si riapre il progetto dov'eri.
  const [runtimeInRiavvio, setRuntimeInRiavvio] = useState(false);
  const [tentativoAvvio, setTentativoAvvio] = useState(0);
  useEffect(() => {
    if (!runtimeInRiavvio) return;
    const id = window.setTimeout(() => setTentativoAvvio((n) => n + 1), RIPROVA_RUNTIME_MS);
    return () => window.clearTimeout(id);
  }, [runtimeInRiavvio, tentativoAvvio]);

  // Perché siamo finiti sulla schermata di accesso, quando non è ovvio: chiave
  // i18n, o `null`. Serve per il caso in cui l'autenticazione si **accende**
  // sotto i piedi (primo utente definito su un dispositivo), dove un login
  // comparso dal nulla senza spiegazione è già di per sé il difetto.
  const [motivoAccesso, setMotivoAccesso] = useState<string | null>(null);

  // Il progetto sul runtime è cambiato sotto di noi (deploy da un altro IDE,
  // pull GitOps, modifica dei file sul dispositivo). NON si ricarica da soli:
  // in editor ci può essere lavoro non salvato, e sovrascriverlo senza chiedere
  // sarebbe peggio del mostrare dati vecchi. Il viewer invece si aggiorna da sé.
  const [projectChangedOutside, setProjectChangedOutside] = useState(false);
  // Q30: il rifiuto per versione vive nello store perché lo produce `saveAll()`,
  // che sta là.
  const saveConflict = useAppStore((s) => s.saveConflict);
  const setSaveConflict = useAppStore((s) => s.setSaveConflict);
  // Frontend nuovo servito dal runtime. Mai automatico qui: un reload
  // butterebbe via le modifiche non salvate.
  const [newBuildAvailable, setNewBuildAvailable] = useState(false);
  // Il runtime remoto era irraggiungibile (tipicamente: cert self-signed non
  // accettato) ed e' tornato a rispondere — serve un reload per riconnettersi.
  const [runtimeBackReload, setRuntimeBackReload] = useState(false);

  // Remote deploy target connection state — letto direttamente dallo store
  // (aggiornato da RuntimeConnectionTab/DevicesTab in ConfigView.tsx), non più
  // da un proprio specchio locale via localStorage/eventi: erano due fonti di
  // verità indipendenti che potevano disallinearsi (es. disconnessione dal
  // bottone Deploy che non si rifletteva in Configurazione → Istanza → Device → Connessione).
  const remoteConnected    = useAppStore((s) => s.remoteConnected);
  const setRemoteConnected = useAppStore((s) => s.setRemoteConnected);

  // Nel cloud il pannello del progetto si ricollega da solo (25-10-2026, piano
  // 2026-10-25-impianto-dal-dispositivo): all'apertura del progetto si chiede
  // lo stato, e il server — che ricorda il pannello in `config/dispositivo.yaml`
  // — lo ricollega prima di rispondere. In locale no: lì vale ancora «nessun
  // tentativo automatico all'avvio» (il pulsante Deploy qui sotto).
  //
  // E finché non c'è, si richiede ogni 30 s: al primo collaudo il pannello era
  // irraggiungibile proprio all'apertura (il gateway appena ripartito, il tunnel
  // non ancora riaperto: 503) e nessuno ha più riprovato.
  //
  // Dal 28-10-2026 **non si ferma quando il pannello c'è**: continua a chiedere
  // per leggere `autenticato`, che diventa falso quando la sessione col
  // pannello non vale più (riavvio del pannello, scadenza). Prima quel campo lo
  // guardava solo la scheda Connessione, cioè un posto dove si va apposta, e in
  // barra il pallino restava verde mentre niente funzionava.
  //
  // **Is the panel in the tunnel now?** (21-12-2026). `connected` says only
  // that a target is stored: a plx800 without network stayed «Connected»
  // while the gateway answered «not connected». The gateway's list of the
  // panels in the tunnel (`/api/discover` in the cloud, one call that does
  // not cross the tunnel) gives the real state. While the panel is away the
  // poll is every 10 s, so its return shows quickly.
  useEffect(() => {
    if (!project || !authToken || !prefissoGateway()) return;
    let vivo = true;
    let timer: number | null = null;
    const chiedi = async () => {
      try {
        const st = await api.remoteStatus();
        if (!vivo) return;
        if (st.connected) setRemoteConnected(true, st.url ?? null);
        setRemoteAutenticato(st.autenticato !== false);
        const nome = st.connected ? pannelloDelTunnel(st.url, window.location.origin) : null;
        if (nome) {
          const nelTunnel = await api.discoverRuntimes();
          if (vivo) setRemoteReachable(nelTunnel.some((r) => r.name === nome));
        }
      } catch {
        /* nessun pannello: l'IDE lo dice dove serve */
      } finally {
        if (vivo) {
          timer = window.setTimeout(() => void chiedi(),
            useAppStore.getState().remoteReachable ? 30_000 : 10_000);
        }
      }
    };
    // A request met the panel out of the tunnel: the status follows now.
    const fuori = (e: Event) => {
      const panel = (e as CustomEvent<{ panel: string | null }>).detail?.panel ?? null;
      const nome = pannelloDelTunnel(useAppStore.getState().remoteUrl, window.location.origin);
      if (nome && (panel === null || panel === nome)) setRemoteReachable(false);
    };
    window.addEventListener(PANEL_OFFLINE_EVENT, fuori);
    void chiedi();
    return () => {
      vivo = false;
      if (timer !== null) window.clearTimeout(timer);
      window.removeEventListener(PANEL_OFFLINE_EVENT, fuori);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [project?.meta?.name, authToken, remoteConnected]);

  // Dev-mode TTL banner: shown to Admin/Supervisor when their session has an expiry.
  // Lets them quickly disable it for convenience during development.
  const [devTtlBanner, setDevTtlBanner] = useState<{ ttlSecs: number } | null>(null);
  const [ttlBusy, setTtlBusy] = useState(false);

  useEffect(() => {
    if (!authToken || !authUser || (authRole !== "Admin" && authRole !== "Supervisor")) {
      setDevTtlBanner(null);
      return;
    }
    api.listUsers()
      .then((users) => {
        const me = users.find((u) => u.username === authUser);
        if (me && me.session_ttl_secs !== null && me.session_ttl_secs !== 0) {
          setDevTtlBanner({ ttlSecs: me.session_ttl_secs });
        }
      })
      .catch(() => { /* non-critical */ });
  }, [authToken, authUser, authRole]);

  const handleDisableTtl = async () => {
    if (!authUser) return;
    setTtlBusy(true);
    try {
      await api.updateUser(authUser, { session_ttl_secs: 0 });
      setDevTtlBanner(null);
    } catch { /* ignore */ } finally {
      setTtlBusy(false);
    }
  };
  // Senza più il pulsante Editor/Configurazione (25-09-2026) dove si è lo
  // decide l'albero: scegliere un oggetto della pagina o una funzione è un
  // gesto da editor, e dalla Configurazione ci porta. Solo sul **cambio**: una
  // selezione rimasta da prima non deve strappare via dalla Configurazione.
  const selezioneOggetto = useAppStore((s) => s.selectedObjectId);
  const selezioneFunzione = useAppStore((s) => s.selectedFunctionId);
  const selezioneScript = useAppStore((s) => s.selectedScriptId);
  useEffect(() => {
    if ((selezioneOggetto || selezioneFunzione || selezioneScript) && useAppStore.getState().appMode === "config") setMode("edit");
  }, [selezioneOggetto, selezioneFunzione, selezioneScript]);
  const effectiveMode: Mode =
    (mode === "edit"   && !canEdit)      ? "config" :
    mode;
  // ── URL hash deep-linking (#edit | #view | #config | #config/<tab>) ─────────
  // Read once after the app becomes active (authenticated + project open).
  const deepLinkApplied = useRef(false);
  useEffect(() => {
    if (!authToken || noActiveProject || runtimeInRiavvio || deepLinkApplied.current) return;
    deepLinkApplied.current = true;
    const hash = window.location.hash.slice(1);
    if (hash.startsWith("config/")) {
      // `#config/<scheda>` o `#config/<scheda>/<elemento>` (24-09-2026: le
      // foglie di secondo livello dell'albero ⚙).
      const [scritta, elemento] = hash.slice("config/".length).split("/");
      // «Screen and access» is part of «Project settings» since 04-12-2026:
      // an old link `#config/screen` opens that page.
      const tab = scritta === "screen" ? "impostazioni" : scritta;
      // Tutte le schede del registro, non un elenco a parte: quello di prima ne
      // aveva sette su sedici, e `#config/faceplates` apriva la scheda precedente.
      if (eSchedaValida(tab)) navigateToConfig(tab, elemento ? decodeURIComponent(elemento) : null);
      else setMode("config");
    } else if (hash === "edit" || hash === "config") {
      setMode(hash as Mode);
    }
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [authToken, noActiveProject, runtimeInRiavvio]);

  // Keep hash in sync whenever mode or configTab changes (for bookmarking).
  useEffect(() => {
    // Durante l'attesa del runtime l'indirizzo non si tocca: porta la scheda
    // su cui riaprire.
    if (!authToken || noActiveProject || runtimeInRiavvio) return;
    const hash = effectiveMode !== "config" ? effectiveMode
      : configFocus ? `config/${configTab}/${encodeURIComponent(configFocus)}`
      : `config/${configTab}`;
    history.replaceState(null, "", `#${hash}`);
  }, [effectiveMode, configTab, configFocus, authToken, noActiveProject, runtimeInRiavvio]);

  // Listen for mid-session token expiry fired by api/client.ts
  //
  // Non sempre è una scadenza: col token sentinella `"no-auth"` non c'è nessuna
  // sessione da rinnovare, e il modale chiederebbe la password di un utente
  // sintetico che non esiste (vedi `azionePerSessioneRifiutata`).
  useEffect(() => {
    const handler = () => {
      switch (azionePerSessioneRifiutata(authToken)) {
        case "riautentica":
          setReAuthNeeded(true);
          break;
        case "accedi-da-capo":
          setMotivoAccesso(MOTIVO_AUTENTICAZIONE_ACCESA);
          clearAuth();
          break;
        case "niente":
          break;
      }
    };
    window.addEventListener("hmi:session-expired", handler);
    return () => window.removeEventListener("hmi:session-expired", handler);
  }, [authToken, setReAuthNeeded, clearAuth]);

  // Proactive session refresh: fire 5 min before expiry so idle sessions
  // don't time out. Effect re-runs whenever expiresAtMs changes (i.e., after
  // each successful refresh), creating a self-rescheduling timer chain.
  useEffect(() => {
    if (!authToken || !expiresAtMs) return;
    const delay = ritardoRinnovo(expiresAtMs, Date.now());
    const timer = setTimeout(async () => {
      try {
        const r = await api.refresh();
        setExpiresAtMs(r.expires_at_ms);
      } catch {
        // Failure is handled by the existing session-expired event + ReAuthModal;
        // no duplicate action needed here.
      }
    }, delay);
    return () => clearTimeout(timer);
  }, [authToken, expiresAtMs, setExpiresAtMs]);

  // Il progetto aperto ha utenti definiti?
  //
  // Serve all'avviso sul ruolo minimo (`avvisoRuoloMinimo` in EditorShell), e
  // **non si deduce dal token**: dal 14-09-2026 un'istanza IDE resta in
  // modalità senza utenti comunque, quindi il token direbbe «no-auth» anche su
  // un progetto che gli utenti ce li ha. `auth_required` di `/api/system` è
  // `has_users()` sul progetto aperto: il fatto, non una deduzione.
  //
  // Si rilegge a ogni cambio di progetto (`project?.meta?.name`) perché
  // `users.yaml` è **per progetto**: aprire un progetto diverso cambia la
  // risposta.
  // Questa installazione non ha ancora nessun amministratore?
  //
  // Si chiede PRIMA di qualunque token, perché è la domanda che decide quale
  // schermata mostrare: con zero utenti la schermata di accesso sarebbe un
  // vicolo cieco — non c'è nessuno con cui accedere.
  const [servePrimoAmministratore, setServePrimoAmministratore] = useState(false);
  // Si richiede quando il runtime torna: a runtime fermo la risposta non c'era.
  useEffect(() => {
    if (runtimeInRiavvio) return;
    let vivo = true;
    api.identitaStato()
      .then((st) => { if (vivo) setServePrimoAmministratore(!!st.serve_primo_amministratore); })
      .catch(() => { /* runtime vecchio o non raggiungibile: si prosegue come prima */ });
    return () => { vivo = false; };
  }, [runtimeInRiavvio]);

  useEffect(() => {
    if (!authToken || noActiveProject) return;
    let vivo = true;
    api.getSystemStatus()
      .then((st) => {
        // The pages of the IDE preview show their times in the runtime's zone
        // (`canvas/panelTime.ts`), as the viewer.
        setPanelTimeZone(st.panel_time_zone, st.panel_utc_offset_min);
        if (vivo) setProgettoHaUtenti(st.auth_required ?? null);
      })
      .catch(() => { if (vivo) setProgettoHaUtenti(null); });
    return () => { vivo = false; };
  }, [authToken, noActiveProject, project?.meta?.name, setProgettoHaUtenti]);

  // Mount flow:
  //   1. If no token → try GET /api/project to detect 503 (no project open).
  //      503 → WelcomeScreen.  Any other error → LoginScreen.
  //   2. If token present → same call. 200 → load project. 401 → clear auth.
  //      503 → WelcomeScreen (project was closed externally).
  useEffect(() => {
    if (mustChangePassword) return;
    let vivo = true;
    // Un giro dopo un'attesa del runtime: si riapre dov'eri.
    const ripresa = tentativoAvvio > 0;
    // Modifiche non salvate nello store (un nuovo accesso dopo la sessione
    // scaduta, magari a runtime fermo, con lavoro in corso): il progetto e le
    // pagine in memoria restano, ricaricarli butterebbe via il lavoro. Si
    // guarda quando arriva la risposta, non prima: è allora che si scrive.
    const tieniLoStore = () => {
      const st = useAppStore.getState();
      return !!st.project && selectIsDirty(st);
    };

    api.getProject()
      .then(async (p) => {
        if (!vivo) return;
        setRuntimeInRiavvio(false);
        setNoActiveProject(false);
        if (!(tieniLoStore() && useAppStore.getState().project?.meta?.name === p.meta?.name)) setProject(p);
        // No token and project is open: we may be in no-auth mode.
        // Probe whoami; if it succeeds (synthetic admin), set a sentinel
        // token so the main app renders instead of LoginScreen.
        if (!authToken) {
          try {
            const me = await api.whoami();
            setAuth("no-auth", me.username, me.role, me.must_change_password);
          } catch { /* has users → LoginScreen will appear */ }
        }
        setBootstrapping(false);
      })
      .catch((e) => {
        if (!vivo) return;
        if (runtimeSiStaRiavviando(e, !!prefissoGateway())) {
          // Il token resta: il runtime che non risponde non dice nulla su chi
          // sei. E resta tutto lo store: si riprova fra 2 s.
          setRuntimeInRiavvio(true);
          setBootstrapping(false);
          return;
        }
        setRuntimeInRiavvio(false);
        if (e instanceof NoProjectError) {
          // NON si cancella il token: dal 06-10-2026 la WelcomeScreen chiama
          // rotte autenticate (elenco e creazione dei progetti, i modelli, la
          // scelta della cartella). Prima erano pre-auth e buttare via il
          // token era innocuo; ora lascerebbe la schermata senza credenziali —
          // lista vuota, «Da modello» spento, cartelle non creabili.
          setNoActiveProject(true);
        } else if (e instanceof AuthError) {
          clearAuth();
        } else if (e instanceof PasswordChangeRequiredError) {
          setMustChangePassword(true);
        } else {
          setProjectLoadError(e?.message ?? String(e));
        }
        setBootstrapping(false);
      });

    if (!authToken) return () => { vivo = false; };

    api.loadAllPages()
      .then(async (loaded) => {
        if (!vivo || tieniLoStore()) return;
        // Progetto senza pagine (es. appena creato vuoto): azzera le pagine,
        // altrimenti resterebbe in memoria il contenuto del progetto precedente.
        if (loaded.length === 0) { setPages([], ""); return; }
        // Letto imperativamente dallo store (non da una chiusura locale): questo
        // effetto lancia getProject() e listSynoptics() come due catene .then
        // indipendenti, quindi project potrebbe non essere ancora stato settato
        // quando arriviamo qui — in quel caso home_page_id è undefined e
        // pickInitialPageId degrada al comportamento di oggi (prima pagina).
        // Se il progetto non c'è ancora, `setProject` riordinerà le pagine secondo l'albero.
        const layout = useAppStore.getState().project?.page_layout;
        // Dopo l'attesa del runtime, la pagina su cui eri, se c'è ancora.
        const dovEri = ripresa ? useAppStore.getState().currentPageId : null;
        setPages(loaded, dovEri && loaded.some((pg) => pg.id === dovEri)
          ? dovEri
          : pickInitialPageId(ordinaPagine(loaded, layout?.page_tree), layout?.home_page_id));
      })
      .catch((e) => {
        if (!vivo) return;
        if (e instanceof AuthError) clearAuth();
        else if (e instanceof PasswordChangeRequiredError) setMustChangePassword(true);
      });
    return () => { vivo = false; };

    // I faceplate arrivano con le pagine (`loadAllPages`, 29-10-2026): nell'IDE
    // sono pagine `kind: "faceplate"`, e lo store ne ricava `faceplates`.
    // `noActiveProject` fra le dipendenze dal 06-10-2026. Prima bastava
    // `authToken` perche aprire un progetto **cambiava il token**: la
    // WelcomeScreen faceva clearAuth + setAuth(sentinella), e quel cambio
    // faceva ripartire questo effetto. Funzionava per effetto collaterale. Ora
    // che la sessione dell'installazione sopravvive all'apertura, il token
    // resta identico e senza questa dipendenza l'effetto non ripartiva mai:
    // progetto aperto, nessuna pagina caricata.
  }, [authToken, mustChangePassword, noActiveProject, tentativoAvvio]);

  // resetDirty() before leaving: after a "close without saving" the store
  // still holds the modified pages, and a later F5 on the WelcomeScreen
  // would raise the beforeunload prompt for a project that is no longer open.
  // Sotto il gateway chiudere un progetto vuol dire **uscire dal container**.
  //
  // L'IDE che stai guardando e' servito da `/p/<azienda>/<progetto>/`, cioe'
  // dal container di quel progetto, che ha montata **solo la sua cartella**:
  // la sua radice dei progetti e' vuota. Restando li' dopo la chiusura si
  // vedeva un elenco senza niente dentro — segnalato dal maintainer il
  // 12-10-2026, con l'indirizzo ancora a `/p/-/demo-items-web/`. L'elenco vero
  // sta alla radice del sito, che e' il gateway.
  const tornaAllaRadiceSeNelCloud = () => {
    if (!prefissoGateway()) return false;
    useAppStore.getState().leavePage();
    // `/login`, not `/`: the root of the cloud is the presentation page since
    // 07-12-2026, and the list of projects is in the IDE.
    window.location.assign(INDIRIZZO_LOGIN_CLOUD);
    return true;
  };

  const executeClose = async () => {
    resetDirty();
    // **Prima di chiudere**, non dopo: nel cloud `closeProject` non va
    // chiamata affatto. Il container *e'* il progetto — nasce con
    // `--project /progetto` e non ne apre mai un altro — quindi chiuderlo lo
    // lascia acceso e vuoto, e chi rientra su quell'indirizzo trova «nessun
    // progetto» su un progetto che esiste. Visto il 12-10-2026 su
    // `/p/-/CasaDemo/`: dopo un logout il progetto non si riapriva piu'.
    if (tornaAllaRadiceSeNelCloud()) return;
    try { await api.closeProject(); } catch { /* ignore */ }
    // NIENTE clearAuth: chiudere un progetto non e disconnettersi, e per
    // disconnettersi c'e gia `executeLogout`. Il `clearAuth` qui aveva senso
    // finche chiudere riportava a una WelcomeScreen che funzionava senza
    // credenziali; dal 06-10-2026 quella schermata le richiede, e buttare via
    // il token significava chiedere di nuovo le credenziali per una cosa che
    // non le riguarda.
    resetProjectState();
    setNoActiveProject(true);
  };

  const executeLogout = async () => {
    resetDirty();
    // **La sessione da chiudere e' quella del gateway, non quella del figlio.**
    // `api.logout()` passa da `getBaseUrl()`, che sotto il gateway ha il
    // prefisso del progetto: la richiesta finiva sul container, che con
    // `--auth-delegata` non ha nessuna sessione da invalidare. Il browser
    // dimenticava il token e sembrava fatta, ma sul gateway la sessione
    // restava viva — cioe' il logout non disconnetteva (visto il 12-10-2026
    // guardando il difetto della chiusura, qui accanto).
    const nelCloud = !!prefissoGateway();
    try {
      if (nelCloud) await api.logoutDalGateway();
      else await api.logout();
    } catch { /* ignore */ }
    // Stessa ragione di `executeClose`: nel cloud il progetto del container
    // non si chiude, o il container resta acceso e vuoto.
    if (!nelCloud) { try { await api.closeProject(); } catch { /* ignore */ } }
    clearAuth();
    if (nelCloud) { window.location.assign(INDIRIZZO_LOGIN_CLOUD); return; }
    setNoActiveProject(true);
  };

  // The project lock (21-11-2026): claimed while a project is open in this
  // tab; «Cancel» on a project someone else holds closes it again.
  const lockReadOnly = useAppStore((s) => s.lockReadOnly);
  // Only this tab leaves: `executeClose` would close the project on the
  // runtime, that is under the tab that holds the lock too.
  useProjectLock(project ? project.meta.name : null, () => {
    if (tornaAllaRadiceSeNelCloud()) return;
    resetProjectState();
    setNoActiveProject(true);
  });

  // The company's symbol library (plan 2026-11-21-simboli-fase-7-libreria-
  // aziendale): read again at every project opened, and a bar when it has
  // newer versions of the project's copies. «✕» hides it for this project.
  const companyLibrary = useCompanyLibrary();
  const projectName = project ? project.meta.name : null;
  useEffect(() => { if (projectName) void reloadLibrary(); }, [projectName]);
  const [libraryBarHiddenFor, setLibraryBarHiddenFor] = useState<string | null>(null);
  const libraryNewer = project && companyLibrary ? outdated(project.simboli ?? [], companyLibrary) : [];

  // «Ricarica» delle barre d'avviso: con modifiche non salvate chiede prima —
  // ricaricare le butta via (20-09-2026: una pagina appena creata sparì così).
  const executeReload = () => {
    resetDirty();
    window.location.reload();
  };
  /** Le modifiche non salvate prima di chiudere, ricaricare o uscire (F3:
   *  sulla Finestra di avviso, con le sue tre strade). «Salva» aspetta l'esito
   *  del salvataggio: se fallisce non si chiude niente, e l'errore resta nella
   *  testata. L'esito si legge da `saveStatus` e non da `isDirty`: una sezione
   *  che resta sporca altrimenti terrebbe qui per sempre. */
  const primaSalva = async (ricarica: boolean, esegui: () => void) => {
    if (!isDirty) { esegui(); return; }
    const scelta = await scegli({
      titolo: t("unsaved.title"),
      testo: t("unsaved.body"),
      scelte: [
        { valore: "scarta", etichetta: t(ricarica ? "unsaved.discardReload" : "unsaved.discard"), pericolo: true },
        { valore: "salva", etichetta: t(ricarica ? "unsaved.saveReload" : "unsaved.saveClose") },
      ],
    });
    if (scelta === "scarta") { esegui(); return; }
    if (scelta !== "salva") return;
    // Mentre salva la finestra resta, come prima: una modifica fatta durante il
    // salvataggio andrebbe persa alla chiusura (revisione di F3).
    const salvato = salvataggioRiuscito();
    const ok = await modulo<boolean>({
      titolo: t("unsaved.title"), chiudibile: false,
      corpo: (fine) => <AttesaDel esito={salvato} fine={fine} testo={t("header.saving")} />,
    });
    if (ok) esegui();
  };
  const handleReload = () => void primaSalva(true, executeReload);
  const handleLogout = () => void primaSalva(false, executeLogout);
  const handleCloseProject = () => void primaSalva(false, executeClose);

  // I salvataggi dell'autore cambiano il fingerprint tanto quanto un deploy
  // esterno: senza questa guardia l'avviso comparirebbe dopo ogni Ctrl+S.
  // Polling every 3 s (projectWatcher.ts). Our writes are recognised one by
  // one — the client's signal after each write, and the symbol window's
  // `saved`/`wrote` through the bridge (rc.30) — so these 20 s are only a
  // safety net; removing them is in the seed «due editor sullo stesso progetto».
  const lastLocalSaveAt = useRef(0);
  useEffect(() => {
    if (saveStatus === "ok") lastLocalSaveAt.current = Date.now();
  }, [saveStatus]);

  useBuildWatcher(() => setNewBuildAvailable(true));
  useCertWatcher(() => setRuntimeBackReload(true));

  useProjectWatcher(() => {
    if (Date.now() - lastLocalSaveAt.current < 20_000) return; // è stato un nostro salvataggio
    setProjectChangedOutside(true);
  });

  // Ctrl+S / Cmd+S — global, so it works in Configuration mode too (where
  // EditorShell is unmounted). preventDefault unconditionally, otherwise the
  // browser's own "Save page" dialog leaks through when nothing is dirty.
  useEffect(() => {
    // Dal registro delle scorciatoie (18-10-2026): «salva» e «editor ↔
    // Configurazione» sono globali, valgono anche dove l'editor è smontato.
    const handler = (e: KeyboardEvent) => {
      const az = azioneDi(e, "globale");
      if (az === "salva") {
        e.preventDefault();
        void useAppStore.getState().saveAll();
      } else if (az === "editorConfigurazione") {
        e.preventDefault();
        const st = useAppStore.getState();
        st.setAppMode(st.appMode === "config" ? "edit" : "config");
      }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, []);

  // Warn before the tab is closed/reloaded with unsaved changes. Attached
  // only while dirty, so it costs nothing the rest of the time. Closing the
  // project and logging out don't unload the document (they re-render the
  // WelcomeScreen in place) and are guarded by their own dialog.
  useEffect(() => {
    if (!isDirty) return;
    const handler = (e: BeforeUnloadEvent) => {
      // A navigation the user already confirmed (a rename in the cloud,
      // closing in the cloud): no second question (`leavePage`, 25-11-2026).
      if (useAppStore.getState().leavingPage) return;
      e.preventDefault(); e.returnValue = "";
    };
    window.addEventListener("beforeunload", handler);
    return () => window.removeEventListener("beforeunload", handler);
  }, [isDirty]);

  // Tab title: "● Project — Brand" while dirty. Layers on top of the title
  // set once at boot by applyBranding().
  useEffect(() => {
    const brand = getBrand();
    const base  = project?.meta.name ? `${project.meta.name} — ${brand.shortName}` : brand.name;
    document.title = isDirty ? `● ${base}` : base;
  }, [isDirty, project?.meta.name]);

  // Blank while the first getProject()+whoami() round-trip is in flight.
  if (bootstrapping) return null;

  // Prima dell'accesso e della WelcomeScreen: con il runtime fermo nessuna
  // delle due può funzionare.
  if (runtimeInRiavvio) return <RuntimeInRiavvio />;

  // ── Prima di tutto: chi sei? ────────────────────────────────────────────
  //
  // Questi due rami stavano DOPO la WelcomeScreen, e andava bene finché il
  // selettore dei progetti funzionava senza credenziali. Dal 06-10-2026 non
  // più: elenco, creazione, modelli e scelta della cartella sono dietro
  // l'autenticazione, quindi una WelcomeScreen senza token non mostrerebbe
  // nulla e non lascerebbe fare nulla — una schermata viva che non funziona,
  // che è peggio di una schermata di accesso.
  if (!authToken && servePrimoAmministratore) {
    return (
      <PrimoAmministratoreScreen
        onFatto={() => setServePrimoAmministratore(false)}
      />
    );
  }
  if (!authToken) {
    return <LoginScreen motivo={motivoAccesso} />;
  }

  // No active project → show project picker (WelcomeScreen).
  // Il cambio password obbligatorio viene PRIMA del selettore dei progetti.
  //
  // Stava dopo, e il risultato era che chi entrava con una password
  // reimpostata da un amministratore vedeva la lista dei progetti come se
  // niente fosse: l'obbligo saltava fuori solo quando una chiamata veniva
  // rifiutata, cioe provando ad aprire un progetto. Segnalato dal maintainer
  // il 07-10-2026 provando il reset dalla console.
  //
  // È un obbligo, non un avviso: finche quella password e nota a due persone
  // non si fa nient'altro.
  if (mustChangePassword) {
    return <ChangePasswordScreen />;
  }

  if (noActiveProject) {
    return (
      <WelcomeScreen
        onProjectOpened={async () => {
            // whoami BEFORE setNoActiveProject so the WelcomeScreen stays
            // visible while we probe auth state — avoids a LoginScreen flash.
            // No-auth mode: server injects synthetic admin → 200.
            // Auth mode: swap_store invalidated old session → 401.
            // Attenzione a cosa significa qui un `whoami` riuscito.
            //
            // Prima del 06-10-2026 voleva dire una cosa sola: il server è in
            // modalità senza utenti e ha risposto con l'Admin sintetico. Da
            // qui il sentinella. Ma con gli utenti dell'installazione può
            // voler dire l'opposto — che il token è **buono** — e sostituirlo
            // col sentinella distruggerebbe una sessione valida un istante
            // dopo aver aperto il progetto.
            //
            // Quindi: se un token vero c'è e funziona, si tiene.
            const avevaTokenVero = !!authToken && authToken !== "no-auth";
            try {
              const me = await api.whoami();
              if (!avevaTokenVero) {
                clearAuth();
                setAuth("no-auth", me.username, me.role, me.must_change_password);
              }
            } catch {
              clearAuth(); // la sessione non vale più → LoginScreen, giustamente
            }
            // Clear any leftover project/pages from before this screen was
            // shown, so EditorShell remounts empty instead of flashing the
            // previous project's canvas while the real data is still in
            // flight (fetched by the effect below, keyed on authToken).
            resetProjectState();
            setNoActiveProject(false);
          }}
      />
    );
  }



  // Role gate: Operator/Viewer cannot use the IDE on port 7444.
  if (!canConfigureProject(authRole)) {
    return <AccessDenied role={authRole ?? "Viewer"} onLogout={handleLogout} />;
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", height: "100vh", fontFamily: FONT_IDE, color: "var(--brand-text, #e2e8f0)", background: "var(--brand-bg, #0f172a)" }}>
      {/* Header in four zones (phase 2c, 10-12-2026; board «Specifiche
          dell'editor», section 1): application and project, runtime, actions,
          person. The log count, the version, the connected panel and the
          project warnings moved to the status bar at the bottom. */}
      <header data-testid="app-header" style={{
        height: DENSE_HEIGHT.header,
        background: "var(--brand-surface, #1e293b)",
        borderBottom: "1px solid var(--brand-surface-2, #334155)",
        display: "flex",
        alignItems: "center",
        padding: "0 8px",
        gap: 8,
        flexShrink: 0,
        minWidth: 0,
      }}>
        <MainMenu logOpen={logOpen} onToggleLog={toggleLog} onStaccaLog={staccaLog} />
        <ProjectMenu onCloseProject={handleCloseProject} size={headerSize} />
        <span style={{ flex: 1 }} />
        {/* I pulsanti Editor / Configurazione non ci sono più (25-09-2026,
            richiesta del maintainer): dove si è lo decide l'ultimo clic
            nell'albero del pannello sinistro. */}
        <RuntimeCtrl size={headerSize} />
        {headerSize === "sm"
          ? <HeaderOverflow />
          : (
            <>
              {/* Apre la pagina operatore del runtime — quello connesso se c'è,
                  altrimenti il locale. Sta accanto a Deploy di proposito: la
                  domanda "ha funzionato?" arriva subito dopo averlo premuto. */}
              <ViewerLink variant={headerSize === "xl" ? "full" : "icon"} />
              <AssistantButton variant={headerSize === "xl" ? "full" : "icon"} />
            </>
          )}
        <DeployButton size={headerSize} />
        <UserMenu onLogout={handleLogout} />
      </header>
      {/* The window of «Copy link» (phase L4 of the remote link): here, and not
          in the button, because in the «⋯» menu the button closes with it. */}
      <FinestraLinkHost />

      {/* Alarm banner */}
      {runtimeBackReload && (
          <BarraAvviso tono="successo" icona="🔓" stileBottone={HDR_BTN}
            ricarica={t("app.reloadNow")} onRicarica={handleReload} onChiudi={() => setRuntimeBackReload(false)} titoloChiudi={t("app.dismiss")}>
            {t("app.runtimeReachableReload")}
          </BarraAvviso>
        )}
      {newBuildAvailable && (
          <BarraAvviso tono="primario" icona="⬆" stileBottone={HDR_BTN}
            ricarica={t("app.reloadNow")} onRicarica={handleReload} onChiudi={() => setNewBuildAvailable(false)} titoloChiudi={t("app.dismiss")}>
            {t("app.newBuildAvailable")}
          </BarraAvviso>
        )}
      {/* Q30: lo stesso banner serve i due modi di scoprire che il progetto è
          cambiato sotto i piedi — il watcher se l'accorge da sé, il 409 lo
          scopre perché un salvataggio è stato rifiutato. Il rimedio è identico
          (ricaricare), e due banner che offrono lo stesso pulsante
          sarebbero due modi di dire una cosa sola; cambia solo la frase, perché
          nel secondo caso c'è una modifica appena rifiutata di cui rendere
          conto. */}
      <BannerProvaGit stileBottone={HDR_BTN} />

      {lockReadOnly && (
          <BarraAvviso tono="attenzione" icona="🔒" stileBottone={HDR_BTN}
            ricarica={t("projectLock.takeControl")} onRicarica={() => void takeControl()}>
            {t("projectLock.readOnlyBanner", { user: lockReadOnly.user ?? t("projectLock.someone") })}
          </BarraAvviso>
        )}

      {libraryNewer.length > 0 && !lockReadOnly && libraryBarHiddenFor !== projectName && (
          <BarraAvviso tono="primario" icona="↑" stileBottone={HDR_BTN}
            ricarica={t("symbolLibrary.newerAction")} onRicarica={() => void updateFromLibrary(libraryNewer)}
            onChiudi={() => setLibraryBarHiddenFor(projectName)} titoloChiudi={t("app.dismiss")}>
            {t("symbolLibrary.newer", { n: libraryNewer.length })}
          </BarraAvviso>
        )}

      {(projectChangedOutside || saveConflict) && (
          <BarraAvviso tono="attenzione" icona="⟳" stileBottone={HDR_BTN}
            ricarica={t("app.reloadNow")} onRicarica={handleReload}
            onChiudi={() => { setProjectChangedOutside(false); setSaveConflict(false); }} titoloChiudi={t("app.dismiss")}>
            {saveConflict ? t("app.saveConflict") : t("app.projectChangedOutside")}
          </BarraAvviso>
        )}

      {/* La finestra staccata dei log è stata bloccata dal browser. Un avviso
          visibile e non un `console.warn`: un popup bloccato è la cosa più
          facile da non notare, e senza questa riga il clic sembrerebbe non
          aver fatto niente. Si chiude da sé quando l'apertura riesce. */}
      {chatStaccataErrore && (
          <BarraAvviso tono="pericolo" icona="⚠" stileBottone={HDR_BTN} compatta onChiudi={() => setChatStaccataErrore(null)}>
            {chatStaccataErrore}
          </BarraAvviso>
        )}

      {logStaccatoErrore && (
          <BarraAvviso tono="pericolo" icona="⚠" stileBottone={HDR_BTN} compatta onChiudi={() => setLogStaccatoErrore(null)}>
            {logStaccatoErrore}
          </BarraAvviso>
        )}

      {/* Dev-mode TTL banner: suggests disabling session expiry during development */}
      {devTtlBanner && (
        <div style={{
          background: "var(--hmi-surface, #1c1917)", borderBottom: "1px solid var(--hmi-border, #44403c)",
          padding: "5px 16px", display: "flex", alignItems: "center",
          gap: 12, fontSize: 12, color: "var(--hmi-text, #d6d3d1)", flexShrink: 0,
        }}>
          <span style={{ color: "var(--hmi-muted, #a8a29e)" }}><Icona emoji="⏱" /></span>
          <span>
            {t("header.ttlBanner", { min: Math.round(devTtlBanner.ttlSecs / 60) })}
          </span>
          <button
            onClick={handleDisableTtl}
            disabled={ttlBusy}
            style={{
              background: "var(--hmi-surface, #292524)", color: "var(--hmi-text, #d6d3d1)",
              border: "1px solid var(--hmi-border, #44403c)", borderRadius: 4,
              padding: "2px 10px", cursor: ttlBusy ? "default" : "pointer",
              fontSize: 11,
            }}
          >
            {ttlBusy ? "…" : t("header.deactivate")}
          </button>
          <button
            onClick={() => setDevTtlBanner(null)}
            style={{
              background: "transparent", color: "var(--hmi-muted, #78716c)", border: "none",
              cursor: "pointer", fontSize: 13, padding: "0 4px", marginLeft: "auto",
            }}
          >
            ✕
          </button>
        </div>
      )}

      {/* Main area */}
      <main style={{ display: "flex", flex: 1, overflow: "hidden", position: "relative" }}>
        {/* Il pannello sinistro sta qui e non in EditorShell dal 24-09-2026:
            resta visibile anche in Configurazione, dove mostra la vista ⚙
            (l'albero delle schede). Vedi `editor/AlberoConfigurazione.tsx`. */}
        {/* «Focused» layout (phase 2c): in the editor the tree opens over the
            sheet from «Tree» in the toolbar, and Esc closes it. */}
        {layoutIde === "concentrata" && effectiveMode === "edit"
          ? treeOver && (
            <div data-testid="tree-over" style={{
              position: "absolute", top: 0, left: 0, bottom: 0, zIndex: 30, display: "flex",
              boxShadow: "var(--brand-ombra-livello, 0 8px 24px rgba(0,0,0,.45))",
            }}>
              <LeftPanel />
            </div>
          )
          : <LeftPanel />}
        {effectiveMode === "edit"   && <EditorShell />}
        {/* La Configurazione resta montata (nascosta) una volta aperta: le
            bozze delle sue schede — e la loro registrazione fra le sezioni
            pendenti — devono sopravvivere al passaggio all'editor, perché il
            Salva è uno solo (22-09-2026). Vedi `Tenuta`. */}
        <Tenuta attiva={effectiveMode === "config"}>
          {/* Il fallback è volutamente scarno: il pezzo arriva dallo stesso
              server che ha appena servito la pagina, quindi si vede per un
              istante o non si vede affatto. Uno scheletro elaborato
              lampeggerebbe, che è peggio di una riga di testo. */}
          <Suspense fallback={
            <div style={{ padding: 24, color: "var(--brand-text-subtle, #94a3b8)", fontSize: 13 }}>
              {t("app.loadingConfiguration")}
            </div>
          }>
            <ConfigView />
          </Suspense>
        </Tenuta>
        {/* Chat drawer (right) — dentro <main> così sta accanto al canvas
            invece che sotto: una conversazione è alta, non larga. */}
        {/* `!chatStaccata`: con la chat in una finestra propria il cassetto non
            si apre, altrimenti sarebbero due socket e due conversazioni. */}
        <ChatPanel open={chatOpen && !chatStaccata} onClose={() => {
          setChatOpen(false);
          try { localStorage.setItem(CHAT_PANEL_KEY, "0"); } catch { /* ignore */ }
        }} />
      </main>

      {/* Log drawer (bottom) */}
      <LogPanel open={logOpen} vaiA={logVaiA} onClose={() => {
        setLogOpen(false);
        setLogVaiA(null);
        try { localStorage.setItem(LOG_PANEL_KEY, "0"); } catch { /* ignore */ }
      }} />

      {/* The status bar (phase 2c): off from ☰ › View. */}
      {barraStato && <StatusBar mode={effectiveMode === "config" ? "config" : "edit"} onOpenLog={apriLogSu} />}

      {/* Re-auth overlay — session expired mid-use */}
      {reAuthNeeded && <ReAuthModal />}

    </div>
  );
}
