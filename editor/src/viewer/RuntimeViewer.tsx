import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  api,
  AuthError,
  PairingRequiredError,
  PanelOfflineError,
  PasswordChangeRequiredError,
  RemoteAccessDeniedError,
  RuntimeUnavailableError,
} from "@/api/client";
import { LoginScreen } from "@/components/LoginScreen";
import { useAppStore, type Role } from "@/store";
import { sessioneDalGateway, tokenDelViewer } from "@/auth/sessioneViewer";
import { prefissoSchermo } from "@/api/prefisso";
import { RuntimeView } from "@/runtime-view/RuntimeView";
import { VIEWER_HEIGHT } from "@/operator/viewport";
import { ordinaPagine } from "@/pageTree";
import { pickInitialPageId } from "@/pageLayout";
import { useProjectWatcher } from "@/ws/projectWatcher";
import { ricaricaSimboliProgetto } from "@/symbols/lib/libreria";
import { avviaProfiloUtente } from "@/auth/profiloUtente";
import { useBuildWatcher } from "@/ws/buildWatcher";
import { riprovaFlussoTag } from "@/ws/tagStream";
import { riprovaFlussoAllarmi } from "@/ws/alarmStream";
import { testoSistema } from "@/i18n/testiSistema";
import { effectiveProjectLang, getStoredProjectLang } from "@/i18n/projectI18n";
import { loadPanelTimeZone } from "@/canvas/panelTime";
import { scegliPaginaDelLink } from "@/viewer/paginaDalLink";

/** Ogni quanto la schermata «si sta riavviando» richiede il progetto. */
export const RIPROVA_RIAVVIO_MS = 2_000;

// ── Idle screen (no active project on this runtime) ───────────────────────────

function RuntimeIdleScreen() {
  const { t } = useTranslation();
  return (
    <div data-testid="nessun-progetto" style={{
      display: "flex", flexDirection: "column", alignItems: "center",
      justifyContent: "center", height: "100vh",
      background: "var(--brand-bg, #0f172a)", color: "var(--brand-text, #e2e8f0)", gap: 16,
      fontFamily: "system-ui, sans-serif, 'HMI Emoji'",
    }}>
      <svg width="48" height="48" viewBox="0 0 24 24" fill="none"
           stroke="var(--brand-primary, #3b82f6)" strokeWidth="1.5">
        <circle cx="12" cy="12" r="10"/><path d="M12 8v4l3 3"/>
      </svg>
      <h2 style={{ margin: 0, fontSize: 20, fontWeight: 600 }}>{t("viewerMsg.noActiveProject")}</h2>
      <p style={{ margin: 0, color: "var(--brand-text-muted, #94a3b8)", textAlign: "center", maxWidth: 320 }}>
        {t("viewerMsg.noProjectHasBeenLoaded")}<br/>
        {t("viewerMsg.contactAdmin")}
      </p>
      <button
        onClick={() => window.location.reload()}
        style={{
          padding: "8px 20px", borderRadius: 6, background: "var(--brand-surface, #1e293b)",
          color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)", cursor: "pointer", fontSize: 14,
        }}
      >
        {t("common.riprova")}
      </button>
    </div>
  );
}

// ── Il runtime non risponde (10-11-2026) ──────────────────────────────────────
//
// La pagina del viewer caricata (o ricaricata) mentre il runtime è fermo: un
// riavvio, un aggiornamento. Fino a oggi finiva su «No active project», che non
// era vero — il progetto c'è, è il runtime che non risponde ancora — e non se ne
// andava da solo. Ora la schermata lo dice e riprova da sé; «No active project»
// resta per il 503 vero.
//
// È un testo di sistema, nella lingua dei contenuti: quella del progetto se lo
// si era già letto, se no quella scelta l'ultima volta su questo schermo, se no
// quella del browser (il progetto, per definizione, non si può ancora leggere).

function linguaSenzaProgetto(): string {
  const tabella = useAppStore.getState().project?.languages;
  return effectiveProjectLang(tabella)
    || getStoredProjectLang()
    || (typeof navigator !== "undefined" ? (navigator.language ?? "").slice(0, 2) : "");
}

function RuntimeRestartingScreen() {
  return (
    <div data-testid="pannello-in-riavvio" style={{
      display: "flex", flexDirection: "column", alignItems: "center",
      justifyContent: "center", height: "100vh",
      background: "var(--brand-bg, #0f172a)", color: "var(--brand-text, #e2e8f0)", gap: 16,
      fontFamily: "system-ui, sans-serif, 'HMI Emoji'",
    }}>
      <svg width="48" height="48" viewBox="0 0 24 24" fill="none"
           stroke="var(--brand-primary, #3b82f6)" strokeWidth="1.5">
        <path d="M21 12a9 9 0 1 1-3-6.7"/><path d="M21 3v6h-6"/>
      </svg>
      <h2 style={{ margin: 0, fontSize: 20, fontWeight: 600 }}>
        {testoSistema("pannello_in_riavvio", linguaSenzaProgetto())}
      </h2>
    </div>
  );
}

// ── Il login obbligato da fuori la rete del pannello (18-12-2026) ─────────────
//
// Fase L1 del piano `2026-12-17-link-remoto-al-sinottico`. Dalla rete del
// pannello il viewer resta anonimo, come prima. Da fuori il runtime risponde
// 401 a ogni API senza un token valido, e 403 `accesso_remoto_negato` a un
// utente senza «Accesso remoto». Sulla porta del viewer un 401 che non è
// «abbinamento richiesto» vuol dire proprio questo: dentro, `optional_auth` non
// ne dà. Allora la pagina è il `LoginScreen`, senza «Annulla»: non c'è niente da
// guardare senza entrare.

/** Why the forced login is shown: the i18n key of the line above the form. */
export type MotivoLogin = "viewerMsg.loginDaFuori" | "login.accessoRemotoNegato";

/** The forced login for an error of the runtime, or `null` when the error
 *  is not «sign in first». */
export function motivoLoginObbligato(e: unknown): MotivoLogin | null {
  if (e instanceof RemoteAccessDeniedError) return "login.accessoRemotoNegato";
  if (e instanceof PairingRequiredError) return null;
  if (e instanceof AuthError) return "viewerMsg.loginDaFuori";
  return null;
}

/** `whoami`'s answer into the store: the token the viewer keeps
 *  (`tokenDelViewer`) and, on the remote screen, who carries the session the
 *  gateway puts into the requests (phase D7, 18-12-2026). Without the second
 *  part a panel user who came in from the link read «not signed in» in the
 *  operator sections, while the commands went with that user's role. */
export function applicaChiSono(me: { username: string; role: Role; dal_cloud?: boolean }) {
  const st = useAppStore.getState();
  const token = tokenDelViewer(st.authToken, me.username, me.dal_cloud);
  st.setAuth(token, me.username, me.role);
  st.setSessioneDalGateway(sessioneDalGateway(token, me.username, !!me.dal_cloud, prefissoSchermo()));
}

// ── RuntimeViewer — top-level SPA for port 7443 ───────────────────────────────
//
// Anonymous access via optional_auth on 7443 (Viewer role by default) from
// the panel's networks. From outside them, the forced login above.

export function RuntimeViewer() {
  // Who is signed in, for the `{{user.*}}` of the pages (22-11-2026).
  useEffect(() => avviaProfiloUtente(), []);
  const { t } = useTranslation();
  const [updatedNotice, setUpdatedNotice] = useState(false);
  const noticeTimer = useRef<number | null>(null);
  useEffect(() => () => { if (noticeTimer.current) window.clearTimeout(noticeTimer.current); }, []);
  // The page of the link (`#pagina=`) that is not in the project: the home
  // page opens, and this short notice says why (phase L3 of the remote link).
  const [linkMancante, setLinkMancante] = useState<string | null>(null);
  useEffect(() => {
    if (linkMancante === null) return;
    const id = window.setTimeout(() => setLinkMancante(null), 6000);
    return () => window.clearTimeout(id);
  }, [linkMancante]);
  const noActiveProject     = useAppStore((s) => s.noActiveProject);
  // Il runtime non ha ancora risposto al caricamento della pagina: si mostra
  // «si sta riavviando» e si riprova (10-11-2026).
  const [inRiavvio, setInRiavvio] = useState(false);
  const setNoActiveProject  = useAppStore((s) => s.setNoActiveProject);
  const setProject          = useAppStore((s) => s.setProject);
  const setPages            = useAppStore((s) => s.setPages);
  const setFaceplates       = useAppStore((s) => s.setFaceplates);
  const clearAuth           = useAppStore((s) => s.clearAuth);
  const setAuth             = useAppStore((s) => s.setAuth);
  const setMustChangePassword = useAppStore((s) => s.setMustChangePassword);
  const authToken           = useAppStore((s) => s.authToken);
  // From outside the panel's networks without a usable session (18-12-2026).
  const [loginObbligato, setLoginObbligato] = useState<MotivoLogin | null>(null);
  // Raised to load everything again after the forced login.
  const [avvio, setAvvio] = useState(0);

  // Carica (o ricarica) progetto, pagine e faceplate dal runtime.
  // `keepPageId`: se quella pagina esiste ancora si resta lì — a un ricarico
  // automatico l'operatore non deve vedersi spostare la pagina sotto le mani.
  const loadProjectData = useCallback(async (keepPageId?: string) => {
    // The panel's time zone before the first page, so its times are the
    // panel's from the start (`canvas/panelTime.ts`); it never blocks the page.
    const [p] = await Promise.all([api.getProject(), loadPanelTimeZone()]);
    setNoActiveProject(false);
    setProject(p);

    const names = await api.listSynoptics();
    if (names.length > 0) {
      const pages = await Promise.all(names.map((n) => api.getPaginaComposta(n)));
      let keep = keepPageId && pages.some((x) => x.id === keepPageId) ? keepPageId : undefined;
      // The first load with a link: its page, before the home page and before
      // the phone pages (phase L3 of the remote link).
      if (!keep) {
        const link = scegliPaginaDelLink(pages);
        if (link && "id" in link) keep = link.id;
        else if (link) setLinkMancante(link.mancante);
      }
      setPages(pages, keep
        ?? pickInitialPageId(ordinaPagine(pages, p.page_layout?.page_tree), p.page_layout?.home_page_id));
    } else {
      setPages([], "");
    }

    const ids = await api.listFaceplates().catch(() => [] as string[]);
    if (ids.length > 0) {
      const loaded = await Promise.all(ids.map((id) => api.getFaceplate(id)));
      setFaceplates(loaded);
    }
  }, [setNoActiveProject, setProject, setPages, setFaceplates]);

  // Il runtime ricarica il progetto da solo a ogni open/deploy, ma non lo dice
  // ai client: senza questo, dopo un deploy il pannello continua a mostrare la
  // versione precedente finché non lo si ricarica a mano.
  //
  // Un runtime che non risponde **non** passa di qui (10-11-2026): il
  // sorvegliante tiene l'impronta di prima, la pagina resta, e la fascia «Dati
  // in ritardo» con gli oggetti grigi dice che i valori sono vecchi. Prima un
  // errore di rete valeva «progetto chiuso», e il WP630 col runtime fermo 15 s
  // ha mostrato «No active project». Al ritorno i socket giù si riaprono subito
  // (`onRitorno`), senza aspettare il loro giro di attesa fino a 30 s.
  useProjectWatcher((fp) => {
    if (fp === null) { setNoActiveProject(true); return; }
    const current = useAppStore.getState().currentPageId;
    // The project's symbols too (22-11-2026: a symbol added in the IDE stayed
    // «symbol?» on the TC620 after the deploy, and a changed one would have
    // kept its old drawing): the manifest was read once, at the first page.
    ricaricaSimboliProgetto();
    return loadProjectData(current)
      .then(() => {
        // A new project: the streams that are down open again now (25-11-2026,
        // collaudo of 2.27.0-dev.3 on the PLX800). After «delete only the
        // project» the runtime answered but refused the sockets for two
        // minutes: the tag socket gave up, and the deploy that followed
        // loaded the pages but left the values frozen. An open socket is not
        // touched (`riprovaSubito`).
        riprovaFlussoTag();
        riprovaFlussoAllarmi();
        // **Chi sono, adesso?** (22-10-2026, piano
        // `docs/archive/2026-10-22-sessione-che-non-sopravvive-al-deploy.md`).
        //
        // Un deploy può aver cambiato gli utenti del progetto, e sulla porta
        // del viewer un token morto NON dà 401: `optional_auth` lo declassa in
        // silenzio ad anonimo. Le letture continuano a rispondere 200, quindi
        // senza questa riga l'interfaccia resta a dire che sei Admin finché
        // non provi a scrivere — e il 403 che arriva lì è muto.
        //
        // È l'unico punto in cui si richiede: il momento esatto in cui il
        // progetto è cambiato. Niente controllo periodico, che su un kiosk
        // acceso h24 sarebbe traffico, e nasconderebbe la prossima causa
        // invece di mostrarla.
        //
        // `tokenDelViewer` fa il resto: con un token morto `whoami` risponde
        // 200 con `username: ""`, quindi torna il sentinella `no-auth`, i
        // cancelli lato client si richiudono — e `authToken` cambia, il che
        // fa riaprire il flusso tag e butta via il ruolo stantio rimasto sul
        // socket aperto.
        void api.whoami()
          .then((me) => applicaChiSono(me))
          .catch(() => { /* niente risposta: si resta com'era, ci riprova al prossimo deploy */ });
        // Avviso breve: l'operatore deve capire PERCHÉ la schermata è
        // cambiata sotto le sue mani, senza dovere premere nulla.
        setUpdatedNotice(true);
        if (noticeTimer.current) window.clearTimeout(noticeTimer.current);
        noticeTimer.current = window.setTimeout(() => setUpdatedNotice(false), 4000);
      })
      .catch((e) => {
        // Il runtime è caduto a metà del ricarico: la pagina di prima resta, e
        // il sorvegliante richiama al prossimo giro (la promessa fallita).
        if (e instanceof RuntimeUnavailableError || e instanceof PanelOfflineError) throw e;
        setNoActiveProject(true);
      });
  }, undefined, () => {
    riprovaFlussoTag();
    riprovaFlussoAllarmi();
  });

  // Frontend nuovo distribuito → ricarica. Un bundle nuovo si carica solo
  // ricaricando la pagina, e sul pannello non c'è nessuno che possa premere un
  // pulsante. Scelta del maintainer: viewer automatico, IDE con avviso.
  useBuildWatcher(() => window.location.reload());

  // On mount: detect whether a project is active and load its data.
  //
  // Se il runtime non risponde (fermo, in riavvio, in aggiornamento) non è
  // «nessun progetto»: si mostra «Il pannello si sta riavviando, riprovo…» e si
  // riprova ogni 2 s finché risponde (10-11-2026). Il 503 vero resta
  // `RuntimeIdleScreen`.
  useEffect(() => {
    let vivo = true;
    let timer: number | null = null;

    const prova = () => {
      // Initialize authToken so useTagStream() can open the WebSocket.
      // In no-auth mode whoami() returns 200 with a synthetic admin — we use
      // the "no-auth" sentinel token (ignored by optional_auth on the server).
      // Una sessione vera salvata invece si **tiene** (`tokenDelViewer`): prima
      // la si sostituiva col sentinella, e l'operatore perdeva il login.
      // A ogni tentativo: col runtime fermo anche questa fallisce.
      api.whoami()
        .then((me) => { if (vivo) applicaChiSono(me); })
        .catch(() => { /* anonymous viewer — reads work, writes need auth */ });

      // After a forced login in the middle of the work the page stays; at
      // the first load the home page, as before.
      loadProjectData(avvio > 0 ? useAppStore.getState().currentPageId || undefined : undefined)
        .then(() => { if (vivo) setInRiavvio(false); })
        .catch((e) => {
          if (!vivo) return;
          // A panel out of the cloud tunnel (remote screen, 21-12-2026) comes
          // back by itself, like a runtime that restarts: retry, not «No
          // active project».
          if (e instanceof RuntimeUnavailableError || e instanceof PanelOfflineError) {
            setInRiavvio(true);
            timer = window.setTimeout(prova, RIPROVA_RIAVVIO_MS);
            return;
          }
          setInRiavvio(false);
          const motivo = motivoLoginObbligato(e);
          if (motivo) {
            // From outside: the login first, the project after it.
            clearAuth();
            setLoginObbligato(motivo);
            return;
          }
          if (e instanceof AuthError) {
            clearAuth();
          } else if (e instanceof PasswordChangeRequiredError) {
            setMustChangePassword(true);
          }
          // NoProjectError (503) e il resto: nessun progetto da mostrare.
          setNoActiveProject(true);
        });
    };
    prova();
    return () => {
      vivo = false;
      if (timer !== null) window.clearTimeout(timer);
    };
  }, [avvio]);

  // The forced login done: everything again, with the new session.
  useEffect(() => {
    if (loginObbligato && authToken && authToken !== "no-auth") {
      setLoginObbligato(null);
      setAvvio((n) => n + 1);
    }
  }, [authToken, loginObbligato]);

  // A session that ends while the page is open (`hmi:session-expired`, sent
  // by the client on a 401 with a token). Inside the panel's networks the
  // viewer goes on as anonymous, as after a deploy; from outside `whoami`
  // answers 401 too, and the forced login comes back. One check at a time:
  // the 401 of `whoami` sends the event again.
  const verificaSessione = useRef(false);
  useEffect(() => {
    const scaduta = () => {
      if (verificaSessione.current) return;
      verificaSessione.current = true;
      void api.whoami()
        .then((me) => applicaChiSono(me))
        .catch((e) => {
          const motivo = motivoLoginObbligato(e);
          if (motivo) {
            clearAuth();
            setLoginObbligato(motivo);
          }
        })
        .finally(() => { verificaSessione.current = false; });
    };
    window.addEventListener("hmi:session-expired", scaduta);
    return () => window.removeEventListener("hmi:session-expired", scaduta);
  }, [clearAuth, setAuth]);

  if (loginObbligato) {
    return (
      <div data-testid="login-obbligato">
        <LoginScreen motivo={loginObbligato} />
      </div>
    );
  }
  if (inRiavvio) return <RuntimeRestartingScreen />;
  if (noActiveProject) return <RuntimeIdleScreen />;

  return (
    <div style={{
      display: "flex", flexDirection: "column", height: VIEWER_HEIGHT,
      fontFamily: "system-ui, sans-serif, 'HMI Emoji'", color: "var(--brand-text, #e2e8f0)", background: "var(--brand-bg, #0f172a)",
    }}>
      {linkMancante !== null && (
        <div data-testid="pagina-link-mancante" role="status" style={{
          position: "fixed", top: 12, left: "50%", transform: "translateX(-50%)", zIndex: 9500,
          background: "var(--brand-surface, #1e293b)",
          border: "1px solid var(--brand-warning, #f59e0b)",
          color: "var(--brand-warning-soft, #fbbf24)",
          borderRadius: 6, padding: "6px 12px", fontSize: 13,
          boxShadow: "0 4px 16px rgba(0,0,0,0.4)", pointerEvents: "none",
        }}>
          {t("viewer.paginaDelLinkMancante", { pagina: linkMancante })}
        </div>
      )}
      {updatedNotice && (
        <div style={{
          position: "fixed", top: 12, right: 12, zIndex: 9500,
          background: "var(--brand-surface, #1e293b)",
          border: "1px solid var(--brand-success, #22c55e)",
          color: "var(--brand-success-soft, #86efac)",
          borderRadius: 6, padding: "6px 12px", fontSize: 13,
          boxShadow: "0 4px 16px rgba(0,0,0,0.4)", pointerEvents: "none",
        }}>
          ⟳ {t("viewer.projectUpdated")}
        </div>
      )}
      <RuntimeView />
    </div>
  );
}
