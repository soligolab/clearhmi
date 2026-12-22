import { MARGINE_PAGINA_BENVENUTO } from "@/ui/base";
import { getBrand } from "@/branding";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { api } from "@/api/client";
import { useAppStore } from "@/store";
import { identitaPagina, paginaVecchia } from "@/versione";
import { ChiudiAccount } from "@/components/accesso/ChiudiAccount";

/**
 * La barra sopra l'elenco dei progetti: chi sei, per conto di chi, e cosa
 * puoi fare da qui.
 *
 * **Perché esiste.** Dopo il login la schermata mostrava un elenco di
 * progetti e nient'altro: nessun nome, nessuna azienda, nessun modo di
 * uscire, e la console di amministrazione si raggiungeva **solo** digitando
 * `/index-console.html` a mano. Richiesta del maintainer del 07-10-2026:
 * «quello che mi aspetto è che dopo il login compaia una console di selezione
 * dei progetti e una barra che mi dia le informazioni base tipo chi sono e
 * cosa ci faccio la».
 *
 * Sta **solo** qui, non dentro l'editor: a progetto aperto lo spazio
 * verticale è del canvas (scelta del maintainer fra le tre proposte).
 *
 * L'azienda si nomina solo quando c'è davvero qualcosa da nominare: chi sta
 * nella sola azienda implicita non deve incontrare un concetto che per lui
 * non esiste — è la stessa regola dei titoli di gruppo nell'elenco.
 */
export function BarraIdentita({
  onCambiaPassword,
  onPairPanel,
  dove = "ide",
}: {
  onCambiaPassword: () => void;
  /** «Abbina un pannello…» with no project (13-11-2026): only in the cloud,
   *  where the page passes it. */
  onPairPanel?: () => void;
  /** Dove sta la barra. Una sola barra per due posti: nell'IDE offre la
   *  console, nella console offre il ritorno all'IDE. Due componenti
   *  sarebbero due «Esci» da tenere d'accordo. */
  dove?: "ide" | "console";
}) {
  const { t } = useTranslation();
  const authUser = useAppStore((s) => s.authUser);
  const clearAuth = useAppStore((s) => s.clearAuth);
  const [amministratore, setAmministratore] = useState(false);
  const [aziende, setAziende] = useState<{ nome: string; implicita: boolean; ruolo?: string }[]>([]);
  // La firma della build, in fondo al menu. Non una schermata «info»: la
  // domanda «quello che vedo e aggiornato?» viene mentre si lavora, e la
  // risposta deve stare dove si e gia cliccato.
  const [sistema, setSistema] = useState<import("@/api/client").SystemStatus | null>(null);
  const [aperto, setAperto] = useState(false);
  // Chiudere l'account da sé: solo chi si è registrato (30-10-2026).
  const [chiudibile, setChiudibile] = useState(false);
  const [chiusura, setChiusura] = useState(false);
  const box = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    api
      .whoami()
      .then((me) => setAmministratore(me.amministratore_piattaforma === true))
      .catch(() => setAmministratore(false));
    api.mieAziende().then(setAziende).catch(() => setAziende([]));
    api.getSystemStatus().then(setSistema).catch(() => setSistema(null));
    api.statoAccount().then((a) => setChiudibile(a.chiudibile)).catch(() => setChiudibile(false));
  }, []);

  // Un menu che non si chiude cliccando fuori resta aperto sopra il contenuto
  // e sembra rotto.
  useEffect(() => {
    if (!aperto) return;
    const fuori = (e: MouseEvent) => {
      if (box.current && !box.current.contains(e.target as Node)) setAperto(false);
    };
    const esc = (e: KeyboardEvent) => { if (e.key === "Escape") setAperto(false); };
    document.addEventListener("mousedown", fuori);
    document.addEventListener("keydown", esc);
    return () => {
      document.removeEventListener("mousedown", fuori);
      document.removeEventListener("keydown", esc);
    };
  }, [aperto]);

  // Chi amministra almeno un'azienda entra in console quanto chi amministra
  // la piattaforma: il ruolo lo porta gia `mie-aziende`, non serve chiederlo
  // di nuovo.
  const amministraUnAzienda = aziende.some((a) => a.ruolo === "amministratore");
  const pagina = identitaPagina();
  const vecchia = paginaVecchia(sistema);
  const proprie = aziende.filter((a) => !a.implicita);
  const etichettaAzienda =
    proprie.length === 0
      ? null
      : proprie.length <= 2
        ? proprie.map((a) => a.nome).join(" · ")
        : t("welcome.barraNAziende", { n: proprie.length });

  const esci = () => {
    void api.logout().catch(() => {});
    clearAuth();
  };

  const voce: React.CSSProperties = {
    display: "block", width: "100%", textAlign: "left",
    background: "transparent", border: "none",
    color: "var(--brand-text, #e2e8f0)", fontSize: 13,
    padding: "9px 14px", cursor: "pointer", whiteSpace: "nowrap",
  };

  return (
    <div
      style={{
        display: "flex", alignItems: "center", justifyContent: "space-between",
        gap: 12, padding: "0 20px 0 20px", height: 44,
        borderBottom: "1px solid var(--brand-surface-2, #334155)",
        background: "var(--brand-surface, #1e293b)",
        // La barra sta in cima alla finestra, non dentro la colonna centrata
        // dell'elenco: il contenitore ha un padding verticale, quindi si
        // risale di altrettanto invece di cambiare il padding e muovere tutto.
        // Nella console sta in cima a una colonna e non deve muoversi.
        //
        // Il numero viene da `MARGINE_PAGINA_BENVENUTO`, lo stesso che usa il
        // contenitore (28-10-2026): erano due `32` scritti a mano in due file,
        // e cambiarne uno solo spostava la barra senza che niente lo dicesse.
        margin: dove === "console" ? 0 : `-${MARGINE_PAGINA_BENVENUTO}px 0 28px`,
        position: dove === "console" ? "static" : "sticky",
        top: dove === "console" ? undefined : -MARGINE_PAGINA_BENVENUTO,
        // Above the sticky header of the project list (zIndex 10): at 5 the
        // filter fields covered the open user menu (11-12-2026).
        zIndex: 20,
        // Il contenitore e una colonna flex con `align-items: center`: senza
        // `stretch` la barra sarebbe larga quanto il suo contenuto e centrata.
        alignSelf: "stretch", flexShrink: 0, boxSizing: "border-box",
      }}
    >
      <div style={{ display: "flex", alignItems: "center", gap: 10, minWidth: 0 }}>
        {/* Il nome breve del marchio, non «SWS» cablato (28-10-2026). Era il
            quarto punto con la stringa scritta a mano: il piano ne contava
            tre, e questo l'ha trovato chi è passato di qui per altro. */}
        <span style={{ fontWeight: 700, letterSpacing: 1.5, fontSize: 14 }}>{getBrand().shortName}</span>
        {/* Says where you are (07-12-2026): the two apps share this bar. */}
        {dove === "console" && (
          <span style={{ fontSize: 13, color: "var(--brand-text-muted, #94a3b8)", borderLeft: "1px solid var(--brand-surface-2, #334155)", paddingLeft: 10 }}>
            {t("console.titolo")}
          </span>
        )}
      </div>

      <div ref={box} style={{ position: "relative" }}>
        <button
          onClick={() => setAperto((v) => !v)}
          style={{
            display: "flex", alignItems: "center", gap: 8,
            background: "transparent", border: "none", cursor: "pointer",
            color: "var(--brand-text-2, #cbd5e1)", fontSize: 13, padding: "6px 4px",
            maxWidth: "60vw", overflow: "hidden",
          }}
          title={t("welcome.barraMenu")}
          aria-haspopup="menu"
          aria-expanded={aperto}
        >
          <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
            {authUser ?? "—"}
            {etichettaAzienda && (
              <span style={{ color: "var(--brand-text-subtle, #64748b)" }}> · {etichettaAzienda}</span>
            )}
          </span>
          <span style={{ fontSize: 10, color: "var(--brand-text-subtle, #64748b)" }}>▾</span>
        </button>

        {aperto && (
          <div
            role="menu"
            style={{
              position: "absolute", right: 0, top: "100%", marginTop: 4, minWidth: 220,
              background: "var(--brand-surface, #1e293b)",
              border: "1px solid var(--brand-surface-2, #334155)",
              borderRadius: 6, padding: "4px 0", zIndex: 10,
              boxShadow: "0 8px 24px #0008" /* fixed-colour */,
            }}
          >
            {/* Who is in (07-12-2026): the name is cut in the bar when it is long,
                and here it can be read whole. */}
            <div style={{ padding: "8px 14px 6px", fontSize: 12, lineHeight: 1.4 }}>
              <div style={{ color: "var(--brand-text, #e2e8f0)", fontWeight: 600, overflowWrap: "anywhere" }}>
                {authUser ?? "—"}
              </div>
              {etichettaAzienda && (
                <div style={{ color: "var(--brand-text-subtle, #64748b)" }}>{etichettaAzienda}</div>
              )}
            </div>
            <div style={{ height: 1, background: "var(--brand-surface-2, #334155)", margin: "2px 0 4px" }} />
            {/* Solo a chi la console serve davvero: a un utente normale
                l'indirizzo risponderebbe 403, e un comando che non può
                riuscire non si offre.
                **Non basta l'amministratore di piattaforma**: dal 08-10-2026
                nella console entra anche chi amministra un'azienda, e a lui
                il link non compariva — segnalato dal maintainer entrando
                come amministratore di una sola azienda. */}
            {dove === "ide" && (amministratore || amministraUnAzienda) && (
              <button
                role="menuitem"
                style={voce}
                onClick={() => { window.location.href = "/index-console.html"; }}
              >
                {t("welcome.barraConsole")}
              </button>
            )}
            {/* E la via del ritorno, che dalla console non c'era: si entrava
                e l'unico modo di uscirne era riscrivere l'indirizzo. */}
            {dove === "console" && (
              <button
                role="menuitem"
                style={voce}
                onClick={() => { window.location.href = "/index-admin.html"; }}
              >
                {t("welcome.barraIde")}
              </button>
            )}
            {onPairPanel && (
              <button role="menuitem" style={voce} onClick={() => { setAperto(false); onPairPanel(); }}>
                {t("abbinamento.pairMenu")}
              </button>
            )}
            {(onPairPanel || dove === "console" || (dove === "ide" && (amministratore || amministraUnAzienda))) && (
              <div style={{ height: 1, background: "var(--brand-surface-2, #334155)", margin: "4px 0" }} />
            )}
            <button role="menuitem" style={voce} onClick={() => { setAperto(false); onCambiaPassword(); }}>
              {t("welcome.barraCambiaPassword")}
            </button>
            {chiudibile && (
              <button
                role="menuitem"
                style={{ ...voce, color: "var(--brand-danger-soft, #fca5a5)" }}
                onClick={() => { setAperto(false); setChiusura(true); }}
              >
                {t("accesso.chiudiAccount")}
              </button>
            )}
            <div style={{ height: 1, background: "var(--brand-surface-2, #334155)", margin: "4px 0" }} />
            <button role="menuitem" style={{ ...voce, color: "var(--brand-danger-soft, #fca5a5)" }} onClick={esci}>
              {t("welcome.barraEsci")}
            </button>
            <div style={{ height: 1, background: "var(--brand-surface-2, #334155)", margin: "4px 0" }} />
            {/* The third-party notices (17-12-2026): a static file of the SPA,
                public on every installation. Above the signature, which stays
                at the bottom. An absolute path, from the root of the
                server. A new tab: the IDE stays where it is. */}
            <a
              role="menuitem"
              href="/THIRD-PARTY-NOTICES.txt"
              target="_blank"
              rel="noopener noreferrer"
              style={{ ...voce, textDecoration: "none", boxSizing: "border-box" }}
              onClick={() => setAperto(false)}
            >
              {t("welcome.barraLicenze")}
            </a>
            {/* La firma, in fondo e in piccolo: si legge quando la si cerca e
                non disturba quando non serve. L'avviso invece si vede. */}
            <div
              style={{
                padding: "6px 14px 4px", fontSize: 11, lineHeight: 1.5,
                color: vecchia ? "var(--brand-warning-soft, #fbbf24)" : "var(--brand-text-subtle, #64748b)",
              }}
              title={t("welcome.barraBuildTitolo")}
            >
              {vecchia && <div style={{ marginBottom: 3 }}>⚠ {t("welcome.barraPaginaVecchia")}</div>}
              {pagina.versione} · {pagina.git}
              {pagina.costruitoMs !== null && ` · ${new Date(pagina.costruitoMs).toLocaleString()}`}
            </div>
          </div>
        )}
      </div>
      {chiusura && (
        <ChiudiAccount onAnnulla={() => setChiusura(false)} onChiuso={() => { setChiusura(false); clearAuth(); }} />
      )}
    </div>
  );
}
