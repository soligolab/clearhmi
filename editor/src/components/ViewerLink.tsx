import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { api, getRuntimeBaseUrl } from "@/api/client";
import { DROP_ITEM, HDR_GHOST } from "@/components/headerStyles";
import { Icona } from "@/components/Icona";
import { linkCloud, linkLan, PulsanteCopiaLink } from "@/components/LinkSchermo";

/** How the button shows (phase 2c): icon and text above 1280 px, icon only
 *  below, an item of the «⋯» menu at 800 px. */
export type HeaderButtonVariant = "full" | "icon" | "item";
import { viewerUrlFromAdmin } from "@/runtimeUrl";
import { useAppStore } from "@/store";
import { pagineNavigabili } from "@/boot/tipi";

/** The page open in the editor, if a link can open it (phase L4 of the remote
 *  link): a page one navigates to, not a faceplate, a frame, a boot page or a
 *  window page. A primitive from the store, so an edit does not re-render. */
function usePaginaDelLink(): { id: string; nome: string } | null {
  const id = useAppStore((s) => {
    const p = s.pages.find((x) => x.id === s.currentPageId);
    return p && pagineNavigabili([p]).length === 1 ? p.id : null;
  });
  const nome = useAppStore((s) => (id ? s.pages.find((x) => x.id === id)?.name ?? null : null));
  return id ? { id, nome: nome || id } : null;
}

/** The wrapper of a header button and its notes: a row in the header, a
 *  column in the «⋯» menu. */
const riga = (variant: HeaderButtonVariant): React.CSSProperties => variant === "item"
  ? { display: "flex", flexDirection: "column" }
  : { display: "flex", alignItems: "center", gap: 6 };

/** Il pannello dietro un indirizzo del tunnel (`https://sws.soligo.net/dev/<pannello>`),
 *  se l'indirizzo è di questo stesso sito: è il caso dell'IDE nel cloud
 *  collegato a un pannello (29-10-2026). Lì la pagina operatore non ha una
 *  porta sua, e si apre come **schermo remoto** (`/screen/<pannello>/`). */
export function pannelloDelTunnel(url: string | null | undefined, origine: string): string | null {
  if (!url) return null;
  try {
    const u = new URL(url);
    if (u.origin !== origine) return null;
    const m = /^\/dev\/([^/]+)\/?$/.exec(u.pathname);
    return m ? decodeURIComponent(m[1]) : null;
  } catch {
    return null;
  }
}

/** Quanto si aspetta il runtime prima di dichiararlo non raggiungibile. */
const PROBE_TIMEOUT_MS = 4000;
/** Per quanto resta a schermo l'esito di un sondaggio fallito. */
const MESSAGE_MS = 8000;

/**
 * Apre la pagina operatore del runtime in una scheda nuova del browser.
 *
 * **Quale runtime**: quello a cui l'IDE è connesso, se c'è — dopo un deploy è
 * l'unico che interessa guardare. Senza connessione ricade sul runtime che sta
 * servendo questa SPA. Su `start_editor.sh`, che è solo-IDE e non ha viewer, il
 * sondaggio fallisce e lo dice invece di aprire una scheda bianca.
 *
 * **Perché sonda prima di aprire**: il caso normale in cui si preme questo
 * bottone è "il dispositivo non risponde più". Aprire comunque darebbe una
 * scheda vuota con un errore del browser, che non distingue "spento" da
 * "certificato non accettato" — due problemi con due rimedi diversi.
 */
export function ViewerLink({ variant = "full" }: { variant?: HeaderButtonVariant }) {
  const { t } = useTranslation();
  const remoteConnected = useAppStore((s) => s.remoteConnected);
  const remoteUrl       = useAppStore((s) => s.remoteUrl);
  const [probing, setProbing] = useState(false);
  const [error, setError]     = useState<string | null>(null);
  // true quando il probe e' fallito su un URL https: oltre al messaggio si
  // offre l'azione "accetta il certificato" (il viewer e' un ORIGIN diverso
  // dall'IDE: l'accettazione fatta per :7444 non copre :7443).
  const [offerCertAction, setOfferCertAction] = useState(false);
  // `remoteUrl` nello store lo scrive RuntimeConnectionTab, quindi resta vuoto
  // finché in questa sessione non si è aperta Configurazione → Istanza → Device → Connessione. Chi
  // ricarica l'IDE e vuole subito guardare il dispositivo si troverebbe il
  // bottone puntato al runtime locale. Una domanda al server al montaggio
  // dell'header costa una richiesta e toglie il caso.
  const [serverRemoteUrl, setServerRemoteUrl] = useState<string | null>(null);
  const pagina = usePaginaDelLink();
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => () => { if (timerRef.current) clearTimeout(timerRef.current); }, []);

  useEffect(() => {
    let alive = true;
    api.remoteStatus()
      .then((s) => { if (alive) setServerRemoteUrl(s.connected ? (s.url ?? null) : null); })
      .catch(() => { /* non critico: si ricade sul runtime locale */ });

    // Senza questi ascoltatori una disconnessione lascerebbe il vecchio
    // indirizzo qui dentro, e il bottone continuerebbe a puntare a un
    // dispositivo da cui l'utente si è appena staccato. Sono gli stessi eventi
    // che già usa l'header per la pill di Deploy.
    const onConn = (e: Event) => {
      const url = (e as CustomEvent<{ url?: string }>).detail?.url;
      setServerRemoteUrl(url ?? null);
    };
    const onDisc = () => setServerRemoteUrl(null);
    window.addEventListener("hmi:runtime-connected", onConn);
    window.addEventListener("hmi:runtime-disconnected", onDisc);
    return () => {
      alive = false;
      window.removeEventListener("hmi:runtime-connected", onConn);
      window.removeEventListener("hmi:runtime-disconnected", onDisc);
    };
  }, []);

  // Il runtime connesso vince sul locale. Lo store ha la parola definitiva
  // quando c'è (l'utente può essersi appena connesso o disconnesso senza
  // ricaricare); la risposta del server copre l'avvio a freddo.
  // `getRuntimeBaseUrl()` copre il caso in cui la SPA punta a un'origine
  // diversa (ARCH-004); altrimenti è la finestra stessa a dire da dove è
  // stata servita.
  const connectedUrl = remoteConnected ? (remoteUrl ?? serverRemoteUrl) : serverRemoteUrl;
  // `||` e non `??`: getRuntimeBaseUrl() restituisce la stringa **vuota**
  // quando la SPA è servita dalla sua stessa origine, non `null`.
  const adminUrl = connectedUrl || getRuntimeBaseUrl() || window.location.origin;
  const viewerUrl = viewerUrlFromAdmin(adminUrl);
  const pannello = pannelloDelTunnel(connectedUrl, window.location.origin);
  if (pannello) return <SchermoRemoto pannello={pannello} variant={variant} pagina={pagina} />;
  if (!viewerUrl) return null;

  const showError = (msg: string, certAction = false) => {
    setError(msg);
    setOfferCertAction(certAction);
    if (timerRef.current) clearTimeout(timerRef.current);
    timerRef.current = setTimeout(() => { setError(null); setOfferCertAction(false); }, MESSAGE_MS);
  };

  const handleClick = async () => {
    if (probing) return;
    setProbing(true);
    setError(null);
    try {
      // `/health` è pre-auth su entrambe le porte e il runtime manda CORS
      // permissivo, quindi la risposta è leggibile davvero — non un opaco che
      // costringerebbe a indovinare.
      const res = await fetch(`${viewerUrl}/health`, {
        cache: "no-store",
        signal: AbortSignal.timeout(PROBE_TIMEOUT_MS),
      });
      if (!res.ok) {
        showError(t("header.viewerBadStatus", { status: res.status }));
        return;
      }
      window.open(viewerUrl, "_blank", "noopener");
    } catch {
      // Il fetch fallisce allo stesso modo per host spento, porta chiusa e
      // certificato self-signed non ancora accettato: il messaggio nomina
      // l'ultimo caso perché è l'unico che si risolve senza toccare il
      // dispositivo, ed è quello che sorprende.
      const isTls = viewerUrl.startsWith("https:");
      showError(
        isTls
          ? t("header.viewerUnreachableTls", { url: viewerUrl })
          : t("header.viewerUnreachable", { url: viewerUrl }),
        isTls,
      );
    } finally {
      setProbing(false);
    }
  };

  return (
    <div style={riga(variant)}>
      <button
        style={{ ...(variant === "item" ? DROP_ITEM : HDR_GHOST), opacity: probing ? 0.6 : 1 }}
        data-hdr-btn={variant === "item" ? undefined : ""}
        data-testid="header-viewer"
        disabled={probing}
        onClick={() => void handleClick()}
        title={t("header.openViewerTitle", { url: viewerUrl })}
        aria-label={t("header.viewerLabel")}
      >
        {probing ? t("header.viewerProbing") : variant === "icon" ? <Icona emoji="🖥" /> : t("header.openViewer")}
      </button>
      {/* The same probe as the Viewer button before the copy (phase D7): an
          IDE with no runtime behind it (`start_editor.sh`) has no viewer. */}
      <PulsanteCopiaLink link={linkLan(viewerUrl, pagina?.id)} tipo="lan" pagina={pagina?.nome}
        sonda={viewerUrl} variant={variant} />
      {error && (
        <span
          role="status"
          style={{
            fontSize: 11,
            maxWidth: 320,
            color: "var(--brand-danger, #ef4444)",
            whiteSpace: "nowrap",
            overflow: "hidden",
            textOverflow: "ellipsis",
          }}
          title={error}
        >
          {error}
        </span>
      )}
      {error && offerCertAction && (
        <button
          style={{ ...HDR_GHOST, whiteSpace: "nowrap" }}
          title={t("header.viewerAcceptCertTitle", { url: viewerUrl })}
          onClick={() => {
            // Apre /health sull'origin del VIEWER: il browser mostra l'avviso
            // del certificato, l'utente lo accetta li', torna qui e ripreme
            // il bottone Viewer — stavolta il probe passa.
            window.open(`${viewerUrl}/health`, "_blank", "noopener");
            setError(null);
            setOfferCertAction(false);
          }}
        >
          {t("header.viewerAcceptCert")}
        </button>
      )}
    </div>
  );
}

/** Il tasto Viewer dell'IDE nel cloud collegato a un pannello (29-10-2026,
 *  `docs/archive/2026-10-29-schermo-remoto.md`): apre la pagina operatore del
 *  pannello attraverso il tunnel. Il gateway dà un biglietto monouso e lo
 *  scambia con un cookie ristretto a quel pannello: una scheda nuova non
 *  potrebbe portare il gettone della sessione. */
function SchermoRemoto({ pannello, variant, pagina }: {
  pannello: string;
  variant: HeaderButtonVariant;
  pagina: { id: string; nome: string } | null;
}) {
  const { t } = useTranslation();
  const [inCorso, setInCorso] = useState(false);
  const [errore, setErrore] = useState<string | null>(null);
  const apri = async () => {
    if (inCorso) return;
    setInCorso(true);
    setErrore(null);
    // La scheda si apre **subito**, dentro il clic: aperta dopo l'attesa del
    // biglietto, il browser la prenderebbe per una finestra non richiesta.
    const scheda = window.open("about:blank", "_blank");
    try {
      const { url } = await api.bigliettoSchermo(pannello);
      const dove = new URL(url, window.location.origin).toString();
      if (scheda) {
        scheda.opener = null;
        scheda.location.href = dove;
      } else {
        window.open(dove, "_blank", "noopener");
      }
    } catch (e) {
      scheda?.close();
      setErrore(e instanceof Error ? e.message : String(e));
    } finally {
      setInCorso(false);
    }
  };
  return (
    <div style={riga(variant)}>
      <button
        style={{ ...(variant === "item" ? DROP_ITEM : HDR_GHOST), opacity: inCorso ? 0.6 : 1 }}
        data-hdr-btn={variant === "item" ? undefined : ""}
        disabled={inCorso}
        onClick={() => void apri()}
        title={t("header.schermoRemotoTitolo", { pannello })}
        aria-label={t("header.viewerLabel")}
        data-testid="apri-schermo-remoto"
      >
        {variant === "icon" ? <Icona emoji="🖥" /> : t("header.openViewer")}
      </button>
      {/* The link of the cloud: the gateway's `/open/<panel>`, with the login
          (phase L3), on the page open in the editor. */}
      <PulsanteCopiaLink link={linkCloud(window.location.origin, pannello, pagina?.id)} tipo="cloud"
        pagina={pagina?.nome} variant={variant} />
      {errore && (
        <span role="status" title={errore} style={{
          fontSize: 11, maxWidth: 320, color: "var(--brand-danger, #ef4444)",
          whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis",
        }}>{errore}</span>
      )}
    </div>
  );
}
