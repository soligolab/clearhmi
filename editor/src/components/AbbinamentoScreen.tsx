import { CampoPassword } from "@/components/CampoPassword";
import { BrandLogo } from "@/components/BrandLogo";
import { QrCode } from "@/components/QrCode";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  campoAccesso,
  erroreAccesso,
  etichettaAccesso,
  paginaCentrata,
  pulsanteAccesso,
  schedaModulo,
} from "@/components/schermataAccesso";
import { RADIUS, TEXT_SCALE } from "@/ui/base";
import { useAppStore, type Role } from "@/store";
// Anche dallo schermo remoto (29-10-2026) le chiamate vanno al pannello.
import { percorsoPubblico } from "@/api/prefisso";
import { Icona } from "@/components/Icona";
import { FONT_IDE_MONO } from "@/ui/fontIde";

/**
 * Il pannello è **in attesa di abbinamento** (11-10-2026): non ha nessun
 * utente, e finché qualcuno non crea il suo amministratore non entra nessuno,
 * nemmeno in lettura (decisione CRA 4, piano
 * `docs/archive/2026-10-11-abbinamento-e-primo-accesso.md`).
 *
 * Il codice si mostra grande: è quello da inserire nell'IDE («Connetti») o nel
 * cloud. Chi sta su questa pagina è già nel posto giusto — la pagina locale è
 * il «possesso fisico» che il codice certifica — e può creare l'amministratore
 * da qui, senza ricopiarlo.
 */
export function AbbinamentoScreen({
  codice,
  nome,
  link,
  onFatto,
}: {
  /** `null` away from the device (CRA D16, 18-11-2026): the code is read on its
   *  screen, in the log or from the installer, and typed here. */
  codice: string | null;
  nome: string;
  /** The cloud link the QR carries; absent = code only. */
  link?: string | null;
  onFatto: () => void;
}) {
  const { t } = useTranslation();
  const setAuth = useAppStore((s) => s.setAuth);
  const [username, setUsername] = useState("admin");
  const [typedCode, setTypedCode] = useState("");
  const code = codice ?? typedCode.trim();
  const [password, setPassword] = useState("");
  const [conferma, setConferma] = useState("");
  const [errore, setErrore] = useState<string | null>(null);
  const [inCorso, setInCorso] = useState(false);

  const passwordCorta = password.length > 0 && password.length < 8;
  const nonCombaciano = conferma.length > 0 && password !== conferma;
  const pronto = code !== "" && username.trim() !== "" && password.length >= 8 && password === conferma;

  const invia = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!pronto || inCorso) return;
    setErrore(null);
    setInCorso(true);
    try {
      const r = await fetch(percorsoPubblico("/api/abbinamento/rivendica"), {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ codice: code, username: username.trim(), password }),
      });
      const corpo = await r.json().catch(() => ({}));
      if (!r.ok) throw new Error(corpo.detail ?? `${r.status}`);
      if (corpo.token) {
        setAuth(corpo.token, corpo.username, corpo.role as Role, !!corpo.must_change_password, corpo.expires_at_ms);
      }
      onFatto();
    } catch (e: unknown) {
      setErrore(e instanceof Error ? e.message : String(e));
    } finally {
      setInCorso(false);
    }
  };

  return (
    <div style={paginaCentrata}>
      <form onSubmit={invia} style={schedaModulo(420)}>
        <div style={{ display: "flex", alignItems: "center", gap: 10, marginBottom: 4 }}>
          {/* Il marchio, non «SWS» cablato (28-10-2026): stesso trattamento della
            schermata d'accesso. */}
          <BrandLogo />
          <span style={{ color: "var(--brand-text-subtle, #64748b)", fontSize: TEXT_SCALE.text }}>
            {t("abbinamento.titolo", { nome })}
          </span>
        </div>

        <p style={{ fontSize: TEXT_SCALE.detail, color: "var(--brand-text-muted, #94a3b8)", margin: 0, lineHeight: 1.5 }}>
          {t(codice ? "abbinamento.spiegazione" : "abbinamento.codiceSulloSchermo")}
        </p>

        {codice && <div
          data-testid="codice-abbinamento"
          style={{
            fontFamily: FONT_IDE_MONO,
            // One line (19-11-2026, WP630): at 26 px with a 2 px spacing the code
            // wrapped in the 420 px card. Never wider than the screen either.
            fontSize: "min(24px, 6vw)",
            fontWeight: 700,
            letterSpacing: 1,
            whiteSpace: "nowrap",
            textAlign: "center",
            padding: "14px 8px",
            borderRadius: RADIUS.box,
            background: "var(--brand-bg, #0f172a)",
            border: "1px solid var(--brand-surface-2, #334155)",
            userSelect: "all",
          }}
        >
          {codice}
        </div>}

        {link && (
          // The QR above its explanation, centred and big enough for a phone: next
          // to a long paragraph in a flex row the text squeezed it to a few
          // millimetres (19-11-2026, WP630).
          <div style={{ display: "flex", flexDirection: "column", alignItems: "center", gap: 8 }}>
            <QrCode text={link} size={200} label={t("abbinamento.qrEtichetta")} />
            <p style={{ fontSize: TEXT_SCALE.detail, color: "var(--brand-text-muted, #94a3b8)", margin: 0, lineHeight: 1.5, textAlign: "center" }}>
              {t("abbinamento.qrSpiega")}
            </p>
          </div>
        )}

        {codice && <p style={{ fontSize: TEXT_SCALE.detail, color: "var(--brand-text-muted, #94a3b8)", margin: 0, lineHeight: 1.5 }}>
          {t("abbinamento.oppureQui")}
        </p>}

        {!codice && (
          <Campo etichetta={t("abbinamento.codiceCampo")}>
            <input value={typedCode} onChange={(e) => setTypedCode(e.target.value)} autoComplete="off" autoFocus
              data-testid="codice-abbinamento-scritto" placeholder="XXXX-XXXX-XXXX-XXXX"
              style={{ ...input, fontFamily: FONT_IDE_MONO, letterSpacing: 1 }} />
          </Campo>
        )}

        <Campo etichetta={t("abbinamento.utente")}>
          <input value={username} onChange={(e) => setUsername(e.target.value)} autoComplete="username" style={input} />
        </Campo>
        <Campo etichetta={t("abbinamento.password")}>
          <CampoPassword
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            autoComplete="new-password"
            autoFocus={!!codice}
            style={input}
          />
        </Campo>
        <Campo etichetta={t("abbinamento.ripetiPassword")}>
          <CampoPassword
            value={conferma}
            onChange={(e) => setConferma(e.target.value)}
            autoComplete="new-password"
            style={input}
          />
        </Campo>

        {(passwordCorta || nonCombaciano || errore) && (
          <div style={{ ...erroreAccesso, lineHeight: 1.4 }}>
            {errore ?? (passwordCorta ? t("abbinamento.passwordCorta") : t("abbinamento.nonCombaciano"))}
          </div>
        )}

        <button
          type="submit"
          disabled={!pronto || inCorso}
          style={{
            ...pulsanteAccesso(!pronto),
            cursor: !pronto || inCorso ? "default" : "pointer",
          }}
        >
          {inCorso ? t("abbinamento.creazione") : t("abbinamento.crea")}
        </button>
      </form>
    </div>
  );
}

/** Lo stato chiesto alla pagina stessa: è il pannello che la serve a contare,
 *  non quello a cui l'IDE è eventualmente collegato. */
type Stato = {
  in_attesa: boolean;
  codice: string | null;
  /** Waiting with a code that this page, away from the device, is not shown (CRA D16). */
  code_on_screen?: boolean;
  nome: string;
  cloud?: string | null;
  /** Abbinato al cloud ma senza utenti: aspetta il primo progetto (fetta E). */
  abbinato_cloud_senza_utenti?: boolean;
  /** The pairing QR content (`<cloud>/#pair=<code>`), when there is a cloud. */
  cloud_link?: string | null;
};

/** Da mostrare al posto della pagina: il codice, o «in attesa del primo
 *  progetto». `null` = la pagina normale. */
function daMostrare(s: Stato | null): Stato | null {
  if (!s || !s.in_attesa) return null;
  if (s.codice || s.code_on_screen || s.abbinato_cloud_senza_utenti) return s;
  return null;
}

/** Ogni quanto la pagina col codice richiede lo stato: l'abbinamento può
 *  arrivare da fuori (dal cloud, o da «Connetti» su un altro PC).
 *
 *  Due secondi e non cinque (maintainer, 12-10-2026, al collaudo sul WP630):
 *  questo controllo è anche quello che fa comparire il progetto dopo il primo
 *  deploy, e cinque secondi davanti a un pannello appena installato si vedono
 *  tutti. È una richiesta ogni due secondi contro un server che sta sulla
 *  stessa macchina, e solo finché il pannello non è abbinato — a regime questo
 *  intervallo non esiste. */
export const PASSO_CONTROLLO_MS = 2000;
/** Quanto resta a schermo l'avviso «abbinato» prima di proseguire da solo: un
 *  pannello appeso al muro non deve restare fermo su un pulsante. */
export const AVVISO_MS = 30000;

/**
 * Davanti a tutte le pagine (viewer, IDE, chat, log): se il pannello che le
 * serve è in attesa di abbinamento, mostra il codice al posto di qualunque
 * altra cosa. Un runtime più vecchio non ha la rotta, e allora non si ferma
 * niente.
 *
 * Mentre mostra il codice controlla lo stato ogni pochi secondi: quando il
 * pannello viene abbinato da fuori, al posto del codice compare l'avviso
 * «abbinato» (richiesta del maintainer, 11-10-2026: il codice non deve restare
 * a schermo dopo l'abbinamento), e dopo un po' si prosegue.
 *
 * **L'avviso compare solo se si stava mostrando il codice.** Dalla schermata
 * «in attesa del primo progetto» si passa dritti alla pagina: lì il pannello
 * esce dall'attesa perché è arrivato un deploy, e chi l'ha fatto sa già cos'è
 * successo — un pulsante «Continua» in mezzo è solo un pannello fermo che
 * aspetta un dito (maintainer, 12-10-2026).
 */
export function CancelloAbbinamento({ children }: { children: React.ReactNode }) {
  const [stato, setStato] = useState<Stato | null | "nessuno">(null);
  const [abbinato, setAbbinato] = useState<Stato | null>(null);
  useEffect(() => {
    let vivo = true;
    fetch(percorsoPubblico("/api/abbinamento"))
      .then((r) => (r.ok ? r.json() : null))
      .then((s: Stato | null) => { if (vivo) setStato(daMostrare(s) ?? "nessuno"); })
      .catch(() => { if (vivo) setStato("nessuno"); });
    return () => { vivo = false; };
  }, []);

  const inAttesa = stato !== null && stato !== "nessuno";
  // In un `ref` e non letto dalla chiusura: l'effetto dipende solo da
  // `inAttesa`, quindi `stato` dentro l'intervallo sarebbe quello di quando
  // l'intervallo è nato — e il passaggio «codice → attesa del progetto» non si
  // vedrebbe.
  const mostravaIlCodice = useRef(false);
  mostravaIlCodice.current = stato !== null && stato !== "nessuno" && (!!stato.codice || !!stato.code_on_screen);
  useEffect(() => {
    if (!inAttesa) return;
    const t = setInterval(() => {
      fetch(percorsoPubblico("/api/abbinamento"))
        .then((r) => (r.ok ? r.json() : null))
        .then((s: Stato | null) => {
          if (s && !s.in_attesa) {
            if (mostravaIlCodice.current) setAbbinato(s);
            setStato("nessuno");
          }
          // Abbinato dal cloud mentre si mostrava il codice: niente più codice,
          // ora si aspetta il primo progetto.
          else if (s?.abbinato_cloud_senza_utenti) setStato((prima) => (prima !== "nessuno" && (prima?.codice || prima?.code_on_screen) ? s : prima));
        })
        .catch(() => { /* runtime che riparte: si riprova al giro dopo */ });
    }, PASSO_CONTROLLO_MS);
    return () => clearInterval(t);
  }, [inAttesa]);

  if (stato === null) return null;
  if (abbinato) {
    return <AvvisoAbbinato stato={abbinato} onContinua={() => setAbbinato(null)} />;
  }
  if (stato !== "nessuno" && !stato.codice && !stato.code_on_screen) {
    return <AttesaPrimoProgetto stato={stato} />;
  }
  if (stato !== "nessuno") {
    return <AbbinamentoScreen
        codice={stato.codice}
        nome={stato.nome}
        link={stato.cloud_link}
        onFatto={() => setStato("nessuno")} />;
  }
  return <>{children}</>;
}

/** Abbinato al cloud, ancora senza utenti (fetta E): nessun codice e nessun
 *  modulo — si entra solo dal cloud finché il primo progetto non porta i suoi
 *  utenti. Il controllo ogni 5 s del cancello se ne accorge da solo. */
function AttesaPrimoProgetto({ stato }: { stato: Stato }) {
  const { t } = useTranslation();
  return (
    <div style={paginaCentrata}>
      <div data-testid="attesa-primo-progetto" style={{ ...schedaModulo(440), textAlign: "center" }}>
        <div style={{ fontSize: 34, lineHeight: 1 }}><Icona emoji="☁" /></div>
        <strong style={{ fontSize: TEXT_SCALE.sectionTitle }}>{t("abbinamento.attesaTitolo", { nome: stato.cloud ?? stato.nome })}</strong>
        <p style={{ fontSize: TEXT_SCALE.text, color: "var(--brand-text-muted, #94a3b8)", margin: 0, lineHeight: 1.5 }}>
          {t("abbinamento.attesaSpiegazione")}
        </p>
      </div>
    </div>
  );
}

/** «Pannello abbinato»: al posto del codice, finché qualcuno non tocca
 *  «Continua» o non passano {@link AVVISO_MS}. */
function AvvisoAbbinato({ stato, onContinua }: { stato: Stato; onContinua: () => void }) {
  const { t } = useTranslation();
  useEffect(() => {
    const id = setTimeout(onContinua, AVVISO_MS);
    return () => clearTimeout(id);
  }, [onContinua]);
  return (
    <div style={paginaCentrata}>
      <div data-testid="avviso-abbinato" style={{ ...schedaModulo(420), textAlign: "center" }}>
        <div style={{ fontSize: 40, lineHeight: 1 }}>✓</div>
        <strong style={{ fontSize: TEXT_SCALE.sectionTitle }}>{t("abbinamento.fattoTitolo")}</strong>
        <p style={{ fontSize: TEXT_SCALE.text, color: "var(--brand-text-muted, #94a3b8)", margin: 0, lineHeight: 1.5 }}>
          {stato.cloud ? t("abbinamento.fattoCloud", { nome: stato.cloud }) : t("abbinamento.fattoLocale", { nome: stato.nome })}
        </p>
        <button onClick={onContinua} style={pulsanteAccesso(false)}>{t("abbinamento.continua")}</button>
      </div>
    </div>
  );
}

function Campo({ etichetta, children }: { etichetta: string; children: React.ReactNode }) {
  return (
    <div>
      <label style={etichettaAccesso}>
        {etichetta}
      </label>
      {children}
    </div>
  );
}

const input: React.CSSProperties = campoAccesso;
