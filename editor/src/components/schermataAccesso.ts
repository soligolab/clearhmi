// Il telaio delle schermate di accesso (login, cambio password): una pagina
// centrata e una scheda con il modulo. Prima ogni schermata aveva la sua copia
// dei due oggetti di stile (revisione 2026-09-09).

import type React from "react";
import { FONT_IDE } from "@/ui/fontIde";
import { RADIUS, TEXT_SCALE, TOUCH_MIN } from "@/ui/base";

export const paginaCentrata: React.CSSProperties = {
  minHeight: "100vh",
  display: "flex",
  alignItems: "center",
  justifyContent: "center",
  // Il margine laterale, che è ciò che impedisce alla scheda di toccare i
  // bordi su un telefono (28-10-2026). `height` secca diventa `minHeight`:
  // con una scheda più alta della finestra — un modulo con un avviso sopra —
  // `height: 100vh` tagliava invece di far scorrere.
  padding: 16,
  boxSizing: "border-box",
  background: "var(--brand-bg, #0f172a)",
  color: "var(--brand-text, #e2e8f0)",
  fontFamily: FONT_IDE,
};

/** La scheda centrale di accesso, registrazione e simili.
 *
 *  `larghezza` è la **massima**, non quella fissa (28-10-2026): con `width`
 *  secca, più i 36 px di padding per lato, sotto i 400 px di finestra la
 *  scheda sforava e la pagina scorreva in orizzontale. Su un telefono era la
 *  prima cosa che si vedeva del prodotto. */
export function schedaModulo(larghezza: number): React.CSSProperties {
  return {
    background: "var(--brand-surface, #1e293b)",
    border: "1px solid var(--brand-surface-2, #334155)",
    borderRadius: 10,
    padding: "32px 36px",
    width: "100%",
    maxWidth: larghezza,
    boxSizing: "border-box",
    display: "flex",
    flexDirection: "column",
    gap: 14,
    boxShadow: "0 10px 30px rgba(0,0,0,0.4)",
  };
}

// ── I pezzi del modulo (30-10-2026) ─────────────────────────────────────────
//
// Con la registrazione e il PIN le schermate di accesso sono diventate quattro
// (password, PIN, registrazione, codice di conferma): stavano tutte in
// `LoginScreen.tsx` come costanti locali, e la seconda copia sarebbe stata
// l'inizio di quattro stili che divergono.

// The access screens are "direction A" pages (canvas tokens, 10-12-2026): touch
// targets of 44 px and the text scale of ui/base.ts. The field text is 16 px,
// so a phone browser does not zoom in when the field gets the focus.

/** The title of the form card («Crea account», «Accedi con un PIN»). */
export const titoloAccesso: React.CSSProperties = {
  fontSize: TEXT_SCALE.sectionTitle,
  fontWeight: 600,
};

export const etichettaAccesso: React.CSSProperties = {
  fontSize: TEXT_SCALE.detail,
  color: "var(--brand-text-muted, #94a3b8)",
  display: "block",
  marginBottom: 4,
};

export const campoAccesso: React.CSSProperties = {
  width: "100%",
  background: "var(--brand-bg, #0f172a)",
  border: "1px solid var(--brand-surface-2, #334155)",
  borderRadius: RADIUS.field,
  padding: "9px 12px",
  minHeight: TOUCH_MIN,
  color: "var(--brand-text, #e2e8f0)",
  fontSize: TEXT_SCALE.row,
  boxSizing: "border-box",
};

/** Il pulsante principale del modulo; spento mentre si aspetta o si è bloccati. */
export function pulsanteAccesso(spento: boolean): React.CSSProperties {
  return {
    background: spento ? "var(--brand-surface-2, #334155)" : "var(--brand-primary, #c2500f)",
    color: spento ? "var(--brand-text-subtle, #64748b)" : "var(--brand-on-primary, #fff)",
    border: "none",
    borderRadius: RADIUS.button,
    padding: "8px 14px",
    minHeight: TOUCH_MIN,
    cursor: spento ? "default" : "pointer",
    fontSize: TEXT_SCALE.text,
    fontWeight: 600,
  };
}

/** Un collegamento fra le schermate («accedi con un PIN», «crea un account»). */
export const collegamentoAccesso: React.CSSProperties = {
  background: "transparent",
  color: "var(--brand-primary-testo, #60a5fa)",
  border: "none",
  cursor: "pointer",
  fontSize: TEXT_SCALE.text,
  padding: 0,
  minHeight: TOUCH_MIN,
  textAlign: "left",
};

export const erroreAccesso: React.CSSProperties = {
  color: "var(--brand-danger-soft, #fca5a5)",
  fontSize: TEXT_SCALE.detail,
  background: "var(--hmi-danger-bg, #7f1d1d33)",
  padding: "8px 12px",
  borderRadius: RADIUS.box,
};

export const avvisoAccesso: React.CSSProperties = {
  fontSize: TEXT_SCALE.detail,
  color: "var(--brand-text-muted, #94a3b8)",
  background: "var(--brand-bg, #0f172a)",
  border: "1px solid var(--brand-surface-2, #334155)",
  padding: "8px 12px",
  borderRadius: RADIUS.box,
  lineHeight: 1.45,
};

export const casellaAccesso: React.CSSProperties = {
  display: "flex",
  gap: 8,
  alignItems: "flex-start",
  // 13 + 17 (one line) + 13 = about 44 px of touch target. Padding, not
  // `minHeight` with centring: a consent text of 3 lines keeps the box at the top.
  padding: "13px 0",
  fontSize: TEXT_SCALE.detail,
  color: "var(--brand-text-muted, #94a3b8)",
  lineHeight: 1.4,
  cursor: "pointer",
};
