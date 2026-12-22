import { CampoPassword } from "@/components/CampoPassword";
import { BrandLogo } from "@/components/BrandLogo";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { api } from "@/api/client";
import {
  campoAccesso,
  erroreAccesso,
  etichettaAccesso,
  paginaCentrata,
  pulsanteAccesso,
  schedaModulo,
} from "@/components/schermataAccesso";
import { TEXT_SCALE } from "@/ui/base";
import { FONT_IDE_MONO } from "@/ui/fontIde";

/**
 * Primo accesso di un'installazione: non c'è ancora nessun utente, quindi non
 * c'è nessuno che possa fare login.
 *
 * **Perché chiede un codice.** Il codice si legge solo nei log del servizio,
 * cioè lo ha chi ha accesso alla macchina. Senza, chiunque trovasse questa
 * pagina su un'installazione appena accesa potrebbe prendersi
 * l'amministratore — è il buco classico degli strumenti appena installati, e
 * la ragione per cui Portainer fa esattamente la stessa cosa. È anche il
 * meccanismo che il pannello userà per il suo primo accesso (decisione CRA 4
 * del 05-10-2026: il codice di abbinamento mostrato sullo schermo).
 */
export function PrimoAmministratoreScreen({ onFatto }: { onFatto: () => void }) {
  const { t } = useTranslation();
  const [codice, setCodice] = useState("");
  const [email, setEmail] = useState("");
  const [nome, setNome] = useState("");
  const [password, setPassword] = useState("");
  const [conferma, setConferma] = useState("");
  const [errore, setErrore] = useState<string | null>(null);
  const [inCorso, setInCorso] = useState(false);

  const passwordCorta = password.length > 0 && password.length < 8;
  const nonCombaciano = conferma.length > 0 && password !== conferma;
  const pronto =
    codice.trim() !== "" &&
    email.includes("@") &&
    password.length >= 8 &&
    password === conferma;

  const invia = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!pronto || inCorso) return;
    setErrore(null);
    setInCorso(true);
    try {
      await api.creaPrimoAmministratore(codice.trim(), email.trim(), nome.trim(), password);
      onFatto();
    } catch (e: unknown) {
      setErrore(e instanceof Error ? e.message : String(e));
    } finally {
      setInCorso(false);
    }
  };

  return (
    <div style={paginaCentrata}>
      <form onSubmit={invia} style={schedaModulo(380)}>
        <div style={{ display: "flex", alignItems: "center", gap: 10, marginBottom: 4 }}>
          {/* Il marchio, non «SWS» cablato (28-10-2026): stesso trattamento della
            schermata d'accesso. */}
          <BrandLogo />
          <span style={{ color: "var(--brand-text-subtle, #64748b)", fontSize: TEXT_SCALE.text }}>
            {t("primoAccesso.titolo")}
          </span>
        </div>

        <p style={{ fontSize: TEXT_SCALE.detail, color: "var(--brand-text-muted, #94a3b8)", margin: 0, lineHeight: 1.5 }}>
          {t("primoAccesso.spiegazione")}
        </p>

        <Campo etichetta={t("primoAccesso.codice")}>
          <input
            value={codice}
            onChange={(e) => setCodice(e.target.value)}
            autoFocus
            spellCheck={false}
            style={{ ...input, fontFamily: FONT_IDE_MONO, letterSpacing: 0.5 }}
          />
        </Campo>

        <Campo etichetta={t("primoAccesso.email")}>
          <input
            type="email"
            value={email}
            onChange={(e) => setEmail(e.target.value)}
            autoComplete="username"
            style={input}
          />
        </Campo>

        <Campo etichetta={t("primoAccesso.nome")}>
          <input value={nome} onChange={(e) => setNome(e.target.value)} style={input} />
        </Campo>

        <Campo etichetta={t("primoAccesso.password")}>
          <CampoPassword
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            autoComplete="new-password"
            style={input}
          />
        </Campo>

        <Campo etichetta={t("primoAccesso.ripetiPassword")}>
          <CampoPassword
            value={conferma}
            onChange={(e) => setConferma(e.target.value)}
            autoComplete="new-password"
            style={input}
          />
        </Campo>

        {(passwordCorta || nonCombaciano || errore) && (
          <div style={{ ...erroreAccesso, lineHeight: 1.4 }}>
            {errore ??
              (passwordCorta
                ? t("primoAccesso.passwordCorta")
                : t("primoAccesso.nonCombaciano"))}
          </div>
        )}

        <button
          type="submit"
          disabled={!pronto || inCorso}
          style={{
            ...pulsanteAccesso(!pronto || inCorso),
            background: !pronto
              ? "var(--brand-surface-2, #334155)"
              : inCorso
                ? "var(--hmi-select-bg, #1e3a8a)"
                : "var(--brand-primary, #c2500f)",
            // In progress the background is the selection tint, close to the
            // page: the ink. The colourful style does not set `--hmi-text`: its
            // background is the fixed dark blue, so the light ink, never the
            // brand's `--brand-on-primary` (dark for ClearHMI, 1.6:1 on it).
            color: !pronto
              ? "var(--brand-text-subtle, #64748b)"
              : inCorso
                ? "var(--hmi-text, #f8fafc)"
                : "var(--brand-on-primary, #fff)",
          }}
        >
          {inCorso ? t("primoAccesso.creazione") : t("primoAccesso.crea")}
        </button>
      </form>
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
