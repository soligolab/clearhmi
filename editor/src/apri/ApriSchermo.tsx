// The page of the link of a panel's screen, `/open/<panel>#pagina=<id>`
// (phase L3 of the remote link, 18-12-2026, plan
// `2026-12-17-link-remoto-al-sinottico`).
//
// The gateway serves the IDE document at this address, and `admin-main.tsx`
// mounts this page instead of the IDE. What it does:
//
// 1. it asks the gateway for the ticket of the screen, with the cloud session
//    if there is one;
// 2. without a session (401) it shows the cloud login (`LoginScreen`: PIN,
//    «remember me», two-factor), with one more way: «Sign in with a user of
//    the panel», for a panel user with «Remote access»;
// 3. with the ticket it goes to the screen in the same tab
//    (`location.replace`), with the `#pagina=` of the link. The address is
//    the gateway's: no free return address;
// 4. a refusal is a page that says why: a panel that is not yours, a screen
//    turned off in the console, a panel not connected. These clear pages
//    come only after the cloud login. The panel-user login answers a caller
//    with no cloud session with one text for every refusal (unknown panel,
//    screen off, panel not connected, wrong credentials, no «Remote access»):
//    the maintainer's decision 13 of 18-12-2026, phase D7.

import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { api, type EsitoLinkSchermo } from "@/api/client";
import { BrandLogo } from "@/components/BrandLogo";
import { CampoPassword } from "@/components/CampoPassword";
import { LoginScreen } from "@/components/LoginScreen";
import {
  campoAccesso,
  collegamentoAccesso,
  erroreAccesso,
  etichettaAccesso,
  paginaCentrata,
  pulsanteAccesso,
  schedaModulo,
} from "@/components/schermataAccesso";
import { getBrand } from "@/branding";
import { chiaveSessione, useAppStore } from "@/store";
import { prefissoSchermo } from "@/api/prefisso";
import { TEXT_SCALE } from "@/ui/base";
import { frammentoDelLink, pannelloDelLink } from "@/viewer/paginaDalLink";

/** A refusal, as the page says it: an i18n key and its values. */
export interface TestoErrore {
  chiave: string;
  valori?: Record<string, string | number>;
}

/** The text of a refusal of the ticket or of the panel login. `null` for a
 *  401 of the ticket: that is «sign in», not an error. */
export function erroreDelLink(
  esito: Extract<EsitoLinkSchermo, { ok: false }>,
  pannello: string,
  daPannello: boolean,
): TestoErrore | null {
  const { stato, codice } = esito;
  if (codice === "pannello_o_credenziali") return { chiave: "apri.nonRaggiungibile" };
  if (codice === "accesso_remoto_negato") return { chiave: "login.accessoRemotoNegato" };
  if (codice === "cambio_password") return { chiave: "apri.cambioPassword" };
  if (codice === "pannello_da_aggiornare") return { chiave: "apri.daAggiornare", valori: { pannello } };
  if (codice === "password_change_required") return { chiave: "apri.cambioPasswordCloud" };
  switch (stato) {
    case 401:
      return daPannello ? { chiave: "auth.invalidCredentials" } : null;
    case 429:
      return { chiave: "login.troppiTentativi", valori: { s: esito.riprovaFra ?? 60 } };
    case 404:
      return { chiave: daPannello ? "apri.nonTrovato" : "apri.nonTuo", valori: { pannello } };
    case 409:
      return { chiave: "apri.nonAbbinato", valori: { pannello } };
    case 403:
      return { chiave: "apri.spento", valori: { pannello } };
    case 503:
      return { chiave: "apri.nonCollegato", valori: { pannello } };
    default:
      return { chiave: "apri.nonSiApre", valori: { pannello, stato } };
  }
}

/** The address of the screen the gateway gave, with the page of the link.
 *  `null` for an address that is not a screen: the page goes nowhere else. */
export function indirizzoDelloSchermo(url: string, hash: string): string | null {
  // `/screen/` since decision 15 (phase D8), `/schermo/` before.
  const relativo = /^\/(?:screen|schermo)\/[^/]+\//.test(url);
  const assoluto = /^https:\/\/[^/]+\/(?:screen|schermo)\/[^/]+\//.test(url);
  if (!relativo && !assoluto) return null;
  return url.split("#")[0] + frammentoDelLink(hash);
}

/** The session the screen's own page may keep in this browser (same origin):
 *  a new entry from the link starts without it, so the panel session the
 *  gateway opened is the one that counts. Under both public paths of the
 *  screen (phase D8): a panel whose page is older than D8 stays on
 *  `/schermo/`. */
export function dimenticaSessioneDelloSchermo(pannello: string) {
  for (const radice of ["/screen", "/schermo"]) {
    const prefisso = prefissoSchermo(`${radice}/${encodeURIComponent(pannello)}/`);
    try { localStorage.removeItem(chiaveSessione(prefisso)); } catch { /* no storage */ }
  }
}

/** How many times the page may send the browser to the screen in
 *  `GIRI_FINESTRA_MS` before it stops: a browser that does not keep the
 *  screen's cookie (no HTTPS, cookies blocked) comes back here at once, and
 *  without this the two pages would send it back and forth for ever. */
const GIRI_MAX = 3;
const GIRI_FINESTRA_MS = 30_000;
const CHIAVE_GIRI = "hmi.apri.giri";

/** One more trip to the screen: `false` when there were already too many. */
export function unAltroGiro(ora: number = Date.now()): boolean {
  let giri: number[] = [];
  try { giri = JSON.parse(sessionStorage.getItem(CHIAVE_GIRI) ?? "[]") as number[]; } catch { /* none */ }
  giri = (Array.isArray(giri) ? giri : []).filter((t) => typeof t === "number" && ora - t < GIRI_FINESTRA_MS);
  if (giri.length >= GIRI_MAX) return false;
  giri.push(ora);
  try { sessionStorage.setItem(CHIAVE_GIRI, JSON.stringify(giri)); } catch { /* no storage: no guard */ }
  return true;
}

type Vista =
  | { tipo: "prova" }
  | { tipo: "login" }
  | { tipo: "pannello" }
  | { tipo: "errore"; testo: TestoErrore }
  | { tipo: "via" };

function Scheda({ children }: { children: React.ReactNode }) {
  return (
    <div style={paginaCentrata}>
      <div style={schedaModulo(360)}>
        <div style={{ display: "flex", alignItems: "center", gap: 10, marginBottom: 4 }}>
          <BrandLogo />
          <span style={{ color: "var(--brand-text-subtle, #64748b)", fontSize: TEXT_SCALE.text }}>{getBrand().name}</span>
        </div>
        {children}
      </div>
    </div>
  );
}

/** «Sign in with a user of the panel»: name and password of the panel. */
function AccessoUtentePannello({
  pannello,
  onEntrato,
  onIndietro,
}: {
  pannello: string;
  onEntrato: (url: string) => void;
  onIndietro: () => void;
}) {
  const { t } = useTranslation();
  const [utente, setUtente] = useState("");
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [errore, setErrore] = useState<TestoErrore | null>(null);
  const invia = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setErrore(null);
    try {
      const esito = await api.accessoSchermoPannello(pannello, utente, password);
      if (esito.ok) { onEntrato(esito.url); return; }
      setErrore(erroreDelLink(esito, pannello, true));
    } catch {
      setErrore({ chiave: "auth.runtimeUnreachable" });
    } finally {
      setBusy(false);
    }
  };
  return (
    <Scheda>
      <form onSubmit={invia} data-testid="accesso-utente-pannello"
        style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        <div style={{ fontSize: TEXT_SCALE.detail, color: "var(--brand-text-muted, #94a3b8)", lineHeight: 1.4 }}>
          {t("apri.utentePannelloSpiega", { pannello })}
        </div>
        <div>
          <label style={etichettaAccesso}>{t("auth.user")}</label>
          <input type="text" value={utente} autoComplete="username" autoFocus
            onChange={(e) => setUtente(e.target.value)} style={campoAccesso} />
        </div>
        <div>
          <label style={etichettaAccesso}>{t("auth.password")}</label>
          <CampoPassword value={password} autoComplete="current-password"
            onChange={(e) => setPassword(e.target.value)} style={campoAccesso} />
        </div>
        {errore && <div style={erroreAccesso} role="alert">{t(errore.chiave, errore.valori)}</div>}
        <button type="submit" disabled={busy || !utente || !password}
          style={pulsanteAccesso(busy || !utente || !password)}>
          {busy ? t("auth.loggingIn") : t("auth.login")}
        </button>
        <button type="button" onClick={onIndietro} style={collegamentoAccesso}>
          {t("apri.conAccountCloud")}
        </button>
      </form>
    </Scheda>
  );
}

/** The page of the link `/open/<panel>`. */
export function ApriSchermo({ pannello: dato }: { pannello?: string } = {}) {
  const { t } = useTranslation();
  const pannello = dato ?? pannelloDelLink(window.location.pathname) ?? "";
  const authToken = useAppStore((s) => s.authToken);
  const clearAuth = useAppStore((s) => s.clearAuth);
  const [vista, setVista] = useState<Vista>({ tipo: "prova" });
  const [giro, setGiro] = useState(0);

  const vai = useCallback((url: string, daPannello: boolean) => {
    const dove = indirizzoDelloSchermo(url, window.location.hash);
    if (!dove) {
      setVista({ tipo: "errore", testo: { chiave: "apri.nonSiApre", valori: { pannello, stato: 502 } } });
      return;
    }
    if (!unAltroGiro()) {
      setVista({ tipo: "errore", testo: { chiave: "apri.giro" } });
      return;
    }
    if (daPannello) dimenticaSessioneDelloSchermo(pannello);
    setVista({ tipo: "via" });
    window.location.replace(dove);
  }, [pannello]);

  // The ticket: at the start, after a login, and after «Try again».
  useEffect(() => {
    let vivo = true;
    setVista((v) => (v.tipo === "pannello" ? v : { tipo: "prova" }));
    api.apriSchermoDalLink(pannello)
      .then((esito) => {
        if (!vivo) return;
        if (esito.ok) { vai(esito.url, false); return; }
        const testo = erroreDelLink(esito, pannello, false);
        if (testo === null) {
          // No session, or one that ended: the login.
          if (useAppStore.getState().authToken) clearAuth();
          setVista((v) => (v.tipo === "pannello" ? v : { tipo: "login" }));
          return;
        }
        setVista({ tipo: "errore", testo });
      })
      .catch(() => {
        if (vivo) setVista({ tipo: "errore", testo: { chiave: "auth.runtimeUnreachable" } });
      });
    return () => { vivo = false; };
  }, [pannello, authToken, giro, clearAuth, vai]);

  const esci = async () => {
    try { await api.logoutDalGateway(); } catch { /* the session is forgotten anyway */ }
    clearAuth();
    setGiro((n) => n + 1);
  };

  if (vista.tipo === "pannello") {
    return (
      <AccessoUtentePannello pannello={pannello}
        onEntrato={(url) => vai(url, true)}
        onIndietro={() => { setVista({ tipo: "login" }); setGiro((n) => n + 1); }} />
    );
  }
  if (vista.tipo === "login") {
    return (
      <div data-testid="apri-login">
        <LoginScreen motivo="apri.motivo"
          altraStrada={{ testo: t("apri.conUtentePannello"), onClick: () => setVista({ tipo: "pannello" }) }} />
      </div>
    );
  }
  if (vista.tipo === "errore") {
    return (
      <Scheda>
        <div data-testid="apri-errore" role="alert"
          style={{ display: "flex", flexDirection: "column", gap: 14 }}>
          <div style={{ fontSize: TEXT_SCALE.sectionTitle, fontWeight: 600 }}>{t("apri.titoloErrore")}</div>
          <div style={{ lineHeight: 1.5 }}>{t(vista.testo.chiave, vista.testo.valori)}</div>
          <button type="button" onClick={() => setGiro((n) => n + 1)} style={pulsanteAccesso(false)}>
            {t("common.riprova")}
          </button>
          <button type="button" onClick={() => setVista({ tipo: "pannello" })} style={collegamentoAccesso}>
            {t("apri.conUtentePannello")}
          </button>
          {authToken && authToken !== "no-auth" && (
            <button type="button" onClick={() => void esci()} style={collegamentoAccesso}>
              {t("apri.altroAccount")}
            </button>
          )}
        </div>
      </Scheda>
    );
  }
  return (
    <Scheda>
      <div data-testid="apri-attesa" style={{ color: "var(--brand-text-muted, #94a3b8)" }}>
        {t("apri.inApertura", { pannello })}
      </div>
    </Scheda>
  );
}
