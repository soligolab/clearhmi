/**
 * Le primitive dell'interfaccia, in un posto solo.
 *
 * Inline come nel resto dell'editor (non ci sono fogli di stile per
 * componente), ma estratte qui invece che ripetute: copiare un `padding` in
 * quattro punti è il modo in cui quattro schermate smettono di somigliarsi
 * alla prima modifica.
 *
 * I colori passano **sempre** dai token `--brand-*`, con un valore di ripiego:
 * l'interfaccia eredita il marchio, e un colore scritto a mano qui sarebbe
 * l'unico punto che non cambia col tema.
 *
 * # Da dove viene, e dove va (28-10-2026)
 *
 * Era `console/stile.ts` e serviva la sola console. Il ramo B del piano
 * `docs/archive/2026-10-26-aprire-sws-soligo-net.md` chiedeva un modulo di
 * primitive per le schermate di accesso e scelta progetto, che non usavano
 * **nessuno** dei sistemi esistenti e avevano le loro costanti locali.
 *
 * Scriverne uno nuovo accanto agli altri tre avrebbe fatto quattro sistemi, e
 * un quarto che nessun altro usa è debito, non ordine. Quindi non è nato
 * niente di nuovo: è **salito** quello della console, che era il più piccolo e
 * già tutto sui token. Da tre sistemi si è passati a due.
 *
 * Quello che resta da assorbire è `config/comuni.tsx`, il più grande. Non si
 * fa in un colpo solo e non si fa adesso: si fa quando una scheda di
 * configurazione va toccata per altro, un pezzo per volta.
 */
import type { CSSProperties } from "react";

// ── The tokens of the canvas (10-12-2026) ──────────────────────────────────────
//
// From the board «Token» of the design canvas (plan
// docs/archive/2026-12-06-aspetto-grafico-unificato.md, phase 2b). The radii hold
// everywhere; the touch target and the text scale hold only on the pages of
// direction A (projects, access, console, presentation): the editor and the
// Configuration stay dense (maintainer's decision of the same day).

/** Radius: 4 small fields, 6 buttons, 8 boxes. */
export const RADIUS = { field: 4, button: 6, box: 8 } as const;
/** The smallest target for a finger, in px. Direction A only. */
export const TOUCH_MIN = 44;
/** The text scale of direction A, in px. */
export const TEXT_SCALE = { pageTitle: 28, sectionTitle: 20, row: 16, text: 14, detail: 12, mono: 13 } as const;

// ── The dense areas: editor and Configuration (10-12-2026, phase 2c) ───────────
//
// From the board «Specifiche dell'editor» of the canvas
// https://claude.ai/artifact/QAmbPtRqm7feJhpzDorW4o. The editor keeps the
// font, the colours and the radii of the canvas, not the 44 px and not the
// scale of direction A.

/** Heights of the dense areas, in px. */
export const DENSE_HEIGHT = {
  header: 48, toolbar: 40, button: 36, tableRow: 32, treeItem: 28, statusBar: 24,
} as const;
/** Text of the dense areas, in px: body, secondary, labels and status bar; titles. */
export const DENSE_TEXT = { body: 13, secondary: 12, label: 11, title: 20 } as const;

export const scheda: CSSProperties = {
  background: "var(--brand-surface, #1e293b)",
  border: "1px solid var(--brand-surface-2, #334155)",
  borderRadius: RADIUS.box,
  padding: 14,
};

export const titoletto: CSSProperties = {
  fontSize: TEXT_SCALE.detail,
  color: "var(--brand-text-muted, #94a3b8)",
  display: "block",
  marginBottom: 4,
  textTransform: "uppercase",
  letterSpacing: 0.5,
};

export const campo: CSSProperties = {
  width: "100%",
  background: "var(--brand-bg, #0f172a)",
  border: "1px solid var(--brand-field-border, var(--brand-surface-2, #334155))",
  borderRadius: RADIUS.field,
  padding: "9px 12px",
  minHeight: TOUCH_MIN,
  color: "var(--brand-text, #e2e8f0)",
  fontSize: TEXT_SCALE.text,
  boxSizing: "border-box",
};

export const riga: CSSProperties = { marginBottom: 12 };

export function pulsante(attivo: boolean): CSSProperties {
  return {
    background: attivo ? "var(--brand-primary, #c2500f)" : "var(--brand-surface-2, #334155)",
    color: attivo ? "var(--brand-on-primary, #fff)" : "var(--brand-text-subtle, #64748b)",
    border: "none",
    borderRadius: RADIUS.button,
    padding: "8px 14px",
    minHeight: TOUCH_MIN,
    cursor: attivo ? "pointer" : "default",
    fontSize: TEXT_SCALE.text,
    fontWeight: 600,
    whiteSpace: "nowrap",
  };
}

export const avviso: CSSProperties = {
  fontSize: TEXT_SCALE.detail,
  color: "var(--brand-warning-soft, #fbbf24)",
  background: "var(--hmi-warning-bg, #78350f33)",
  padding: "6px 10px",
  borderRadius: RADIUS.box,
  lineHeight: 1.5,
};

export const errore: CSSProperties = {
  fontSize: TEXT_SCALE.text,
  color: "var(--brand-danger-soft, #fca5a5)",
  background: "var(--hmi-danger-bg, #7f1d1d33)",
  padding: "8px 12px",
  borderRadius: RADIUS.box,
  lineHeight: 1.4,
};

/** Elenco a sinistra, dettaglio a destra. Con poco spazio (07-12-2026) il
 *  dettaglio va sotto l'elenco invece di uscire dallo schermo: `auto-fit` con
 *  `min(100%, …)` non ha bisogno di una media query. */
export const elencoEDettaglio: CSSProperties = {
  display: "grid",
  gridTemplateColumns: "repeat(auto-fit, minmax(min(100%, 300px), 1fr))",
  gap: 16,
  alignItems: "start",
};

export function rigaElenco(scelta: boolean): CSSProperties {
  return {
    display: "grid",
    gridTemplateColumns: "1fr auto auto auto",
    gap: 10,
    alignItems: "center",
    padding: "9px 12px",
    minHeight: TOUCH_MIN,
    boxSizing: "border-box",
    cursor: "pointer",
    fontSize: TEXT_SCALE.text,
    background: scelta ? "var(--brand-surface-2, #334155)" : "transparent",
    borderLeft: `3px solid ${scelta ? "var(--brand-primary, #c2500f)" : "transparent"}`,
  };
}

export function coloreStato(s: string): string {
  if (s === "approvata") return "var(--brand-success-soft, #86efac)";
  if (s === "sospesa") return "var(--brand-danger-soft, #fca5a5)";
  return "var(--brand-warning-soft, #fbbf24)";
}

// ── La porta d'ingresso: accesso, scelta progetto, i loro modali ─────────────
//
// Until 10-12-2026 there were two sizes here: the dense console (7 px fields,
// 13 px buttons) and the entrance, one step larger. On 10-12-2026 the maintainer
// put the console with the pages of direction A: both now have the 44 px target
// and the text scale above. Two groups of pieces stay because their shapes are
// different (the console has `pulsante(attivo)`), not their sizes.
//
// Erano costanti locali di `WelcomeScreen.tsx`, salite qui il 28-10-2026
// insieme alla console: quel file si spezza in cinque, e senza un posto comune
// le stesse quattro costanti sarebbero finite copiate in ognuno.
//

/** Una scheda su cui si clicca: un progetto nell'elenco. */
export const schedaCliccabile: CSSProperties = {
  background: "var(--brand-surface, #1e293b)",
  border: "1px solid var(--brand-surface-2, #334155)",
  borderRadius: RADIUS.box,
  padding: "12px 16px",
  display: "flex",
  alignItems: "center",
  gap: 12,
  cursor: "pointer",
  transition: "border-color 0.15s",
};

/** Il pulsante dell'azione principale: uno per schermata. */
export const pulsantePrimario: CSSProperties = {
  minHeight: TOUCH_MIN,
  padding: "8px 20px",
  background: "var(--brand-primary, #c2500f)",
  color: "var(--brand-on-primary, #fff)",
  border: "none",
  borderRadius: RADIUS.button,
  cursor: "pointer",
  fontSize: TEXT_SCALE.text,
  fontWeight: 600,
};

/** Tutti gli altri: annulla, alternative, azioni secondarie. */
export const pulsanteSecondario: CSSProperties = {
  minHeight: TOUCH_MIN,
  padding: "8px 20px",
  background: "transparent",
  color: "var(--brand-text-muted, #94a3b8)",
  border: "1px solid var(--brand-surface-2, #334155)",
  borderRadius: RADIUS.button,
  cursor: "pointer",
  fontSize: TEXT_SCALE.text,
};

/** Un campo di testo nella taglia della porta d'ingresso. */
export const campoAmpio: CSSProperties = {
  width: "100%",
  minHeight: TOUCH_MIN,
  padding: "8px 12px",
  background: "var(--brand-bg, #0f172a)",
  color: "var(--brand-text, #e2e8f0)",
  border: "1px solid var(--brand-surface-2, #334155)",
  borderRadius: RADIUS.field,
  fontSize: TEXT_SCALE.text,
  boxSizing: "border-box",
};

/** Il margine verticale della pagina di scelta progetto, in px.
 *
 *  Sta qui e non come numero in due file perché **due** file lo usano, e uno
 *  dei due lo usa al contrario: `WelcomeScreen` lo mette come padding del
 *  contenitore, `BarraIdentita` lo risale con un margine negativo per stare in
 *  cima alla finestra. Fino al 28-10-2026 erano due `32` scritti a mano, e
 *  cambiarne uno spostava la barra di sotto o la mandava fuori schermo, senza
 *  che niente lo dicesse. */
export const MARGINE_PAGINA_BENVENUTO = 32;
