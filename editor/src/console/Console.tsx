import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { api } from "@/api/client";
import { useAppStore } from "@/store";
import { LoginScreen } from "@/components/LoginScreen";
import { BarraIdentita } from "@/components/BarraIdentita";
import { useMarchioDellAzienda } from "@/branding/perAzienda";
import { ChangePasswordScreen } from "@/components/ChangePasswordScreen";
import { Aziende } from "./Aziende";
import { Persone } from "./Persone";
import { Marchi } from "./Marchi";
import { Posta } from "./Posta";
import { Installazione } from "./Installazione";
import { Risorse } from "./Risorse";
import { Pannelli } from "./Pannelli";
import { AiPrices } from "./AiPrices";
import { WaitingSignUps } from "./WaitingSignUps";
import {
  GRUPPI, gruppiVisibili, schedaDaHash, schedeVisibiliConsole, type SchedaConsole,
} from "./schedeConsole";
import { RADIUS, TEXT_SCALE, TOUCH_MIN } from "@/ui/base";

/**
 * La console di amministrazione della piattaforma.
 *
 * **Non è una schermata dell'IDE**, ed è una scelta con una ragione precisa
 * (decisione 44 del 06-10-2026): da qui si decide su quale versione gira ogni
 * azienda, e lo strumento che governa le versioni non può essere fissato a una
 * di esse. Oggi la serve il runtime dell'IDE, domani il gateway — e il fatto
 * che sia un'applicazione a sé è ciò che le permetterà di traslocare.
 *
 * Condivide con l'editor solo marchio, lingua e **sessione**: stessa origine,
 * stesso `localStorage["hmi.auth"]`, quindi chi è già entrato nell'IDE si
 * ritrova dentro senza riautenticarsi.
 */
type Scheda = SchedaConsole;

/** The window is narrow (a phone, a small panel): the list of sections goes
 *  above the page instead of on its left. */
const LARGHEZZA_STRETTA = 720;

function useStretto(): boolean {
  const [stretto, setStretto] = useState(() => typeof window !== "undefined" && window.innerWidth < LARGHEZZA_STRETTA);
  useEffect(() => {
    const on = () => setStretto(window.innerWidth < LARGHEZZA_STRETTA);
    window.addEventListener("resize", on);
    return () => window.removeEventListener("resize", on);
  }, []);
  return stretto;
}

export function Console() {
  const { t } = useTranslation();
  const authToken = useAppStore((s) => s.authToken);
  // La prima pagina e il sinottico delle risorse (scelta del maintainer,
  // 08-10-2026): aprendo la console la prima cosa e lo stato delle risorse e
  // quante sono al limite.
  //
  // The section is in the address (`#persone`), 07-12-2026: a reload or a link
  // to a colleague opens the same page, not «Resources».
  const [scheda, setSchedaStato] = useState<Scheda>(
    () => schedaDaHash(window.location.hash, GRUPPI.flatMap((g) => g.schede)) ?? "risorse");
  const setScheda = (s: Scheda) => {
    setSchedaStato(s);
    try { window.history.replaceState(null, "", `#${s}`); } catch { /* no history */ }
  };
  const stretto = useStretto();
  const [piattaforma, setPiattaforma] = useState(false);
  const [cambioPassword, setCambioPassword] = useState(false);
  // Bumped after an approval or a refusal: the section below reads again.
  const [revision, setRevision] = useState(0);
  useMarchioDellAzienda(authToken);
  const [permesso, setPermesso] = useState<boolean | null>(null);
  const [errore, setErrore] = useState<string | null>(null);

  // Si chiede al server, non si deduce dal ruolo nel token: `role` è il ruolo
  // nel progetto, e amministrare la piattaforma è un asse diverso. L'unico
  // modo onesto di saperlo è provare una rotta della console e guardare se
  // risponde 403.
  const verifica = useCallback(() => {
    if (!authToken) return;
    setErrore(null);
    api.amministrazioneAziende()
      .then(() => setPermesso(true))
      .catch((e: unknown) => {
        const msg = e instanceof Error ? e.message : String(e);
        if (msg.includes("403") || msg.toLowerCase().includes("amministratore")) {
          setPermesso(false);
        } else {
          setPermesso(false);
          setErrore(msg);
        }
      });
  }, [authToken]);

  useEffect(verifica, [verifica]);

  // Chi amministra la piattaforma vede due sezioni in piu. Lo dice il server:
  // dedurlo dal ruolo nel token sarebbe sbagliato, perche amministrare la
  // piattaforma e un asse diverso dal ruolo nel progetto.
  useEffect(() => {
    if (!authToken) return;
    api.whoami()
      .then((me) => setPiattaforma(me.amministratore_piattaforma === true))
      .catch(() => setPiattaforma(false));
  }, [authToken]);
  // I pannelli esistono solo sul gateway (11-10-2026): altrove la sezione
  // non c'è, invece di comparire vuota.
  const [gateway, setGateway] = useState(false);
  useEffect(() => {
    api.identitaStato().then((st) => setGateway(!!st.gateway)).catch(() => setGateway(false));
  }, []);

  const visibili = schedeVisibiliConsole(piattaforma, gateway);
  // A section this person cannot see (a stale link, a role that changed) goes
  // back to «Resources» once we know what they can see.
  useEffect(() => {
    if (permesso && !visibili.includes(scheda)) setSchedaStato("risorse");
  }, [permesso, piattaforma, gateway]); // eslint-disable-line react-hooks/exhaustive-deps

  if (!authToken) return <LoginScreen />;

  if (permesso === null) {
    return <Centro>{t("console.verifica")}</Centro>;
  }

  if (!permesso) {
    return (
      <Centro>
        <strong style={{ fontSize: TEXT_SCALE.sectionTitle }}>{t("console.nonPermesso")}</strong>
        <p style={{ color: "var(--brand-text-muted, #94a3b8)", fontSize: TEXT_SCALE.text, maxWidth: 420, lineHeight: 1.5 }}>
          {t("console.nonPermessoSpiegazione")}
        </p>
        {errore && (
          <code style={{ fontSize: TEXT_SCALE.detail, color: "var(--brand-text-subtle, #64748b)" }}>{errore}</code>
        )}
      </Centro>
    );
  }

  if (cambioPassword) {
    return <ChangePasswordScreen onAnnulla={() => setCambioPassword(false)} />;
  }

  return (
    // Colonna: la barra in cima, il resto sotto. Prima la console non aveva
    // ne' il nome di chi era dentro ne' un modo di uscirne — si entrava e
    // l'unica via era riscrivere l'indirizzo. Segnalato dal maintainer
    // l'08-10-2026.
    <div style={{ height: "100%", display: "flex", flexDirection: "column", color: "var(--brand-text, #e2e8f0)" }}>
      <BarraIdentita dove="console" onCambiaPassword={() => setCambioPassword(true)} />
      <div style={{ flex: 1, display: "flex", flexDirection: stretto ? "column" : "row", minHeight: 0 }}>
      {/* Colonna a sinistra invece di una barra in alto (scelta del maintainer,
          06-10-2026): regge la crescita — posta, quote, pannelli, registro —
          ed è la stessa forma della Configurazione dell'IDE, che è già un
          albero a sinistra. */}
      <aside
        style={{
          width: stretto ? "auto" : 210, flexShrink: 0, display: "flex", flexDirection: "column",
          [stretto ? "borderBottom" : "borderRight"]: "1px solid var(--brand-surface-2, #334155)",
          background: "var(--brand-surface, #1e293b)",
        }}
      >
        <nav
          aria-label={t("console.titolo")}
          style={{
            padding: 8, display: "flex", gap: 2,
            flexDirection: stretto ? "row" : "column",
            overflowX: stretto ? "auto" : "visible", flexWrap: "nowrap",
          }}
        >
          {gruppiVisibili(visibili).map((g) => (
            <div
              key={g.gruppo ?? "inizio"}
              style={{ display: "flex", flexDirection: stretto ? "row" : "column", gap: 2, flexShrink: 0 }}
            >
              {/* The title of a group: a quiet label, not a button. Hidden
                  when the list is a strip above the page. */}
              {g.gruppo && !stretto && (
                <div style={{
                  margin: "12px 0 2px", padding: "0 12px", fontSize: TEXT_SCALE.detail, textTransform: "uppercase",
                  letterSpacing: 0.6, color: "var(--brand-text-subtle, #64748b)",
                }}>
                  {t(`console.gruppi.${g.gruppo}`)}
                </div>
              )}
              {g.schede.map((sc) => (
                <button
                  key={sc}
                  onClick={() => setScheda(sc)}
                  aria-current={scheda === sc ? "page" : undefined}
                  style={{
                    textAlign: "left", whiteSpace: "nowrap",
                    // A quiet mark (07-12-2026): a full block of the brand
                    // colour competed with the buttons of the page.
                    background: scheda === sc ? "var(--brand-surface-2, #334155)" : "transparent",
                    color: scheda === sc ? "var(--brand-text, #e2e8f0)" : "var(--brand-text-muted, #94a3b8)",
                    border: "none", borderRadius: RADIUS.button, padding: "8px 12px", minHeight: TOUCH_MIN,
                    boxShadow: scheda === sc ? "inset 3px 0 0 var(--brand-primary, #c2500f)" : "none",
                    cursor: "pointer", fontSize: TEXT_SCALE.text, fontWeight: scheda === sc ? 600 : 400,
                  }}
                >
                  {t(`console.scheda.${sc}`)}
                </button>
              ))}
            </div>
          ))}
        </nav>
      </aside>

      <main style={{ flex: 1, overflowY: "auto", padding: "20px 24px", minWidth: 0 }}>
        {/* A readable width: on a wide screen a form field ran for 900 px. */}
        <div style={{ maxWidth: 1200, margin: "0 auto" }}>
        <h1 style={{ fontSize: TEXT_SCALE.pageTitle, fontWeight: 600, margin: "0 0 16px" }}>{t(`console.scheda.${scheda}`)}</h1>
        {piattaforma && gateway && <WaitingSignUps onChanged={() => setRevision((n) => n + 1)} />}
        <div key={revision}>
        {scheda === "risorse" && <Risorse />}
        {scheda === "aziende" && <Aziende piattaforma={piattaforma} />}
        {scheda === "marchi" && <Marchi piattaforma={piattaforma} />}
        {scheda === "persone" && <Persone piattaforma={piattaforma} />}
        {scheda === "posta" && <Posta />}
        {scheda === "pannelli" && <Pannelli />}
        {scheda === "prezzi-ia" && <AiPrices />}
        {scheda === "installazione" && <Installazione />}
        </div>
        </div>
      </main>
      </div>
    </div>
  );
}

function Centro({ children }: { children: React.ReactNode }) {
  return (
    <div
      style={{
        height: "100%", display: "flex", flexDirection: "column",
        alignItems: "center", justifyContent: "center", gap: 10,
        background: "var(--brand-bg, #0f172a)", color: "var(--brand-text, #e2e8f0)",
        textAlign: "center", padding: 24,
      }}
    >
      {children}
    </div>
  );
}
