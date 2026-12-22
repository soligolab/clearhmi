import { openControlPanel } from "@/control-panel/ControlPanelLauncher";
import { useEffect, useMemo, useRef, useState } from "react";
import { PaginaFinestra } from "@/runtime-view/PaginaFinestra";
import { oggettiFinestra } from "@/finestre/finestra";
import { useTranslation } from "react-i18next";
import { api } from "@/api/client";
import { getBrand } from "@/branding";
import { SvgCanvas } from "@/canvas/SvgCanvas";
import { tagDellaVista } from "@/runtime-view/collectTagIds";
import { pagineNavigabili } from "@/boot/tipi";
import { useScorrimentoPagine } from "@/runtime-view/scorrimentoPagine";
import { viewerFitScale, effectiveSizeMode } from "@/pageLayout";
import { sfondoPagina } from "@/theme";
import { LoginScreen } from "@/components/LoginScreen";
import { ChangePasswordScreen } from "@/components/ChangePasswordScreen";
import { RecipePanel } from "@/components/RecipePanel";
import { ThemeToggle } from "@/components/ThemeToggle";
import { UiLangSelect } from "@/components/UiLangSelect";
import { AvvisoAggiornamento } from "./AvvisoAggiornamento";
import { useAppStore } from "@/store";
import { localizePageName, effectiveProjectLang, resolveMsg } from "@/i18n/projectI18n";
import { LinguaContenutiProvider, useLinguaContenuti } from "@/i18n/linguaContenuti";
import { useTagStream, tryTagWriteWs, sendSubscribe } from "@/ws/tagStream";
import { impostaFps, useDatiInRitardo } from "@/ws/coalescenza";
import { testoSistemaCon } from "@/i18n/testiSistema";
import type { ButtonAction, CustomSymbol, FaceplateDef, FunctionDef, PageSizeMode, SynopticObject, SynopticPage } from "@/types";
import { puoScrivere, sogliaFunzione, sogliaScritturaTag } from "@/auth/permessoScrittura";
import { CampoNumero } from "@/components/CampoNumero";
import { FONT_IDE_MONO } from "@/ui/fontIde";
import { OperatorFrame } from "@/operator/OperatorFrame";
import { useViewportKind } from "@/operator/viewport";
import { phonePagesOf } from "@/operator/pageValues";
import { vinceIlLink } from "@/viewer/paginaDalLink";

// ── Script output toast ───────────────────────────────────────────────────────

type ScriptToast = {
  id: string;
  fn: string;
  stdout?: string;
  stderr?: string;
  error?: string;
};

const TOAST_PANEL: React.CSSProperties = {
  position: "fixed",
  bottom: 16,
  right: 16,
  display: "flex",
  flexDirection: "column-reverse",
  gap: 8,
  zIndex: 8000,
  maxWidth: 380,
  pointerEvents: "none",
};

const TOAST_CARD = (hasError: boolean): React.CSSProperties => ({
  background: "var(--brand-surface, #1e293b)",
  border: `1px solid ${hasError ? "#991b1b" : "var(--brand-surface-2, #334155)"}`,
  borderRadius: 8,
  padding: "10px 14px",
  boxShadow: "0 4px 16px rgba(0,0,0,0.5)",
  fontSize: 12,
  pointerEvents: "auto",
});

const PRE: React.CSSProperties = {
  margin: 0,
  whiteSpace: "pre-wrap",
  wordBreak: "break-word",
  maxHeight: 120,
  overflowY: "auto",
  fontFamily: FONT_IDE_MONO,
  fontSize: 11,
};

function ScriptToasts({ toasts, onClose }: { toasts: ScriptToast[]; onClose: (id: string) => void }) {
  // Un `print()` in uno script è testo che l'operatore legge, e da quando
  // esiste `tr()` può contenere un token. Risolverlo qui è coerente col resto:
  // lo script produce un riferimento, chi disegna sceglie la lingua.
  const lingua = useLinguaContenuti();
  const loc = (x?: string) => (x ? resolveMsg(x, lingua.lang, lingua.table) : x);
  if (toasts.length === 0) return null;
  return (
    <div style={TOAST_PANEL}>
      {toasts.slice(-4).map((t) => {
        const hasError = !!(t.error || t.stderr);
        return (
          <div key={t.id} style={TOAST_CARD(hasError)}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 6 }}>
              <span style={{ color: "var(--brand-text-muted, #94a3b8)", fontWeight: 700, fontSize: 11 }}>
                ⚡ {t.fn}
              </span>
              <button
                onClick={() => onClose(t.id)}
                style={{ background: "none", border: "none", color: "var(--brand-text-subtle, #64748b)", cursor: "pointer", fontSize: 14, lineHeight: 1, padding: 0, marginLeft: 10 }}
              >
                ✕
              </button>
            </div>
            {t.stdout && <pre style={{ ...PRE, color: "var(--brand-text, #e2e8f0)" }}>{loc(t.stdout)!.trimEnd()}</pre>}
            {t.stderr && <pre style={{ ...PRE, color: "var(--brand-warning-soft, #fbbf24)", marginTop: t.stdout ? 4 : 0 }}>{loc(t.stderr)!.trimEnd()}</pre>}
            {t.error  && <pre style={{ ...PRE, color: "var(--brand-danger-soft, #fca5a5)", marginTop: (t.stdout || t.stderr) ? 4 : 0 }}>{loc(t.error)!.trimEnd()}</pre>}
          </div>
        );
      })}
    </div>
  );
}

// ── RecipeModal ───────────────────────────────────────────────────────────────

function RecipeModal({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  return (
    <div style={{
      position: "fixed", inset: 0, zIndex: 2000,
      background: "rgba(0,0,0,0.6)", display: "flex", alignItems: "center", justifyContent: "center",
    }} onClick={onClose}>
      <div style={{
        background: "var(--brand-bg, #0f172a)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 8,
        padding: 24, minWidth: 380, maxWidth: 520, maxHeight: "80vh",
        overflowY: "auto", color: "var(--brand-text, #e2e8f0)",
      }} onClick={(e) => e.stopPropagation()}>
        <div style={{ fontWeight: 700, fontSize: 14, marginBottom: 16 }}>{t("runtimeView.applicaRicetta")}</div>
        <RecipePanel />
        <button onClick={onClose} style={{
          marginTop: 16, padding: "6px 16px", borderRadius: 4, border: "1px solid var(--brand-surface-2, #334155)",
          background: "transparent", color: "var(--brand-text-muted, #94a3b8)", cursor: "pointer", fontSize: 12,
        }}>
          {t("runtimeView.close")}
        </button>
      </div>
    </div>
  );
}

// ── RuntimeView ───────────────────────────────────────────────────────────────

export function RuntimeView() {
  const { t } = useTranslation();
  const pages               = useAppStore((s) => s.pages);
  const currentPageId       = useAppStore((s) => s.currentPageId);
  const setCurrentPage      = useAppStore((s) => s.setCurrentPage);
  // La mappa dei valori non si legge qui ma in `PaginaViva`, più sotto: chi la
  // prende si ridisegna a ogni messaggio (piano «viewer leggero», passo 5a).
  const project             = useAppStore((s) => s.project);
  const languageTable       = useAppStore((s) => s.project?.languages);
  const projectLang         = useAppStore((s) => s.projectLang);
  const customSymbols       = useAppStore((s) => s.customSymbols);
  const faceplates          = useAppStore((s) => s.faceplates);
  const autoRotate          = useAppStore((s) => s.autoRotate);
  const autoRotateIntervalS = useAppStore((s) => s.autoRotateIntervalS);
  const setAutoRotate       = useAppStore((s) => s.setAutoRotate);
  const setAutoRotateIntervalS = useAppStore((s) => s.setAutoRotateIntervalS);

  const [toasts, setToasts]         = useState<ScriptToast[]>([]);
  const [recipeOpen, setRecipeOpen] = useState(false);
  // Overlay di login aperto dall'azione "login" di un pulsante del sinottico.
  const [loginOpen, setLoginOpen]   = useState(false);
  const clearAuth                   = useAppStore((s) => s.clearAuth);
  const setAuth                     = useAppStore((s) => s.setAuth);
  const authToken                   = useAppStore((s) => s.authToken);
  const mustChangePassword          = useAppStore((s) => s.mustChangePassword);

  // Kiosk auto-rotate: advance to the next non-skipped page on a fixed interval.
  useEffect(() => {
    if (!autoRotate) return;
    // Le pagine-finestra (P1) si aprono solo da un bottone: non ruotano.
    const rotatablePages = pagineNavigabili(pages).filter((p) => !p.auto_rotate_skip);
    if (rotatablePages.length < 2) return;
    const id = setInterval(() => {
      const idx = rotatablePages.findIndex((p) => p.id === currentPageId);
      const wrapping = idx + 1 >= rotatablePages.length;
      // When the cycle wraps back to the start, restart from the home page
      // (if set and not skipped) instead of the literal first rotatable page.
      const homeId = project?.page_layout?.home_page_id;
      const home = wrapping && homeId ? rotatablePages.find((p) => p.id === homeId) : undefined;
      const next = home ?? rotatablePages[(idx + 1) % rotatablePages.length];
      setCurrentPage(next.id);
    }, autoRotateIntervalS * 1000);
    return () => clearInterval(id);
  }, [autoRotate, autoRotateIntervalS, pages, currentPageId, setCurrentPage, project]);

  useTagStream();
  useEffect(() => { impostaFps(project?.pannello?.fps); }, [project?.pannello?.fps]);

  // T-17: per-page subscription — tell the server which tags this page uses
  // so it sends delta frames only for those tags (bandwidth optimization).
  // When the page changes, re-subscribe to the new page's tags.
  const currentPage = pages.find((p) => p.id === currentPageId);
  // P1 (17-10-2026): la finestra aperta, una alla volta. Una seconda apertura la
  // sostituisce; navigare la chiude.
  const [finestra, setFinestra] = useState<{ pageId: string; params: Record<string, string> } | null>(null);
  const paginaFinestra = finestra ? pages.find((p) => p.id === finestra.pageId) : undefined;
  useEffect(() => { setFinestra(null); }, [currentPageId]);
  const oggettiDellaFinestra = useMemo(
    () => {
      if (!paginaFinestra || !finestra) return [];
      const lang = effectiveProjectLang(languageTable) || projectLang;
      return oggettiFinestra(paginaFinestra, finestra.params, (x) => resolveMsg(x, lang, languageTable));
    },
    [paginaFinestra, finestra, languageTable, projectLang],
  );
  const sizeMode = effectiveSizeMode(project?.page_layout);
  const hideChrome = project?.page_layout?.hide_viewer_chrome === true;
  // The phone (phase 2c): under 600 px the viewer opens the pages drawn for a
  // phone, if the project has some; else it puts the operator frame around
  // the page of the integrator.
  const viewport = useViewportKind();
  const phonePages = useMemo(() => phonePagesOf(pagineNavigabili(pages)), [pages]);
  const onPhone = viewport !== "full";
  const phoneMode: "none" | "pages" | "frame" = !onPhone ? "none" : phonePages.length > 0 ? "pages" : "frame";
  useEffect(() => {
    // The page of a link (`#pagina=`, phase L3 of the remote link) wins over
    // the phone pages, until the first navigation. Read at every page change,
    // also to a phone page: that one is the first navigation too.
    const link = vinceIlLink(currentPageId);
    if (phoneMode !== "pages" || phonePages.some((p) => p.id === currentPageId)) return;
    if (link) return;
    const home = project?.page_layout?.home_page_id;
    setCurrentPage((phonePages.find((p) => p.id === home) ?? phonePages[0]).id);
  }, [phoneMode, phonePages, currentPageId, project?.page_layout?.home_page_id, setCurrentPage]);

  // Misura del contenitore del canvas per la modalità "fisso": la pagina va
  // rimpicciolita quando non entra, invece di far comparire scrollbar. Serve
  // la dimensione reale, quindi ResizeObserver e non una media query.
  const canvasBoxRef = useRef<HTMLDivElement>(null);
  const [box, setBox] = useState<{ w: number; h: number } | null>(null);
  useEffect(() => {
    const el = canvasBoxRef.current;
    if (!el) return;
    const ro = new ResizeObserver(([entry]) => {
      const r = entry.contentRect;
      setBox({ w: r.width, h: r.height });
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // Cap a 1: si rimpicciolisce, non si ingrandisce. La modalità "fisso" esiste
  // per targetizzare un dispositivo noto — se le misure combaciano lo scale è
  // esattamente 1 e i pixel restano 1:1; ingrandire sfocherebbe il disegno.
  const fitScale = useMemo(() => {
    // A phone page fits the width, and scrolls down when it is taller.
    if (phoneMode === "pages") return box?.w && currentPage?.width ? box.w / currentPage.width : 1;
    if (sizeMode !== "fixed") return 1;
    return viewerFitScale(box?.w, box?.h, currentPage?.width, currentPage?.height);
  }, [phoneMode, sizeMode, box, currentPage?.width, currentPage?.height]);
  // F0.1: raccolta COMPLETA dei tag della pagina — binding, visibilità, stati,
  // serie dei grafici, celle grid e figli faceplate inclusi, più gli sfondi da
  // variabile e la finestra aperta coi parametri già sostituiti. Il filtro
  // server è esatto: un tag non raccolto qui riceve lo snapshot e poi si congela.
  const pageTagIds = useMemo(
    () => tagDellaVista(currentPage, faceplates,
      paginaFinestra && finestra ? { pagina: paginaFinestra, oggetti: oggettiDellaFinestra } : undefined),
    [currentPage, faceplates, paginaFinestra, finestra, oggettiDellaFinestra],
  );

  useEffect(() => {
    // Send subscribe. Empty array = all tags (no restriction). La lista resta
    // in `tagStream` e si rimanda a ogni apertura del socket: avvio, login,
    // riconnessione (piano «viewer leggero», passo 4).
    sendSubscribe(pageTagIds.length > 0 ? pageTagIds : []);
  }, [pageTagIds]);
  // Fuori dal viewer si torna a ricevere tutto: l'IDE non sceglie i tag.
  useEffect(() => () => sendSubscribe(["*"]), []);

  const addToast = (toast: ScriptToast, ttlMs: number) => {
    // Anche nel registro del pannello (07-11-2026): il toast sparisce dopo
    // pochi secondi, la riga resta.
    const errore = toast.error ?? toast.stderr;
    api.rigaSchermo(errore ? "errore" : "info", [toast.fn, errore ?? toast.stdout].filter(Boolean).join(": "), "toast");
    setToasts((ts) => [...ts, toast]);
    setTimeout(() => setToasts((ts) => ts.filter((t) => t.id !== toast.id)), ttlMs);
  };

  const closeToast = (id: string) => setToasts((ts) => ts.filter((t) => t.id !== id));

  // La lingua dei contenuti (T-40). Non si localizza più qui: si dichiara, e
  // ogni `SvgObject` del sottoalbero la prende dal contesto — compresi i figli
  // di griglie e faceplate, che questa localizzazione di primo livello non ha
  // mai raggiunto (vedi `@/i18n/linguaContenuti`).
  const effLang = effectiveProjectLang(languageTable) || projectLang;
  const lingua = useMemo(
    () => ({ lang: effLang, table: languageTable }),
    [effLang, languageTable],
  );
  const objects = currentPage?.objects ?? [];
  // «Dati in ritardo» (§5-bis del piano 2026-11-09-viewer-leggero): i secondi,
  // o null. La misura sta in `ws/coalescenza.ts`.
  const ritardoS = useDatiInRitardo();
  const nonAggiornato = ritardoS !== null;

  const authRole = useAppStore((s) => s.authRole);
  const handleWriteTag = (tagId: string, value: string | number | boolean) => {
    // La soglia del tag (25-10-2026): se il ruolo non basta si apre il login
    // invece di mandare una scrittura che il server rifiuterebbe. Un tag aperto
    // a «Chiunque» passa anche da anonimo — la luce della stanza. La restrizione
    // dell'oggetto, se c'è, ha già agito prima di arrivare qui.
    if (!puoScrivere(sogliaScritturaTag(project?.tags, tagId, project?.types), authRole)) {
      loginTokenAtOpen.current = authToken;
      setLoginOpen(true);
      return;
    }
    // Prefer the bidirectional WS path (zero HTTP round-trip + token reuse).
    // The HTTP PUT remains as the fallback when the socket isn't open
    // yet — first paint can race the upgrade handshake.
    if (tryTagWriteWs(tagId, value)) return;
    // F3.7: un errore di scrittura HTTP non resta muto — toast con il motivo.
    api.writeTag(tagId, value).catch((e: unknown) => {
      console.error(e);
      addToast({
        id: `${Date.now()}-w`,
        fn: t("viewer.writeFailed", { tag: tagId }),
        error: e instanceof Error ? e.message : String(e),
      }, 6000);
    });
  };

  // F3.7: nack dal canale WS (ruolo insufficiente, canale plugin chiuso…).
  useEffect(() => {
    const onFail = (e: Event) => {
      const d = (e as CustomEvent<{ tag: string; error: string }>).detail;
      addToast({
        id: `${Date.now()}-wf`,
        fn: t("viewer.writeFailed", { tag: d.tag }),
        error: d.error,
      }, 6000);
    };
    window.addEventListener("hmi:write-failed", onFail);
    return () => window.removeEventListener("hmi:write-failed", onFail);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleScript = (fn: string, args: Record<string, string | number | boolean>) => {
    // The function's own threshold (22-11-2026), like a tag's: without the
    // role the sign-in opens, instead of a command the server would refuse.
    if (!puoScrivere(sogliaFunzione(project?.functions, fn), authRole)) {
      loginTokenAtOpen.current = authToken;
      setLoginOpen(true);
      return;
    }
    api.runFunction(fn, args).then((r) => {
      if (r.stdout) console.log(`[${fn} stdout]`, r.stdout.trimEnd());
      if (r.stderr) console.warn(`[${fn} stderr]`, r.stderr.trimEnd());
      if (!r.ok && r.error) console.warn(`[${fn}]`, r.error);

      const hasOutput = r.stdout || r.stderr || (!r.ok && r.error);
      if (hasOutput) {
        addToast(
          {
            id: `${Date.now()}-${Math.random()}`,
            fn,
            stdout: r.stdout || undefined,
            stderr: r.stderr || undefined,
            error: !r.ok ? (r.error || undefined) : undefined,
          },
          r.ok ? 5000 : 10_000,
        );
      }
    }).catch((e: any) => {
      console.error(`[${fn}]`, e);
      addToast({ id: `${Date.now()}-${Math.random()}`, fn, error: String(e?.message ?? e) }, 10_000);
    });
  };

  // LoginScreen non espone un callback di successo: chiama setAuth() nello
  // store. L'overlay si chiude quando il token cambia rispetto a quello che
  // c'era all'apertura (login riuscito).
  const loginTokenAtOpen = useRef<string | null>(null);
  useEffect(() => {
    if (loginOpen && authToken !== loginTokenAtOpen.current) setLoginOpen(false);
  }, [loginOpen, authToken]);

  // ── button_action: le tre azioni predefinite del pulsante ─────────────────
  //
  // Bug 2026-08-23: `onButtonAction` era dichiarata e consumata in SvgCanvas ma
  // NESSUN chiamante la passava, quindi "Naviga a URL", "Login" e "Logout" non
  // facevano niente da sempre (funzionava solo open_faceplate, gestito dentro
  // il canvas). Questo handler è il pezzo che mancava.
  const handleButtonAction = (action: ButtonAction) => {
    if (action.type === "open_popup") {
      if (pages.some((p) => p.id === action.page)) setFinestra({ pageId: action.page, params: action.params ?? {} });
      return;
    }
    if (action.type === "close_popup") { setFinestra(null); return; }
    if (action.type === "open_control_panel") { openControlPanel(); return; }
    if (action.type === "navigate") {
      const raw = action.url?.trim();
      if (!raw) return;
      // Un URL scritto a mano come "www.google.com" non è navigabile così com'è:
      // il browser lo interpreta come percorso relativo. Prefissiamo lo schema
      // solo quando non è già un URL assoluto, un percorso interno o un'ancora.
      const url = /^([a-z][a-z0-9+.-]*:|\/|#|\?)/i.test(raw) ? raw : `https://${raw}`;
      if ((action.target ?? "blank") === "self") {
        window.location.assign(url);
        return;
      }
      // Popup bloccato (window.open → null): meglio navigare nella stessa
      // scheda che non fare niente — il difetto appena corretto.
      const win = window.open(url, "_blank", "noopener,noreferrer");
      if (!win) window.location.assign(url);
      return;
    }
    if (action.type === "login") { loginTokenAtOpen.current = authToken; setLoginOpen(true); return; }
    if (action.type === "logout") {
      void api.logout().catch(() => { /* la sessione può essere già scaduta */ })
        .finally(() => {
          clearAuth();
          // In modalità no-auth whoami() risponde con l'admin sintetico: senza
          // questo il viewer resterebbe senza token e i WS non si riaprirebbero.
          api.whoami()
            .then((me) => setAuth("no-auth", me.username, me.role))
            .catch(() => { /* runtime con auth: si resta anonimi in sola lettura */ });
        });
    }
  };

  // T-19: il cambio di pagina col dito (scorrimentoPagine.ts).
  const scorrimento = useScorrimentoPagine(pagineNavigabili(pages), currentPageId, setCurrentPage);

  return (
    <LinguaContenutiProvider value={lingua}>
    {/* L'avviso di versione nuova sta sopra tutto e fuori dal flusso: compare
        solo su un pannello senza utenti, e solo all'avvio (decisione 41). */}
    <AvvisoAggiornamento />
    <div
      style={{ display: "flex", flexDirection: "column", flex: 1, overflow: "hidden" }}
      // No page change by a swipe on the phone: a gesture by mistake must not
      // change the page (board «Specifiche dell'operatore», section 4).
      onTouchStart={onPhone ? undefined : scorrimento.onTouchStart}
      onTouchEnd={onPhone ? undefined : scorrimento.onTouchEnd}
    >
      {/* Page navigation bar — assente in modalità "viewer a schermo pieno"
          (impostazione di progetto hide_viewer_chrome): sul pannello si
          renderizza solo l'area della pagina. boxSizing perché senza, i 36px
          dichiarati diventano 37 col bordo e la pagina non torna. */}
      {(pages.length > 1 && !hideChrome && phoneMode === "none") || (phoneMode === "pages" && phonePages.length > 1) ? (
        <nav data-gesto-proprio="" style={{
          display: "flex",
          alignItems: "center",
          gap: 2,
          padding: "0 8px",
          background: "var(--brand-bg, #0f172a)",
          borderBottom: "1px solid var(--brand-surface-2, #334155)",
          height: 36,
          boxSizing: "border-box",
          flexShrink: 0,
          overflowX: "auto",
        }}>
          {getBrand().logoUrl && (
            <img
              src={getBrand().logoUrl!}
              alt={getBrand().name}
              title={getBrand().name}
              style={{ height: 20, width: "auto", marginRight: 8, flexShrink: 0 }}
            />
          )}
          <div style={{ flex: 1, display: "flex", gap: 2 }}>
          {/* Le pagine di **boot** non sono pagine del pannello: sono
              l'immagine di accensione, e nella barra di navigazione non ci
              vanno. Qui si mappava `pages` intero, quindi nell'anteprima
              dell'IDE comparivano come voci cliccabili accanto alle
              sinottiche — B12 del piano di stabilizzazione. */}
          {(phoneMode === "pages" ? phonePages : pagineNavigabili(pages)).map((p) => (
            <button
              key={p.id}
              onClick={() => { setAutoRotate(false); setCurrentPage(p.id); }}
              style={{
                padding: "4px 14px",
                border: "none",
                borderRadius: 4,
                cursor: "pointer",
                opacity: p.auto_rotate_skip ? 0.5 : 1,
                fontSize: 13,
                fontWeight: p.id === currentPageId ? 700 : 400,
                background: p.id === currentPageId ? "var(--brand-primary, #3b82f6)" : "transparent",
                color: p.id === currentPageId ? "var(--brand-on-primary, #fff)" : "var(--brand-text-subtle, #64748b)",
                whiteSpace: "nowrap",
              }}
            >
              {localizePageName(p.name, effLang, languageTable)}
            </button>
          ))}
          </div>
          {/* Auto-rotate controls */}
          <div style={{ display: "flex", alignItems: "center", gap: 4, marginLeft: 8, flexShrink: 0 }}>
            <button
              onClick={() => setAutoRotate(!autoRotate)}
              title={autoRotate ? t("viewer.stopRotation") : t("viewer.startRotation")}
              style={{
                padding: "2px 8px",
                border: `1px solid ${autoRotate ? "var(--brand-primary, #3b82f6)" : "var(--brand-surface-2, #334155)"}`,
                borderRadius: 4,
                background: autoRotate ? "#1d4ed8" : "transparent",
                color: autoRotate ? "#fff" : "var(--brand-text-subtle, #64748b)",
                cursor: "pointer",
                fontSize: 12,
                whiteSpace: "nowrap",
              }}
            >
              {autoRotate ? t("runtimeView.stop") : t("runtimeView.ciclo")}
            </button>
            <CampoNumero
              min={5}
              max={3600}
              value={autoRotateIntervalS}
              onTesto={(e) => setAutoRotateIntervalS(Math.max(5, parseInt(e) || 30))}
              title={t("viewer.rotationInterval")}
              style={{
                width: 44,
                padding: "2px 4px",
                background: "var(--brand-surface, #1e293b)",
                border: "1px solid var(--brand-surface-2, #334155)",
                borderRadius: 4,
                color: "var(--brand-text-muted, #94a3b8)",
                fontSize: 12,
                textAlign: "center",
              }}
            />
            <span style={{ color: "var(--brand-text-subtle, #94a3b8)", fontSize: 11 }}>s</span>
          </div>
          {/* Recipe apply button */}
          <button
            onClick={() => setRecipeOpen(true)}
            title={t("viewer.applyRecipe")}
            style={{
              marginLeft: 8,
              padding: "2px 8px",
              border: "1px solid var(--brand-surface-2, #334155)",
              borderRadius: 4,
              background: "transparent",
              color: "var(--brand-text-subtle, #64748b)",
              cursor: "pointer",
              fontSize: 12,
              whiteSpace: "nowrap",
              flexShrink: 0,
            }}
          >
            {t("runtimeView.ricette")}
          </button>
          <span style={{ marginLeft: 8, flexShrink: 0 }}><UiLangSelect compact /></span>
          <span style={{ marginLeft: 6, flexShrink: 0 }}><ThemeToggle compact /></span>
        </nav>
      ) : null}

      {phoneMode === "frame" && (
        <OperatorFrame
          pages={pagineNavigabili(pages)}
          currentPage={currentPage}
          onPage={(id) => { setAutoRotate(false); setCurrentPage(id); }}
          customSymbols={customSymbols}
          faceplates={faceplates}
          onWriteTag={handleWriteTag}
          onLogin={() => { loginTokenAtOpen.current = authToken; setLoginOpen(true); }}
          onLogout={() => handleButtonAction({ type: "logout" })}
          landscape={viewport === "phone-landscape"}
        />
      )}

      {phoneMode !== "frame" && <PaginaViva
        riquadro={canvasBoxRef}
        scroll={phoneMode === "pages"}
        pagina={currentPage}
        objects={objects}
        customSymbols={customSymbols}
        faceplates={faceplates}
        sizeMode={phoneMode === "pages" ? "fixed" : sizeMode}
        fitScale={fitScale}
        onWriteTag={handleWriteTag}
        onScript={handleScript}
        onNavigate={setCurrentPage}
        onButtonAction={handleButtonAction}
        nonAggiornato={nonAggiornato}
        finestra={paginaFinestra && finestra ? {
          pagina: paginaFinestra,
          parametri: finestra.params,
          oggetti: oggettiDellaFinestra,
          onNavigate: (id) => { setFinestra(null); setCurrentPage(id); },
          onClose: () => setFinestra(null),
        } : undefined}
      />}

      {/* La fascia «Dati in ritardo» (decisione del maintainer, 09-11-2026):
          in alto, sopra finestre e popup perché chi ci lavora la deve
          leggere, sotto il login. Non si tocca: i tocchi passano alla pagina,
          come per lo stale. I colori sono quelli della fascia LVGL. */}
      {ritardoS !== null && phoneMode !== "frame" && (
        <div role="status" data-testid="dati-in-ritardo" style={{
          position: "fixed", top: 0, left: 0, right: 0, zIndex: 9550, height: 28,
          display: "flex", alignItems: "center", justifyContent: "center",
          background: "#eab308", color: "#0f172a", fontSize: 14, fontWeight: 600,
          pointerEvents: "none",
        }}>
          {testoSistemaCon("dati_in_ritardo", effLang, { n: String(ritardoS) })}
        </div>
      )}

      {/* Function test panel (bottom-left floating — operator picks a
          project function, edits parameter overrides, runs ad-hoc). */}
      {!onPhone && <FunctionTestPanel onRun={handleScript} />}

      {/* Script output toasts (bottom-right, auto-dismiss) */}
      <ScriptToasts toasts={toasts} onClose={closeToast} />

      {/* Recipe apply modal */}
      {recipeOpen && (
        <RecipeModal onClose={() => setRecipeOpen(false)} />
      )}

      {/* Overlay di login (azione "login" di un pulsante del sinottico).
          Copre il sinottico invece di sostituirlo: alla chiusura la pagina è
          quella di prima, coi tag ancora aggiornati. */}
      {loginOpen && (
        <div style={{ position: "fixed", inset: 0, zIndex: 9600, background: "var(--brand-bg, #0f172a)" }}>
          <LoginScreen onCancel={() => setLoginOpen(false)} />
        </div>
      )}

      {/* Il cambio password obbligatorio anche sul pannello (03-11-2026,
          tutorial T11): un operatore creato con «Forza cambio password» entrava
          e comandava senza mai vederlo, perché questa schermata c'era solo
          nell'IDE. Ora il socket dei tag lo tratta da Viewer finché non la
          cambia, e qui la cambia. */}
      {authToken && authToken !== "no-auth" && mustChangePassword && (
        <div data-testid="cambio-password-pannello" style={{ position: "fixed", inset: 0, zIndex: 9700, background: "var(--brand-bg, #0f172a)" }}>
          <ChangePasswordScreen rimandabile />
        </div>
      )}
    </div>
    </LinguaContenutiProvider>
  );
}

// ── La parte viva della pagina ───────────────────────────────────────────────
//
// Piano «viewer leggero», passo 5a: la mappa dei valori la prende solo questo
// componente, che disegna gli sfondi da variabile, la pagina e la finestra
// aperta. Prima la prendeva `RuntimeView`, e a ogni messaggio dei tag si
// ridisegnavano anche barra delle pagine, toast, login e pannello delle
// funzioni, che i valori non li leggono.

function PaginaViva({ riquadro, scroll, pagina, objects, customSymbols, faceplates, sizeMode, fitScale,
  onWriteTag, onScript, onNavigate, onButtonAction, nonAggiornato, finestra }: {
  /** Il contenitore che `RuntimeView` misura per il fattore di riduzione. */
  riquadro: React.RefObject<HTMLDivElement | null>;
  /** A phone page (phase 2c): it fits the width and scrolls down. */
  scroll?: boolean;
  pagina: SynopticPage | undefined;
  objects: SynopticObject[];
  customSymbols: CustomSymbol[];
  faceplates: FaceplateDef[];
  sizeMode: PageSizeMode;
  fitScale: number;
  onWriteTag: (tagId: string, value: string | number | boolean) => void;
  onScript: (fn: string, args: Record<string, string | number | boolean>) => void;
  onNavigate: (pageId: string) => void;
  onButtonAction: (action: ButtonAction) => void;
  nonAggiornato: boolean;
  finestra?: {
    pagina: SynopticPage;
    parametri: Record<string, string>;
    oggetti: SynopticObject[];
    onNavigate: (pageId: string) => void;
    onClose: () => void;
  };
}) {
  const tagValues = useAppStore((s) => s.tagValues);
  const themeMode = useAppStore((s) => s.themeMode);
  return (
    <>
      {/* Canvas. overflow hidden anche in "fixed": la pagina che non entra
          viene rimpicciolita (fitScale) invece di far comparire scrollbar. */}
      <div ref={riquadro} style={{ flex: 1, overflowX: "hidden", overflowY: scroll ? "auto" : "hidden", display: "flex", alignItems: scroll ? "flex-start" : "center", justifyContent: "center" }}>
        <SvgCanvas
          objects={objects}
          tagValues={tagValues}
          background={sfondoPagina(pagina, themeMode, tagValues)}
          customSymbols={customSymbols}
          faceplates={faceplates}
          pageWidth={pagina?.width}
          pageHeight={pagina?.height}
          sizeMode={sizeMode}
          fitScale={fitScale}
          onWriteTag={onWriteTag}
          onScript={onScript}
          onNavigate={onNavigate}
          onButtonAction={onButtonAction}
          nonAggiornato={nonAggiornato}
        />
      </div>

      {finestra && (
        <PaginaFinestra
          key={`${finestra.pagina.id}:${JSON.stringify(finestra.parametri)}`}
          pagina={finestra.pagina}
          oggetti={finestra.oggetti}
          parametri={finestra.parametri}
          sfondo={sfondoPagina(finestra.pagina, themeMode, tagValues)}
          tagValues={tagValues}
          customSymbols={customSymbols}
          faceplates={faceplates}
          onWriteTag={onWriteTag}
          onScript={onScript}
          onNavigate={finestra.onNavigate}
          onButtonAction={onButtonAction}
          onClose={finestra.onClose}
          nonAggiornato={nonAggiornato}
        />
      )}
    </>
  );
}

// ── Function test panel ──────────────────────────────────────────────────────
//
// Floating button at the bottom-left expands into a small dialog listing every
// project function. The operator picks one, optionally overrides its
// declared parameter defaults, and clicks Run. The same `onRun` handler used
// by canvas `on_press_fn` dispatches the call, so output appears in the
// existing toast surface and the runtime metrics counter increments.

export function FunctionTestPanel({
  onRun,
}: {
  onRun: (fn: string, args: Record<string, string | number | boolean>) => void;
}) {
  const { t } = useTranslation();
  const project = useAppStore((s) => s.project);
  const functions: FunctionDef[] = project?.functions ?? [];
  const [open, setOpen] = useState(false);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  // Per-function arg overrides, keyed by function id. Persists across opens
  // within the same session so the operator can iterate without retyping.
  const [overrides, setOverrides] = useState<Record<string, Record<string, string>>>({});

  // Off unless the project switches it on (05-12-2026): it is a tool to try
  // the functions, not a control for the operator. The IDE preview follows
  // the same rule.
  const enabled = project?.page_layout?.show_function_tester === true;
  if (!enabled || functions.length === 0) return null; // nothing to test

  const selected = functions.find((f) => f.id === selectedId) ?? functions[0];
  const currentOverrides = overrides[selected.id] ?? {};

  const setArg = (paramName: string, raw: string) => {
    setOverrides((prev) => ({
      ...prev,
      [selected.id]: { ...(prev[selected.id] ?? {}), [paramName]: raw },
    }));
  };

  // Coerce string overrides back to the declared types via the param default
  // (bool/number/string). Empty string falls back to the declared default.
  const coerce = (raw: string, def: string | number | boolean | undefined): string | number | boolean => {
    if (raw === "" && def !== undefined) return def;
    if (typeof def === "boolean") return raw === "true" || raw === "1" || raw === "on";
    if (typeof def === "number")  {
      const n = Number(raw);
      return Number.isFinite(n) ? n : def;
    }
    return raw;
  };

  const handleRun = () => {
    const args: Record<string, string | number | boolean> = {};
    for (const p of selected.params) {
      const raw = currentOverrides[p.name] ?? "";
      args[p.name] = coerce(raw, p.default);
    }
    onRun(selected.name, args);
  };

  if (!open) {
    return (
      <button
        onClick={() => setOpen(true)}
        title={t("runtimeView.testFunzioniN", { n: functions.length })}
        style={{
          position: "fixed", bottom: 16, left: 16, zIndex: 8000,
          width: 40, height: 40, borderRadius: "50%",
          background: "var(--brand-surface, #1e293b)", border: "1px solid var(--brand-surface-2, #334155)",
          color: "var(--brand-text-muted, #94a3b8)", cursor: "pointer", fontSize: 18,
          boxShadow: "0 4px 12px rgba(0,0,0,0.4)",
        }}
      >
        🧪
      </button>
    );
  }

  return (
    <div
      style={{
        position: "fixed", bottom: 16, left: 16, zIndex: 8000,
        background: "var(--brand-bg, #0f172a)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 8,
        padding: "12px 14px", minWidth: 320, maxWidth: 420,
        boxShadow: "0 8px 24px rgba(0,0,0,0.5)",
      }}
    >
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 10 }}>
        <span style={{ fontSize: 13, fontWeight: 600, color: "var(--brand-text, #e2e8f0)" }}>{t("runtimeView.testFunzioni")}</span>
        <button
          onClick={() => setOpen(false)}
          style={{ background: "none", border: "none", color: "var(--brand-text-subtle, #64748b)", cursor: "pointer", fontSize: 14 }}
        >×</button>
      </div>
      <label style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", display: "block", marginBottom: 4 }}>
        {t("runtimeView.funzione")}
      </label>
      <select
        value={selected.id}
        onChange={(e) => setSelectedId(e.target.value)}
        style={{
          width: "100%", background: "var(--brand-surface, #1e293b)", color: "var(--brand-text, #e2e8f0)",
          border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, padding: "4px 6px",
          fontSize: 12, marginBottom: 8,
        }}
      >
        {functions.map((f) => (
          <option key={f.id} value={f.id}>{f.name}</option>
        ))}
      </select>
      {selected.description && (
        <div style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)", fontStyle: "italic", marginBottom: 8 }}>
          {selected.description}
        </div>
      )}
      {selected.params.length === 0 ? (
        <div style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)", padding: "4px 0", fontStyle: "italic" }}>
          {t("runtimeView.noParametersDefined")}
        </div>
      ) : (
        <div style={{ display: "flex", flexDirection: "column", gap: 6, marginBottom: 10 }}>
          {selected.params.map((p) => {
            const raw = currentOverrides[p.name] ?? "";
            const placeholder = p.default !== undefined ? String(p.default) : t("runtimeView.noDefault");
            return (
              <div key={p.name} style={{ display: "flex", alignItems: "center", gap: 6 }}>
                <span style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", minWidth: 90,
                  fontFamily: FONT_IDE_MONO, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                  {p.name}
                </span>
                <input
                  type="text"
                  value={raw}
                  placeholder={placeholder}
                  onChange={(e) => setArg(p.name, e.target.value)}
                  style={{
                    flex: 1, background: "var(--brand-surface, #1e293b)", color: "var(--brand-text, #e2e8f0)",
                    border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 3, padding: "2px 6px",
                    fontSize: 11, fontFamily: FONT_IDE_MONO,
                  }}
                />
              </div>
            );
          })}
        </div>
      )}
      <button
        onClick={handleRun}
        style={{
          width: "100%", background: "#16a34a", color: "#f0fdf4",
          border: "none", borderRadius: 4, padding: "6px 0",
          cursor: "pointer", fontSize: 12, fontWeight: 600,
        }}
      >
        {t("runtimeView.esegui", { nome: selected.name })}
      </button>
    </div>
  );
}
