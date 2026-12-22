// ── Branding / white-label ────────────────────────────────────────────────
//
// The editor and viewer can be shipped under different company brands. Each
// brand is a folder of static assets under `public/branding/<id>/`
// (logo.svg, favicon.svg, brand.json). The active brand is chosen at runtime
// by `public/branding/active.json` — no rebuild needed to switch, just edit
// that file and reload.
//
// This module runs BEFORE React renders (see admin-main.tsx / main.tsx):
//   const brand = await loadBranding();
//   applyBranding(brand);
//
// `applyBranding` writes the brand palette into CSS custom properties on
// :root (see index.html / index-admin.html for the SWS defaults), sets the
// document title and swaps the favicon. Components read the logo/name via
// `getBrand()`.
//
// Nothing here touches the runtime (Rust) — the brand folder is served as a
// plain static asset out of dist/branding/.
import { percorsoPubblico } from "@/api/prefisso";

export interface BrandColors {
  bg: string;
  surface: string;
  surface2: string;
  border: string;
  text: string;
  text2: string;
  textMuted: string;
  primary: string;
  primaryHover: string;
  onPrimary: string;
  /** Secondo e terzo colore di brand (OPEN_QUESTIONS Q11) — opzionali,
   *  esposti come var(--brand-secondary)/var(--brand-accent) quando definiti.
   *  Nessun componente core li usa: sono a disposizione di temi/brand. */
  secondary?: string;
  accent?: string;
}

/** Override opzionale dei neutri del tema, per-brand e per-variante
 *  (OPEN_QUESTIONS Q12). Ogni campo assente ricade sul neutro condiviso di
 *  theme.ts — un brand può cambiare solo lo sfondo (es. grafite) senza
 *  toccare il resto. Chi definisce un override è responsabile del contrasto:
 *  i condivisi sono verificati WCAG AA, gli override no. */
export interface BrandNeutrals {
  bg?: string;
  surface?: string;
  surface2?: string;
  border?: string;
  text?: string;
  text2?: string;
  textMuted?: string;
  textSubtle?: string;
}

export interface DevicePreset {
  label: string;
  width: number;
  height: number;
  /** Il gruppo in cui la voce compare nel menù dei preset. Nasce il
   *  02-10-2026, quando i modelli Pixsys sono passati da sei a quaranta: in un
   *  elenco piatto non si trovava più niente, e WebPanel e TouchController
   *  sono due linee che il maintainer vuole distinte. Assente = il brand non
   *  raggruppa, e le voci finiscono tutte sotto il suo `shortName`, come
   *  prima. */
  group?: string;
}

export interface DataPathPreset {
  label: string;
  path: string;
}

export interface Brand {
  id: string;
  name: string;
  shortName: string;
  logoUrl: string | null;
  /** Il logo per il tema chiaro (`logo_chiaro` in brand.json, 30-10-2026):
   *  un logo col testo chiaro su fondo bianco non si legge. `null` = il
   *  marchio ne ha uno solo, che vale per tutti e due i temi. */
  logoChiaroUrl: string | null;
  faviconUrl: string | null;
  colors: BrandColors;
  /** Brand-specific device resolution presets (e.g. Pixsys WP-series panels),
   *  offered alongside the generic standard resolutions in the page-size
   *  picker. Empty for brands with no hardware line of their own. */
  devicePresets: DevicePreset[];
  /** Brand-specific default data-directory paths for the container install
   *  flow (e.g. Pixsys Yocto devices only have /data/user/<user> writable).
   *  Empty for brands with no fixed device convention — custom path only. */
  dataPathPresets: DataPathPreset[];
  /** Override per-brand dei neutri del tema (Q12), per variante. `{}` = il
   *  brand usa i neutri condivisi di theme.ts (comportamento storico). */
  neutralsDark: BrandNeutrals;
  neutralsLight: BrandNeutrals;
  /** The theme for a user who has not chosen one yet (`default_theme` in
   *  brand.json, 20-12-2026): ClearHMI starts dark. `null` = follow the
   *  operating system, as before. */
  defaultTheme: "light" | "dark" | null;
}

// Hardcoded ClearHMI palette — used when active.json / brand.json can't be
// loaded so the app never renders unstyled. Keep in sync with the :root
// defaults in index.html / index-admin.html and with
// public/branding/clearhmi/brand.json (the default brand since the ClearHMI
// rename, plan docs/plans/2026-12-20-rinomina-clearhmi.md, decision 5).
export const FALLBACK_BRAND: Brand = {
  id: "clearhmi",
  name: "ClearHMI",
  shortName: "ClearHMI",
  logoUrl: "/branding/clearhmi/logo.svg",
  logoChiaroUrl: "/branding/clearhmi/logo-chiaro.svg",
  faviconUrl: "/branding/clearhmi/favicon.svg",
  colors: {
    bg: "#0f172a",
    surface: "#1e293b",
    surface2: "#334155",
    border: "#475569",
    text: "#e2e8f0",
    text2: "#cbd5e1",
    textMuted: "#94a3b8",
    // The orange of the logo with dark text: 5.0:1 (white made 3.6:1).
    primary: "#EA580C",
    primaryHover: "#F97316",
    onPrimary: "#0f172a",
    secondary: "#D9B200",
    accent: "#7EB5E1",
  },
  devicePresets: [],
  dataPathPresets: [],
  neutralsDark: {},
  neutralsLight: {},
  defaultTheme: "dark",
};

// colors key → CSS custom property name.
export const CSS_VARS: Record<keyof BrandColors, string> = {
  bg: "--brand-bg",
  surface: "--brand-surface",
  surface2: "--brand-surface-2",
  border: "--brand-border",
  text: "--brand-text",
  text2: "--brand-text-2",
  textMuted: "--brand-text-muted",
  primary: "--brand-primary",
  primaryHover: "--brand-primary-hover",
  onPrimary: "--brand-on-primary",
  secondary: "--brand-secondary",
  accent: "--brand-accent",
};

let current: Brand = FALLBACK_BRAND;

/** The active brand (cached after loadBranding). */
export function getBrand(): Brand {
  return current;
}

/**
 * Resolve the active brand from public/branding/active.json → the chosen
 * brand's brand.json. Any failure falls back to SWS so the app still boots.
 */
export async function loadBranding(forzato?: string | null): Promise<Brand> {
  try {
    // no-store: active.json / brand.json are meant to be edited on the deployed
    // tree and picked up on reload, so never serve a cached copy.
    // `forzato` e il marchio dell'AZIENDA di chi e collegato, che il server
    // dice solo dopo l'accesso (`GET /api/identita/marchio`). Prima del login
    // non si sa di chi sara la sessione, quindi vale `active.json`, che e uno
    // per installazione — ed era l'unico fino al 08-10-2026, quando il
    // maintainer entrando come utente di `pixsys` non ha trovato i preset dei
    // dispositivi Pixsys: stanno nel `brand.json` di quel marchio, e quel
    // marchio nessuno lo stava caricando.
    let id: string;
    if (forzato) {
      id = forzato;
    } else {
      // Sullo schermo di un pannello aperto dal cloud il marchio è quello
      // del pannello (29-10-2026): `percorsoPubblico` mette il prefisso.
      const active = await fetch(percorsoPubblico("/branding/active.json"), { cache: "no-store" }).then((r) => {
        if (!r.ok) throw new Error(`active.json ${r.status}`);
        return r.json();
      });
      id = active?.brand || "sws";
    }

    const meta = await fetch(percorsoPubblico(`/branding/${id}/brand.json`), { cache: "no-store" }).then((r) => {
      if (!r.ok) throw new Error(`brand.json ${r.status}`);
      return r.json();
    });

    current = {
      id,
      name: meta.name ?? id,
      shortName: meta.shortName ?? meta.name ?? id,
      logoUrl: meta.logo ? percorsoPubblico(`/branding/${id}/${meta.logo}`) : null,
      logoChiaroUrl: meta.logo_chiaro ? percorsoPubblico(`/branding/${id}/${meta.logo_chiaro}`) : null,
      faviconUrl: meta.favicon ? percorsoPubblico(`/branding/${id}/${meta.favicon}`) : null,
      colors: { ...FALLBACK_BRAND.colors, ...(meta.colors ?? {}) },
      devicePresets: meta.device_presets ?? [],
      dataPathPresets: meta.data_path_presets ?? [],
      neutralsDark: meta.neutrals_dark ?? {},
      neutralsLight: meta.neutrals_light ?? {},
      defaultTheme: meta.default_theme === "light" || meta.default_theme === "dark" ? meta.default_theme : null,
    };
  } catch (err) {
    console.warn("[branding] falling back to the default brand:", err);
    current = FALLBACK_BRAND;
  }
  return current;
}

/** I campi privati del marchio (`GET /api/identita/marchio/privato`,
 *  25-10-2026): dal `brand.json` pubblico, pre-auth, non escono più. Si
 *  innestano solo se riguardano il marchio caricato adesso. */
export function applicaCampiPrivati(marchio: string, campi: Record<string, unknown>): void {
  if (marchio !== current.id) return;
  current = {
    ...current,
    devicePresets: (campi.device_presets as DevicePreset[] | undefined) ?? [],
    dataPathPresets: (campi.data_path_presets as DataPathPreset[] | undefined) ?? [],
  };
}

/**
 * Push the brand into the live document: CSS custom properties on :root,
 * the page title, and the favicon. Safe to call with any Brand.
 */
export function applyBranding(brand: Brand): void {
  current = brand;

  const root = document.documentElement.style;
  for (const key of Object.keys(CSS_VARS) as (keyof BrandColors)[]) {
    const value = brand.colors[key];
    // secondary/accent sono opzionali: se il brand non li definisce, la var
    // CSS non viene impostata (chi la consuma deve avere un fallback).
    if (value !== undefined) root.setProperty(CSS_VARS[key], value);
  }

  document.title = brand.name;

  if (brand.faviconUrl) {
    let link = document.querySelector<HTMLLinkElement>('link[rel="icon"]');
    if (!link) {
      link = document.createElement("link");
      link.rel = "icon";
      document.head.appendChild(link);
    }
    link.type = "image/svg+xml";
    link.href = brand.faviconUrl;
  }
}
