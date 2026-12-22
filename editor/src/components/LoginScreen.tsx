import { CampoPassword } from "@/components/CampoPassword";
import { useEffect, useRef, useState } from "react";
import { prendiAvvisoAccesso } from "@/auth/avvisoAccesso";
import { useTranslation } from "react-i18next";
import { BrandLogo } from "@/components/BrandLogo";
import { getBrand } from "@/branding";
import {
  api, AccountHeldError, DaConfermareError, PanelOfflineError, RateLimitedError, RemoteAccessDeniedError,
  RuntimeUnavailableError, type LoginOk,
} from "@/api/client";
import { useAppStore } from "@/store";
import {
  campoAccesso,
  casellaAccesso,
  collegamentoAccesso,
  erroreAccesso,
  etichettaAccesso,
  paginaCentrata,
  pulsanteAccesso,
  schedaModulo,
} from "@/components/schermataAccesso";
import { RADIUS, TEXT_SCALE, TOUCH_MIN } from "@/ui/base";
import { AccessoPin } from "@/components/accesso/AccessoPin";
import { Registrazione } from "@/components/accesso/Registrazione";
import { LinkLegali } from "@/components/accesso/LinkLegali";

/** Le attese del login (decisione del maintainer, 09-11-2026). Sul WP630 in
 *  affanno il pulsante restava su «Accesso…» per minuti, e sembrava bloccato:
 *  dopo 10 s dice che il pannello è lento, a 60 s si ferma e lo dice. Con le
 *  credenziali dell'installazione (l'IDE, il gateway) a rispondere è il server
 *  dell'IDE, non un pannello, e il testo lo dice. */
const LOGIN_LENTO_MS = 10_000;
const LOGIN_MAX_MS = 60_000;

/**
 * Minimal login screen shown when the store has no auth token.
 * Calls POST /api/auth/login, stores the returned token, and the App
 * unmounts/remounts to render the authenticated UI.
 *
 * Dal 30-10-2026 (ramo C di `docs/archive/2026-10-26-aprire-sws-soligo-net.md`)
 * le strade per entrare, sugli utenti dell'installazione, sono tre: password
 * (con «ricordami» 30 giorni), PIN per posta, registrazione con il codice di
 * conferma. Le ultime due compaiono solo se `/api/identita/stato` le offre.
 * Su un pannello resta il login di sempre, con le sessioni in memoria.
 */
export function LoginScreen({
  onCancel,
  motivo,
  testoAttesa,
  altraStrada,
}: {
  onCancel?: () => void;
  /** One more way in, under the form: on the page of the link of a panel's
   *  screen, «Sign in with a user of the panel» (phase L3 of the remote
   *  link, 18-12-2026). */
  altraStrada?: { testo: string; onClick: () => void };
  /** Il testo del pulsante mentre la richiesta è in volo, al posto di
   *  «Accesso…»: il login chiesto da «Aggiorna ora» dice «Aggiornamento in
   *  avvio…», perché è quello che sta succedendo. */
  testoAttesa?: string;
  /** Chiave i18n del motivo per cui si è finiti qui, quando non è ovvio —
   *  per esempio perché l'autenticazione si è **accesa adesso**, definendo il
   *  primo utente del progetto. Un login comparso dal nulla senza una riga di
   *  spiegazione è già di per sé il difetto. */
  motivo?: string | null;
} = {}) {
  const { t } = useTranslation();
  const setAuth = useAppStore((s) => s.setAuth);
  // Su un'istanza IDE le credenziali sono quelle dell'INSTALLAZIONE e
  // l'identità è l'email; su un pannello sono quelle del progetto, dove
  // l'utente si chiama davvero `admin` (lo crea il seme di recupero) e
  // precompilarlo aiuta. Dal 06-10-2026 lo si chiede invece di indovinarlo:
  // proporre «admin» su un IDE che vuole un indirizzo è un suggerimento
  // sbagliato, ed è stato segnalato appena creato il primo amministratore.
  const [perInstallazione, setPerInstallazione] = useState<boolean | null>(null);
  const [username, setUsername] = useState("");
  const [offre, setOffre] = useState<{ pin: boolean; registrazione: boolean; testiLegali: boolean }>(
    { pin: false, registrazione: false, testiLegali: false });
  const [vista, setVista] = useState<"password" | "pin" | "registrazione" | "conferma">("password");
  const [ricordami, setRicordami] = useState(false);
  useEffect(() => {
    let vivo = true;
    api.identitaStato()
      .then((st) => {
        if (!vivo) return;
        setPerInstallazione(!!st.gestita);
        setOffre({ pin: !!st.pin, registrazione: !!st.registrazione, testiLegali: !!st.testi_legali });
        // «Sign up for free» on the landing page opens the form at once.
        if (st.registrazione && new URLSearchParams(window.location.search).has("registrati")) {
          setVista("registrazione");
        }
        if (!st.gestita) setUsername("admin");
      })
      .catch(() => { if (vivo) { setPerInstallazione(false); setUsername("admin"); } });
    return () => { vivo = false; };
  }, []);
  const [password, setPassword] = useState("");
  // Why we're back here, when the page that sent us said it (22-11-2026: a
  // session closed under the change-password page). Read once.
  const [error, setError]       = useState<string | null>(prendiAvvisoAccesso);
  const [busy, setBusy]         = useState(false);
  // Oltre LOGIN_LENTO_MS senza risposta.
  const [lento, setLento]       = useState(false);
  // La richiesta in volo: si annulla a LOGIN_MAX_MS, o se la schermata se ne va
  // prima — un login riuscito dopo «Annulla» farebbe entrare chi ha rinunciato.
  const richiesta = useRef<AbortController | null>(null);
  useEffect(() => () => richiesta.current?.abort(), []);

  // Lockout countdown: millisecond epoch when the lockout expires.
  const [lockedUntilMs, setLockedUntilMs] = useState<number | null>(null);
  const [countdown, setCountdown]         = useState(0);
  const timerRef = useRef<ReturnType<typeof setInterval> | null>(null);

  useEffect(() => {
    if (lockedUntilMs === null) {
      if (timerRef.current !== null) {
        clearInterval(timerRef.current);
        timerRef.current = null;
      }
      return;
    }
    const tick = () => {
      const remaining = Math.ceil((lockedUntilMs - Date.now()) / 1000);
      if (remaining <= 0) {
        setLockedUntilMs(null);
        setCountdown(0);
        setError(null);
      } else {
        setCountdown(remaining);
      }
    };
    tick();
    timerRef.current = setInterval(tick, 1000);
    return () => {
      if (timerRef.current !== null) clearInterval(timerRef.current);
    };
  }, [lockedUntilMs]);

  const isLocked = lockedUntilMs !== null && countdown > 0;

  const entrato = (res: LoginOk) =>
    setAuth(res.token, res.username, res.role, res.must_change_password, res.expires_at_ms);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (isLocked) return;
    setError(null);
    setBusy(true);
    const ctrl = new AbortController();
    richiesta.current = ctrl;
    const avviso = setTimeout(() => setLento(true), LOGIN_LENTO_MS);
    const stop = setTimeout(() => ctrl.abort(), LOGIN_MAX_MS);
    try {
      entrato(await api.login(username, password, perInstallazione === true && ricordami, false, ctrl.signal));
    } catch (e: unknown) {
      if (ctrl.signal.aborted) {
        setError(t("login.nessunaRisposta"));
      } else if (e instanceof RemoteAccessDeniedError) {
        // The password was right, the place is not (18-12-2026).
        setError(t("login.accessoRemotoNegato"));
      } else if (e instanceof AccountHeldError) {
        setError(t(e.suspended ? "accesso.accountSospeso" : "accesso.inAttesa"));
      } else if (e instanceof DaConfermareError) {
        setVista("conferma");
      } else if (e instanceof RateLimitedError) {
        setLockedUntilMs(Date.now() + e.retryAfterSecs * 1000);
        setCountdown(e.retryAfterSecs);
        setError(t("login.troppiTentativi", { s: e.retryAfterSecs }));
      } else if (e instanceof RuntimeUnavailableError) {
        setError(t("auth.runtimeUnreachable"));
      } else if (e instanceof PanelOfflineError) {
        // The remote screen of a panel out of the cloud tunnel (21-12-2026).
        setError(e.message);
      } else {
        setError(t("auth.invalidCredentials"));
      }
      console.warn("login failed:", e);
    } finally {
      clearTimeout(avviso);
      clearTimeout(stop);
      if (richiesta.current === ctrl) richiesta.current = null;
      setLento(false);
      setBusy(false);
    }
  };

  return (
    <div style={paginaCentrata}>
      <div style={schedaModulo(vista === "registrazione" ? 380 : 320)}>
        {/* Il marchio, non «SWS» cablato (28-10-2026): su un'istanza con un
            marchio proprio la schermata d'accesso era l'unico posto che
            diceva ancora «SWS». The long name comes from the brand: for the
            "sws" brand it is «SWS — SCADA Web Studio» (maintainer decision of
            2026-12-18). **La versione del runtime qui NON si mette**, ed è
            una scelta del maintainer: dirla prima del login la dice anche a
            chi non è entrato. Vedi `versioneRuntime.ts`. */}
        <div style={{ display: "flex", alignItems: "center", gap: 10, marginBottom: 4 }}>
          <BrandLogo />
          <span style={{ color: "var(--brand-text-subtle, #64748b)", fontSize: TEXT_SCALE.text }}>{getBrand().name}</span>
        </div>
        {vista === "pin" && (
          <AccessoPin emailIniziale={username} onEntrato={entrato} onIndietro={() => setVista("password")} />
        )}
        {(vista === "registrazione" || vista === "conferma") && (
          <Registrazione emailIniziale={vista === "conferma" ? username : ""}
            passo={vista === "conferma" ? "codice" : "modulo"}
            onEntrato={entrato} onIndietro={() => setVista("password")} />
        )}
        {vista === "password" && (
        <form onSubmit={submit} style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        {motivo && (
          <div style={{ fontSize: TEXT_SCALE.detail, color: "var(--brand-warning-soft, #fbbf24)", background: "var(--hmi-warning-bg, #78350f33)", padding: "8px 12px", borderRadius: RADIUS.box, lineHeight: 1.4 }}>
            {t(motivo)}
          </div>
        )}
        <div>
          <label style={etichettaAccesso}>
            {perInstallazione ? t("auth.email") : t("auth.user")}
          </label>
          <input
            type={perInstallazione ? "email" : "text"}
            value={username}
            onChange={(e) => setUsername(e.target.value)}
            autoComplete={perInstallazione ? "email" : "username"}
            disabled={isLocked}
            style={campoAccesso}
          />
        </div>
        <div>
          <label style={etichettaAccesso}>{t("auth.password")}</label>
          <CampoPassword
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            autoComplete="current-password"
            autoFocus
            disabled={isLocked}
            style={campoAccesso}
          />
        </div>
        {/* Solo per gli utenti dell'installazione: le sessioni del progetto
            stanno in memoria, e 30 giorni non li reggerebbero comunque. */}
        {perInstallazione && (
          <label style={casellaAccesso}>
            <input type="checkbox" checked={ricordami} onChange={(e) => setRicordami(e.target.checked)} />
            {t("accesso.ricordami")}
          </label>
        )}
        {error && (
          <div style={erroreAccesso}>
            {isLocked ? t("login.accountBloccato", { s: countdown }) : error}
          </div>
        )}
        <button
          type="submit"
          disabled={busy || !password || !username || isLocked}
          style={pulsanteAccesso(busy || isLocked || !password || !username)}
        >
          {isLocked ? `${t("auth.locked", { s: countdown })}`
            : busy ? (lento ? t(perInstallazione === true ? "login.serverRispondeLentamente" : "login.rispondeLentamente")
              : testoAttesa ?? t("auth.loggingIn"))
            : t("auth.login")}
        </button>
        {(offre.pin || offre.registrazione) && (
          <div style={{ display: "flex", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
            {offre.pin && (
              <button type="button" onClick={() => setVista("pin")} style={collegamentoAccesso}>{t("accesso.conPin")}</button>
            )}
            {offre.registrazione && (
              <button type="button" onClick={() => setVista("registrazione")} style={collegamentoAccesso}>{t("accesso.creaAccount")}</button>
            )}
          </div>
        )}
        {altraStrada && (
          <button type="button" onClick={altraStrada.onClick} style={collegamentoAccesso}
            data-testid="altra-strada">
            {altraStrada.testo}
          </button>
        )}
        {onCancel && (
          <button
            type="button"
            onClick={onCancel}
            style={{
              background: "transparent",
              color: "var(--brand-text-subtle, #64748b)",
              border: "none",
              cursor: "pointer",
              fontSize: TEXT_SCALE.text,
              padding: 0,
              minHeight: TOUCH_MIN,
              textAlign: "left",
            }}
          >
            {t("login.backToTheProjectList")}
          </button>
        )}
        {perInstallazione === false && (
          <p style={{ fontSize: TEXT_SCALE.detail, color: "var(--brand-text-subtle, #94a3b8)", margin: 0 }}>
            {t("login.inMemorySessionsARuntime")}
          </p>
        )}
        </form>
        )}
        {/* Under the login form and under the PIN request (17-12-2026). The
            registration form has the two links in its first checkbox. */}
        {offre.testiLegali && (vista === "password" || vista === "pin") && <LinkLegali />}
      </div>
    </div>
  );
}
