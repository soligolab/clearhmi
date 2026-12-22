// ── Tema chiaro/scuro ──────────────────────────────────────────────────────
//
// SWS usa 10 token semantici come CSS custom properties (--brand-*), introdotti
// dalla feature branding (vedi src/branding) e consumati in tutta la UI via
// `var(--brand-x, #fallback)`. Questo modulo estende quel backbone con un tema
// chiaro/scuro tri-stato.
//
// Principio: **il tema controlla i neutri e i colori di stato; il branding
// controlla l'accento (primary) e logo/favicon/titolo.** Entrambi scrivono le
// stesse CSS custom properties come PROPRIETÀ INLINE su :root (che vincono su
// qualsiasi regola CSS `:root[data-theme=…]`), quindi il tema va applicato con
// lo stesso meccanismo del branding, non con solo CSS.
//
// Eccezione decisa in OPEN_QUESTIONS Q12: un brand può fare override dei
// neutri per variante (`neutrals_dark`/`neutrals_light` in brand.json), campo
// per campo con fallback ai condivisi qui sotto.
//
// applyAppearance() va chiamato nel bootstrap (admin-main.tsx / main.tsx) DOPO
// applyBranding(), così i neutri del tema sovrascrivono quelli del brand mentre
// l'accento del brand resta. Lo stesso script pre-paint negli HTML imposta
// `data-theme` prima del primo paint per evitare il flash.

import { CSS_VARS, getBrand } from "@/branding";
import { COLORI_ATTIVITA, GROUP_COLORS, varAttivita, groupVar } from "@/editor/iconeAttivita";

export type ThemeMode = "light" | "dark" | "system";
export type ResolvedTheme = "light" | "dark";

const STORAGE_KEY = "hmi.theme";

// Nomi delle CSS custom properties introdotte dal tema (oltre ai --brand-*
// neutri/accento già definiti dal branding).
const VAR_TEXT_SUBTLE   = "--brand-text-subtle";
/** T-52: il colore del **tavolo** attorno al foglio, nel canvas dell'editor.
 *
 *  Sta qui e non in `BrandColors` di proposito: non è un colore di marca ma
 *  un'affordance di editing — dice «qui puoi lavorare, ma non è il foglio» —
 *  e un brand che lo ridefinisse potrebbe farlo coincidere col colore pagina,
 *  cancellando l'unica cosa che il token esiste per rendere visibile.
 *
 *  Perché non si riusa un token esistente: `--brand-bg` no, perché il wrapper
 *  del canvas non ha sfondo e il desk diventerebbe indistinguibile dalla
 *  chrome dell'app; `--brand-surface-2` no, perché in chiaro è `#f1f5f9`, cioè
 *  indistinguibile da una pagina bianca. */
const VAR_CANVAS_DESK   = "--brand-canvas-desk";
/** Il filetto che collega i rami nel pannello sinistro (25-09-2026).
 *
 *  Ha una variabile sua e non riusa `--brand-surface-2` perché in chiaro
 *  quel neutro è `#f1f5f9`, quasi bianco: la guida spariva. Qui serve un
 *  tono che si veda su uno sfondo chiaro senza diventare un bordo. */
const VAR_GUIDA_ALBERO  = "--brand-guida";
const VAR_DANGER        = "--brand-danger";
const VAR_DANGER_SOFT   = "--brand-danger-soft";
const VAR_DANGER_BG     = "--brand-danger-bg";
const VAR_SUCCESS       = "--brand-success";
const VAR_SUCCESS_SOFT  = "--brand-success-soft";
const VAR_SUCCESS_BG    = "--brand-success-bg";
const VAR_WARNING       = "--brand-warning";
const VAR_WARNING_SOFT  = "--brand-warning-soft";
const VAR_WARNING_BG    = "--brand-warning-bg";
// Colori di primo piano (testo/icone) leggibili sopra i fill accento/stato,
// calcolati per max-contrasto in applyAppearance().
const VAR_ON_PRIMARY    = "--brand-on-primary";
/** Il colore primario **usato come testo** su una superficie (28-10-2026). Vedi
 *  `testoLeggibile`. */
const VAR_PRIMARY_TESTO = "--brand-primary-testo";
/** L'ombra di una card sullo sfondo (29-10-2026, piano
 *  `docs/archive/2026-10-29-card-delle-sorgenti.md`). Nel tema chiaro una card
 *  bianca su `#f8fafc` non si distingueva: fondo e bordo facevano 1,05 contro
 *  lo sfondo, cioè lo stesso colore. Il bordo passa a `--brand-border`, e
 *  questa dà il resto. Un token e non un valore scritto nelle card, perché
 *  l'ombra giusta è diversa nei due temi. */
const VAR_OMBRA_CARD    = "--brand-ombra-card";
/** The shadow of what floats over the content: a menu, a pop-up, the panel that
 *  opens from the activity bar (10-12-2026). The canvas says «no shadow: the
 *  levels are separated by the line», and the maintainer kept the shadow only
 *  on the levels that float: a card lies on the page, a menu does not. */
const VAR_OMBRA_LIVELLO = "--brand-ombra-livello";
/** The outline of a field (10-12-2026, phase 2c). In the light theme the line
 *  `#cbd5e1` is 1.5:1 on white, and WCAG 1.4.11 asks 3:1 for the outline of a
 *  control: `#8592a6` is 3.15:1 on white and 3.01:1 on `#f8fafc`. Only fields
 *  take it; cards and lines keep `--brand-border`. */
const VAR_FIELD_BORDER  = "--brand-field-border";
/** The field outline of the light theme: 3:1 on white and on `#f8fafc`. */
export const LIGHT_FIELD_BORDER = "#8592a6";
const VAR_ON_DANGER     = "--brand-on-danger";
const VAR_ON_SUCCESS    = "--brand-on-success";
const VAR_ON_WARNING    = "--brand-on-warning";

// I 7 neutri gestiti dal tema (l'accento primary/hover/on resta al branding).
interface Neutrals {
  bg: string;
  surface: string;
  surface2: string;
  border: string;
  text: string;
  text2: string;
  textMuted: string;
  textSubtle: string;
}

// Token di stato (allarmi, quality, feedback). *-soft = tinta per testo/hover,
// *-bg = sfondo tenue del badge/pannello.
interface StatusColors {
  danger: string;      dangerSoft: string;  dangerBg: string;
  success: string;     successSoft: string; successBg: string;
  warning: string;     warningSoft: string; warningBg: string;
}

// text-muted/text-subtle affinati per raggiungere WCAG AA (contrasto verificato
// su bg/surface/surface-2 in entrambi i temi).
//
// **Riverificato il 2026-09-06, misurando**: `textSubtle` non ci arrivava.
// Valeva `#8b9bb5` in scuro (3,68 su `surface2`) e `#6b7890` in chiaro (4,26 su
// `bg`, 4,07 su `surface2`) — sotto la soglia 4,5 di AA per il testo normale,
// mentre il commento qui sopra dichiarava il contrario. Ora `#9fb0c7` e
// `#5b6779`: il minimo sulle tre superfici passa da 3,68 a **4,69** in scuro e
// da 4,07 a **5,24** in chiaro. `textMuted` e `text2` erano già a posto
// (5,5 e 4,82 i minimi), e non si toccano.
//
// The neutrals of the design canvas (dark surface #1b2639, line
// #334155; light background #f5f7fa, line #d8dee8) were tried on 10-12-2026
// and not kept: the maintainer preferred these, side by side on the projects
// page. The font, the primary colour and the sizes of the canvas were kept.
const DARK_NEUTRALS: Neutrals = {
  bg: "#0f172a", surface: "#1e293b", surface2: "#334155", border: "#475569",
  text: "#e2e8f0", text2: "#cbd5e1", textMuted: "#a3b2c9", textSubtle: "#9fb0c7",
};

const LIGHT_NEUTRALS: Neutrals = {
  bg: "#f8fafc", surface: "#ffffff", surface2: "#f1f5f9", border: "#cbd5e1",
  text: "#0f172a", text2: "#334155", textMuted: "#576475", textSubtle: "#5b6779",
};

// Il tavolo del canvas (T-52). Fuori da `Neutrals` perché non lo si può
// sovrascrivere per brand: vedi il commento su `VAR_CANVAS_DESK`.
//
// In scuro è **più scuro** dello sfondo app (`#0f172a`), così il foglio
// galleggia sopra al tavolo invece di annegarci; in chiaro è un grigio da
// tavolo, distinguibile dal `#f8fafc` dell'app e da una pagina bianca.
const DARK_DESK  = "#0a0f1a";
const LIGHT_DESK = "#e2e8f0";

// La guida dell'albero: in scuro basta il grigio delle superfici, in chiaro
// serve scendere di parecchio — il maintainer, guardandola: «nel tema chiaro
// il filo fallo più scuro perché ora si vede pochissimo».
const DARK_GUIDA  = "#334155";
const LIGHT_GUIDA = "#94a3b8";

const DARK_STATUS: StatusColors = {
  danger: "#ef4444",  dangerSoft: "#fca5a5",  dangerBg: "#7f1d1d",
  // successSoft schiarito da #4ade80: su successBg dava 4,09, sotto AA.
  success: "#22c55e", successSoft: "#86efac", successBg: "#166534",
  warning: "#f59e0b", warningSoft: "#facc15", warningBg: "#78350f",
};

// In light le tinte base di success/warning sono scurite quanto basta perché
// restino leggibili anche usate come TESTO su superficie chiara (≥4.5:1).
const LIGHT_STATUS: StatusColors = {
  danger: "#dc2626",  dangerSoft: "#b91c1c",  dangerBg: "#fee2e2",
  success: "#15803d", successSoft: "#166534", successBg: "#dcfce7",
  warning: "#b45309", warningSoft: "#92400e", warningBg: "#fef3c7",
};

// ── Foreground leggibile su uno sfondo arbitrario ────────────────────────────
const DARK_INK  = "#0f172a";
const LIGHT_INK = "#f8fafc";

function relLuminance(hex: string): number {
  const h = hex.replace("#", "");
  const c = [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16) / 255);
  const f = (v: number) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
  const [r, g, b] = c.map(f);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
function contrast(a: string, b: string): number {
  const la = relLuminance(a), lb = relLuminance(b);
  const hi = Math.max(la, lb), lo = Math.min(la, lb);
  return (hi + 0.05) / (lo + 0.05);
}
/** Testo (scuro o chiaro) col contrasto maggiore sopra `bg`. */
export function readableOn(bg: string): string {
  return contrast(LIGHT_INK, bg) >= contrast(DARK_INK, bg) ? LIGHT_INK : DARK_INK;
}

/** Mescola due colori `#rrggbb`: `t = 0` è `a`, `t = 1` è `b`. */
function mescola(a: string, b: string, t: number): string {
  const ca = [0, 2, 4].map((i) => parseInt(a.replace("#", "").slice(i, i + 2), 16));
  const cb = [0, 2, 4].map((i) => parseInt(b.replace("#", "").slice(i, i + 2), 16));
  return "#" + ca.map((v, i) => Math.round(v + (cb[i] - v) * t).toString(16).padStart(2, "0")).join("");
}

/** Il colore `colore` spostato **quanto basta** perché si legga come TESTO
 *  sopra ognuno degli `sfondi` (≥4,5:1, WCAG AA), andando verso `inchiostro`.
 *
 *  Nasce il 28-10-2026 dalla prima misura del contrasto sulla scelta del
 *  progetto: il collegamento «Installa il runtime su un dispositivo» era il
 *  colore primario del marchio usato come testo, e sul fondo chiaro dava 3,5:1.
 *  **Non dipende dal marchio**: il blu SWS `#3b82f6` fa 3,58, l'arancione
 *  Pixsys 3,54. Un colore pensato per riempire un pulsante non è un colore per
 *  scrivere, e nessun marchio lo sceglie pensando a quello.
 *
 *  Si sposta il colore invece di sostituirlo, così il collegamento resta
 *  riconoscibilmente «del marchio»: solo più scuro in tema chiaro, più chiaro
 *  in quello scuro. Se il marchio è già leggibile, esce identico. È lo stesso
 *  principio di `--brand-on-primary`, che ignora `brand.onPrimary` perché per
 *  alcuni marchi fallirebbe. */
export function testoLeggibile(colore: string, sfondi: string[], inchiostro: string): string {
  if (!/^#[0-9a-fA-F]{6}$/.test(colore)) return colore;
  for (let passo = 0; passo <= 20; passo++) {
    const c = mescola(colore, inchiostro, passo / 20);
    if (sfondi.every((sf) => contrast(c, sf) >= 4.5)) return c;
  }
  return inchiostro;
}

// ── The sober IDE style (14-11-2026, plan docs/archive/2026-11-14-stile-sobrio.md)
//
// A second look for the IDE, chosen by the person like light/dark: three colours
// — background, ink, accent — per variant, and colour only where something
// matters. Panels and borders are shades of the background, secondary text is
// the ink toned down as far as it still reads, the accent marks what is active
// or about to be done. Status colours stay, muted, for alarms and outcomes.

export type IdeStyle = "colorful" | "sober";
export const IDE_STYLES = ["colorful", "sober"] as const;

/** `icons` (14-11-2026, maintainer: «un colore unico da usare per tutte le
 *  linee delle icone»): one colour for every icon stroke — a neutral grey, or a
 *  hint of blue — so the icons stay alike and the style stays sober. */
export interface SoberColors { background: string; ink: string; accent: string; icons: string }
export interface SoberColorSet { dark: SoberColors; light: SoberColors }

/** The colours the maintainer chose on the board (14-11-2026): graphite, warm
 *  grey, steel blue; paper, near-black, a darker blue. */
export const DEFAULT_SOBER: SoberColorSet = {
  dark: { background: "#1c1f24", ink: "#d6d3cd", accent: "#5b9bd5", icons: "#a7a5a1" },
  light: { background: "#f4f3f0", ink: "#2a2d33", accent: "#2b6cb0", icons: "#5b5d61" },
};

const STYLE_KEY = "hmi.ide.style";
const SOBER_KEY = "hmi.ide.soberColors";
const HEX = /^#[0-9a-fA-F]{6}$/;

export function getStoredStyle(): IdeStyle {
  try { if (localStorage.getItem(STYLE_KEY) === "sober") return "sober"; } catch { /* no storage */ }
  return "colorful";
}

/** The saved colours, each one checked: a broken value falls back to its default. */
export function getStoredSoberColors(): SoberColorSet {
  let saved: Partial<Record<"dark" | "light", Partial<SoberColors>>> = {};
  try { saved = JSON.parse(localStorage.getItem(SOBER_KEY) ?? "{}") ?? {}; } catch { /* no storage or bad JSON */ }
  const pick = (v: "dark" | "light"): SoberColors => {
    const c = saved[v] ?? {};
    const d = DEFAULT_SOBER[v];
    const ok = (x: unknown, def: string) => (typeof x === "string" && HEX.test(x) ? x.toLowerCase() : def);
    return {
      background: ok(c.background, d.background), ink: ok(c.ink, d.ink),
      accent: ok(c.accent, d.accent), icons: ok(c.icons, d.icons),
    };
  };
  return { dark: pick("dark"), light: pick("light") };
}

export function storeIdeStyle(style: IdeStyle, colors: SoberColorSet): void {
  try {
    localStorage.setItem(STYLE_KEY, style);
    localStorage.setItem(SOBER_KEY, JSON.stringify(colors));
  } catch { /* no storage: the choice lasts this page */ }
}

/** The ink moved toward the background as far as `t`, but no further than it
 *  keeps `min` contrast on every one of `surfaces`. */
function tonedInk(ink: string, background: string, surfaces: string[], t: number, min: number): string {
  for (let k = t; k > 0; k -= 0.02) {
    const c = mescola(ink, background, k);
    if (surfaces.every((x) => contrast(c, x) >= min)) return c;
  }
  return ink;
}

export interface SoberTheme {
  neutrals: Neutrals;
  status: StatusColors;
  desk: string;
  guide: string;
  primary: string;
  primaryHover: string;
  icons: string;
}

/** Everything the IDE paints, from the three colours of one variant. Pure, so
 *  the contrast tests can run it on any colours. */
export function soberTheme(c: SoberColors, variant: ResolvedTheme): SoberTheme {
  const bg = c.background.toLowerCase();
  const ink = c.ink.toLowerCase();
  const surface = mescola(bg, ink, 0.045);
  const surface2 = mescola(bg, ink, 0.10);
  const surfaces = [bg, surface, surface2];
  const textMuted = tonedInk(ink, bg, surfaces, 0.40, 4.5);
  const neutrals: Neutrals = {
    bg, surface, surface2,
    border: mescola(bg, ink, 0.20),
    text: ink,
    text2: tonedInk(ink, bg, surfaces, 0.16, 7),
    textMuted,
    textSubtle: textMuted,
  };
  const dark = variant === "dark";
  // Muted status hues; the soft one is the text on its own tinted background.
  const hue = dark
    ? { danger: "#e5534b", success: "#5aa66a", warning: "#d4a017" }
    : { danger: "#c93b34", success: "#2f7a3d", warning: "#9a6b00" };
  const tint = (h: string) => mescola(bg, h, 0.16);
  const soft = (h: string) => testoLeggibile(mescola(h, ink, 0.25), [tint(h), surface], dark ? LIGHT_INK : DARK_INK);
  const status: StatusColors = {
    danger: hue.danger, dangerSoft: soft(hue.danger), dangerBg: tint(hue.danger),
    success: hue.success, successSoft: soft(hue.success), successBg: tint(hue.success),
    warning: hue.warning, warningSoft: soft(hue.warning), warningBg: tint(hue.warning),
  };
  return {
    neutrals, status,
    desk: dark ? mescola(bg, "#000000", 0.35) : mescola(bg, ink, 0.14),
    guide: mescola(bg, ink, dark ? 0.22 : 0.40),
    primary: c.accent.toLowerCase(),
    primaryHover: mescola(c.accent.toLowerCase(), dark ? ink : "#000000", 0.15),
    icons: c.icons.toLowerCase(),
  };
}

/** The IDE colours that used to be written by hand (session 2 of the plan,
 *  16-11-2026). Each use reads `var(--hmi-<name>, #the-colour-of-always)`: the
 *  theme sets these variables only in the sober style, so the colourful IDE
 *  falls back to exactly the colours it always had, and the sober one paints
 *  the same places from its three colours. `scripts/check_colori_ide.sh` keeps
 *  new hand-written colours out. */
export const IDE_TOKENS = [
  "select-bg", "select-text", "select-border", "accent", "on-accent",
  "danger-bg", "danger-border", "danger-text",
  "warning-bg", "warning-border", "warning-text",
  "success-bg", "success-border", "success-text",
  "surface", "sunken", "border", "text", "muted",
] as const;
export type IdeToken = (typeof IDE_TOKENS)[number];

/** The values of `IDE_TOKENS` in the sober style. Pure, for the tests. */
export function soberTokens(t: SoberTheme, variant: ResolvedTheme): Record<IdeToken, string> {
  const n = t.neutrals;
  const st = t.status;
  const surfaces = [n.bg, n.surface, n.surface2];
  return {
    "select-bg": mescola(n.bg, t.primary, variant === "dark" ? 0.22 : 0.14),
    "select-text": testoLeggibile(t.primary, surfaces, variant === "light" ? DARK_INK : LIGHT_INK),
    "select-border": t.primary,
    "accent": t.primary,
    "on-accent": readableOn(t.primary),
    "danger-bg": st.dangerBg, "danger-border": st.danger, "danger-text": st.dangerSoft,
    "warning-bg": st.warningBg, "warning-border": st.warning, "warning-text": st.warningSoft,
    "success-bg": st.successBg, "success-border": st.success, "success-text": st.successSoft,
    "surface": n.surface,
    "sunken": variant === "dark" ? mescola(n.bg, "#000000", 0.2) : mescola(n.bg, n.text, 0.03),
    "border": n.border,
    "text": n.text,
    "muted": n.textMuted,
  };
}

/** The values of `IDE_TOKENS` in the colourful style with the light theme
 *  (27-11-2026). The hand-written fallbacks of `var(--hmi-<name>, #…)` are the
 *  dark colours of always, so the colourful light IDE painted dark strips: the
 *  blue notice of the Tags tab, the generator row, the Deploy button. Now the
 *  colourful light theme sets the tokens from its own neutrals and states; the
 *  colourful dark theme still removes them and keeps the fallbacks. */
export function colorfulLightTokens(primary: string): Record<IdeToken, string> {
  const n = LIGHT_NEUTRALS;
  const st = LIGHT_STATUS;
  return {
    "select-bg": "#dbeafe", "select-text": "#1e3a8a", "select-border": "#93c5fd",
    "accent": primary, "on-accent": readableOn(primary),
    "danger-bg": st.dangerBg, "danger-border": st.danger, "danger-text": st.dangerSoft,
    "warning-bg": st.warningBg, "warning-border": st.warning, "warning-text": st.warningSoft,
    "success-bg": st.successBg, "success-border": st.success, "success-text": st.successSoft,
    "surface": n.surface,
    "sunken": n.surface2,
    "border": n.border,
    "text": n.text,
    "muted": n.textMuted,
  };
}

/** The contrasts the IDE preferences show next to the pickers. */
export function soberContrasts(c: SoberColors, variant: ResolvedTheme) {
  const t = soberTheme(c, variant);
  const n = t.neutrals;
  return {
    text: contrast(n.text, n.bg),
    muted: Math.min(contrast(n.textMuted, n.surface), contrast(n.textMuted, n.surface2)),
    accent: Math.min(contrast(t.primary, n.bg), contrast(t.primary, n.surface)),
    onAccent: contrast(readableOn(t.primary), t.primary),
    icons: Math.min(contrast(t.icons, n.bg), contrast(t.icons, n.surface), contrast(t.icons, n.surface2)),
  };
}

let mql: MediaQueryList | null = null;
function systemPrefersDark(): boolean {
  if (typeof window === "undefined" || !window.matchMedia) return true;
  if (!mql) mql = window.matchMedia("(prefers-color-scheme: dark)");
  return mql.matches;
}

/** Modalità persistita. Senza una scelta salvata vale il tema del marchio
 *  (`default_theme`, 20-12-2026: ClearHMI parte scuro), altrimenti "system". */
export function getStoredMode(): ThemeMode {
  try {
    const v = localStorage.getItem(STORAGE_KEY);
    if (v === "light" || v === "dark" || v === "system") return v;
  } catch { /* ignore */ }
  return getBrand().defaultTheme ?? "system";
}

function storeMode(mode: ThemeMode): void {
  try { localStorage.setItem(STORAGE_KEY, mode); } catch { /* ignore */ }
}

/** Risolve "system" in "light"/"dark" secondo la preferenza OS. */
export function resolveMode(mode: ThemeMode): ResolvedTheme {
  if (mode === "light" || mode === "dark") return mode;
  return systemPrefersDark() ? "dark" : "light";
}

/**
 * Sceglie lo sfondo pagina giusto per il tema attivo. `backgroundDark` è
 * opzionale: se non impostato si ricade su `background`, così una pagina
 * salvata prima dell'introduzione di questo campo resta identica in
 * entrambi i temi invece di sparire in un colore non scelto da nessuno.
 */
export function resolvePageBackground(
  background: string | undefined,
  backgroundDark: string | undefined,
  mode: ThemeMode,
): string | undefined {
  return resolveMode(mode) === "dark" ? (backgroundDark || background) : background;
}

/** Lo sfondo di una pagina **dal vivo** (11-10-2026): il colore della
 *  variabile `background_tag`, se ne ha uno valido; altrimenti quello fisso
 *  del tema. Una variabile assente o con un valore che non è un colore non
 *  lascia la pagina senza sfondo. */
export function sfondoPagina(
  page: { background?: string; background_dark?: string; background_tag?: string } | undefined,
  mode: ThemeMode,
  tagValues: Record<string, { value?: unknown } | undefined>,
): string | undefined {
  const tag = page?.background_tag?.trim();
  if (tag) {
    const v = tagValues[tag]?.value;
    if (typeof v === "string" && /^#([0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.test(v.trim())) return v.trim();
  }
  return resolvePageBackground(page?.background, page?.background_dark, mode);
}

/** Luminanza relativa (WCAG) di un colore `#rgb`/`#rrggbb`, o `null` se non
 *  interpretabile — un colore che non si sa leggere non si può giudicare. */
export function relativeLuminance(hex: string): number | null {
  const m = /^#?([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return null;
  let h = m[1];
  if (h.length === 3) h = h[0] + h[0] + h[1] + h[1] + h[2] + h[2];
  const ch = [0, 2, 4].map((i) => {
    const v = parseInt(h.slice(i, i + 2), 16) / 255;
    return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * ch[0] + 0.7152 * ch[1] + 0.0722 * ch[2];
}

/** Colore del testo predefinito degli oggetti di un sinottico, ricavato dallo
 *  SFONDO DELLA PAGINA e non dal tema dell'app (Q18, deciso 2026-08-25).
 *
 *  Il difetto che chiude: un oggetto senza `color` esplicito usava il token
 *  `--brand-text`, che segue il tema chiaro/scuro dell'applicazione, mentre lo
 *  sfondo della pagina lo sceglie il progettista. Con tema chiaro e pagina
 *  scura il testo era scuro su scuro — invisibile, e non per una svista del
 *  progettista ma per una combinazione che nessuno aveva messo alla prova.
 *
 *  Un sinottico è un disegno, non l'interfaccia di un sistema: i suoi colori
 *  devono seguire il foglio su cui è disegnato. Il tema dell'app resta per la
 *  chrome di IDE e viewer.
 *
 *  Sfondo assente o non interpretabile (un gradiente, un `var(...)`) → si
 *  ricade sul token di tema, cioè sul comportamento di prima: senza sapere
 *  cosa c'è sotto, indovinare sarebbe peggio.
 *
 *  Soglia a 0.5: sopra è chiaro, e per la luminanza relativa WCAG è il punto
 *  in cui il contrasto verso il bianco e verso il nero si equivale. */
/** The page background is dark, or it is not known: the same limit of 0.5 as
 *  `defaultObjectTextColor`. It chooses the «auto» colours of the gauge
 *  styles (`canvas/pageTone.ts`). */
export function isDarkPage(pageBackground: string | undefined): boolean {
  const lum = pageBackground ? relativeLuminance(pageBackground) : null;
  return lum === null || lum <= 0.5;
}

export function defaultObjectTextColor(pageBackground: string | undefined): string {
  const lum = pageBackground ? relativeLuminance(pageBackground) : null;
  if (lum === null) return "var(--brand-text, #e2e8f0)";
  return lum > 0.5 ? "#0f172a" : "#e2e8f0";
}

/** Il tono **sottile** che segue lo sfondo della pagina: il grigio di una
 *  tubazione senza colore, di un bordo di griglia. Stessa soglia e stesso
 *  ripiego del testo; i due valori stanno anche in
 *  `tests/fixtures/colori-predefiniti.json` (`auto.sottile`), che il pannello
 *  LVGL legge per fare lo stesso. */
export function defaultObjectSubtleColor(pageBackground: string | undefined): string {
  const lum = pageBackground ? relativeLuminance(pageBackground) : null;
  if (lum === null) return "var(--brand-text-subtle, #64748b)";
  return lum > 0.5 ? "#475569" : "#64748b";
}

/** N2 of the project object style: the text inside an object follows the
 *  background **of the object**, not a fixed light ink. A table, a chart, a
 *  KPI tile with a light background on a light page wrote light on light.
 *
 *  `background` is the object's own surface (its `bg_color`, `fill`…). When it
 *  is absent, transparent or not a flat colour, the page decides, as for
 *  `defaultObjectTextColor`; when the page is not known either, the dark tone
 *  of today. Renderers read `darkPage` from the `DarkPage` context. The two tones are `auto.testo` of
 *  `tests/fixtures/colori-predefiniti.json`; `objectTextColorRgb` in
 *  `lvgl_render.rs` is the twin. */
export function objectTextColor(background: string | undefined, darkPage: boolean): string {
  return surfaceIsLight(background, darkPage) ? "#0f172a" : "#e2e8f0";
}

/** The secondary text inside an object (headers, axis labels, units): the
 *  same rule as `objectTextColor`, tones `auto.secondario` of the fixture. */
export function objectSecondaryTextColor(background: string | undefined, darkPage: boolean): string {
  return surfaceIsLight(background, darkPage) ? "#475569" : "#94a3b8";
}

/** The surface under the text is light: the object's own colour if it reads,
 *  else the page tone (`DarkPage` of `canvas/pageTone.ts`: true when the page
 *  is dark or not known, so unknown on both = dark, today's look). */
export function surfaceIsLight(background: string | undefined, darkPage: boolean): boolean {
  const own = background ? relativeLuminance(background) : null;
  return own !== null ? own > 0.5 : !darkPage;
}

/**
 * Applica il tema alla pagina: scrive i token neutri + stato come proprietà
 * inline su :root (l'accento resta quello del brand), imposta data-theme,
 * color-scheme e il meta theme-color, e persiste la preferenza.
 */
/** L'ultimo tema **applicato** in questo documento.
 *
 *  Serve a spezzare il rimbalzo fra finestre: `applyAppearance` persiste in
 *  `localStorage`, e la finestra che riceve un evento `storage` e riapplica
 *  finirebbe per riscrivere lo stesso valore, generando un evento nell'altra
 *  finestra, che riapplica, e così via. Con questo, il secondo passaggio è un
 *  no-op e il giro si ferma dopo un salto. */
let modoApplicato: ThemeMode | null = null;

export function applyAppearance(mode: ThemeMode): ResolvedTheme {
  const resolved = resolveMode(mode);
  // Q12: un brand può fare override dei neutri per variante (brand.json →
  // neutrals_dark/neutrals_light), campo per campo con fallback ai condivisi.
  // I condivisi sono verificati WCAG AA; chi definisce un override risponde
  // del proprio contrasto.
  const brand = getBrand();
  const override = resolved === "light" ? brand.neutralsLight : brand.neutralsDark;
  // The sober style replaces the brand's colours too: it is the person's choice.
  const sober = getStoredStyle() === "sober"
    ? soberTheme(getStoredSoberColors()[resolved], resolved) : null;
  const neutrals: Neutrals = sober?.neutrals ?? {
    ...(resolved === "light" ? LIGHT_NEUTRALS : DARK_NEUTRALS),
    ...override,
  };
  const status   = sober?.status ?? (resolved === "light" ? LIGHT_STATUS : DARK_STATUS);
  const primary  = sober?.primary ?? brand.colors.primary;
  const root = document.documentElement;
  const s = root.style;

  // Neutri (riusa i nomi var del branding per i 7 che coincidono).
  s.setProperty(CSS_VARS.bg,        neutrals.bg);
  s.setProperty(CSS_VARS.surface,   neutrals.surface);
  s.setProperty(CSS_VARS.surface2,  neutrals.surface2);
  s.setProperty(CSS_VARS.border,    neutrals.border);
  s.setProperty(CSS_VARS.text,      neutrals.text);
  s.setProperty(CSS_VARS.text2,     neutrals.text2);
  s.setProperty(CSS_VARS.textMuted, neutrals.textMuted);
  s.setProperty(VAR_TEXT_SUBTLE,    neutrals.textSubtle);
  s.setProperty(VAR_CANVAS_DESK,    sober?.desk ?? (resolved === "light" ? LIGHT_DESK : DARK_DESK));
  s.setProperty(VAR_GUIDA_ALBERO,   sober?.guide ?? (resolved === "light" ? LIGHT_GUIDA : DARK_GUIDA));
  // A card lies on the page: the line separates it (the canvas, 10-12-2026).
  s.setProperty(VAR_OMBRA_CARD, "none");
  // A brand or the sober style that changes the line keeps its own line.
  s.setProperty(VAR_FIELD_BORDER, resolved === "light" && !sober && !override?.border
    ? LIGHT_FIELD_BORDER : neutrals.border);
  s.setProperty(VAR_OMBRA_LIVELLO, resolved === "light"
    ? "0 8px 24px rgba(15,23,42,.18)"
    : "0 8px 24px rgba(0,0,0,.45)");

  // Le barre di attività della disposizione «Stile VS Code» (31-10-2026): un
  // colore per voce, nella variante del tema. Il fondo serve alle icone che
  // hanno pieni «bucati» (i cursori di `tipo`).
  // In the sober style every item is the muted ink and only the active one
  // takes the accent; the tool group headers lose their colours the same way.
  for (const [voce, [scuro, chiaro]] of Object.entries(COLORI_ATTIVITA)) {
    s.setProperty(varAttivita(voce), sober ? sober.icons : resolved === "light" ? chiaro : scuro);
  }
  s.setProperty("--hmi-att-fondo", neutrals.bg);
  for (const [group, [dark, light]] of Object.entries(GROUP_COLORS)) {
    s.setProperty(groupVar(group), sober ? neutrals.textMuted : resolved === "light" ? light : dark);
  }
  const tokens = sober ? soberTokens(sober, resolved)
    : resolved === "light" ? colorfulLightTokens(primary) : null;
  for (const name of IDE_TOKENS) {
    if (tokens) s.setProperty(`--hmi-${name}`, tokens[name]);
    else s.removeProperty(`--hmi-${name}`);
  }
  if (sober) {
    s.setProperty("--hmi-att-attiva", primary);
    s.setProperty("--hmi-icone", sober.icons);
  } else {
    s.removeProperty("--hmi-att-attiva");
    s.removeProperty("--hmi-icone");
  }

  // Stato.
  s.setProperty(VAR_DANGER,       status.danger);
  s.setProperty(VAR_DANGER_SOFT,  status.dangerSoft);
  s.setProperty(VAR_DANGER_BG,    status.dangerBg);
  s.setProperty(VAR_SUCCESS,      status.success);
  s.setProperty(VAR_SUCCESS_SOFT, status.successSoft);
  s.setProperty(VAR_SUCCESS_BG,   status.successBg);
  s.setProperty(VAR_WARNING,      status.warning);
  s.setProperty(VAR_WARNING_SOFT, status.warningSoft);
  s.setProperty(VAR_WARNING_BG,   status.warningBg);

  // L'accento resta quello del brand: se non ancora impostato (chiamata prima
  // di applyBranding), riempi coi default del brand corrente.
  s.setProperty(CSS_VARS.primary,      primary);
  s.setProperty(CSS_VARS.primaryHover, sober?.primaryHover ?? brand.colors.primaryHover);

  // Foreground leggibile sopra i fill accento/stato: calcolato per max-contrasto
  // (ignora brand.onPrimary, che per alcuni brand — es. ACME verde — fallirebbe).
  s.setProperty(VAR_ON_PRIMARY, readableOn(primary));
  // Il primario come testo: deve leggersi sopra lo sfondo e su tutte e due le
  // superfici, perché un collegamento può stare su ognuna delle tre.
  s.setProperty(VAR_PRIMARY_TESTO, testoLeggibile(
    primary,
    [neutrals.bg, neutrals.surface, neutrals.surface2],
    resolved === "light" ? DARK_INK : LIGHT_INK,
  ));
  s.setProperty(VAR_ON_DANGER,  readableOn(status.danger));
  s.setProperty(VAR_ON_SUCCESS, readableOn(status.success));
  s.setProperty(VAR_ON_WARNING, readableOn(status.warning));

  root.setAttribute("data-theme", resolved);
  root.setAttribute("data-stile", sober ? "sober" : "colorful");
  s.setProperty("color-scheme", resolved);

  const meta = document.querySelector<HTMLMetaElement>('meta[name="theme-color"]');
  if (meta) meta.content = neutrals.bg;

  storeMode(mode);
  modoApplicato = mode;
  return resolved;
}

/**
 * Riapplica automaticamente il tema quando cambia la preferenza OS, ma solo se
 * la modalità corrente è "system". `getMode` legge la modalità attuale (dallo
 * store) al momento del cambio.
 */
export function initThemeSystemListener(getMode: () => ThemeMode): void {
  if (typeof window === "undefined" || !window.matchMedia) return;
  if (!mql) mql = window.matchMedia("(prefers-color-scheme: dark)");
  mql.addEventListener("change", () => {
    if (getMode() === "system") applyAppearance("system");
  });
}

/** Segue il tema scelto in **un'altra finestra** della stessa applicazione.
 *
 *  Le finestre staccate — il log e l'assistente — sono documenti a sé: montano,
 *  applicano il tema una volta e poi non ne sanno più niente. Cambiando tema
 *  dalla finestra principale restavano com'erano, segnalato dal maintainer il
 *  2026-09-06, e l'unico modo di allinearle era chiuderle e riaprirle.
 *
 *  L'evento `storage` è fatto per questo: il browser lo consegna a **tutti** i
 *  documenti della stessa origine **tranne** quello che ha scritto, quindi non
 *  serve nessun canale nostro e non c'è il rischio di rincorrersi fra finestre.
 *
 *  Vale anche al contrario: se si aggiungesse un selettore del tema nella
 *  finestra del log, la principale lo seguirebbe. */
export function initThemeStorageListener(
  onChange?: (mode: ThemeMode) => void,
  /** The style or its colours changed in another window: whoever keeps a copy
   *  (the store, read by `<Icona>` and by the preferences) reads them again. */
  onStyleChange?: (style: IdeStyle, colors: SoberColorSet) => void,
): () => void {
  if (typeof window === "undefined") return () => {};
  const handler = (e: StorageEvent) => {
    // The sober style and its colours: reapply with the mode this window has.
    // `applyAppearance` never writes these keys, so nothing bounces back.
    if (e.key === STYLE_KEY || e.key === SOBER_KEY) {
      if (modoApplicato) applyAppearance(modoApplicato);
      // The variables alone are half of the style: the icons are chosen in
      // React from the store, and a stale copy of the colours there would be
      // written back over the new ones at the next change made in this window.
      onStyleChange?.(getStoredStyle(), getStoredSoberColors());
      return;
    }
    if (e.key !== STORAGE_KEY) return;
    const mode = e.newValue === "light" || e.newValue === "dark" || e.newValue === "system"
      ? e.newValue : "system";
    if (mode === modoApplicato) return;   // vedi `modoApplicato`: ferma il rimbalzo
    applyAppearance(mode);
    onChange?.(mode);
  };
  window.addEventListener("storage", handler);
  return () => window.removeEventListener("storage", handler);
}
