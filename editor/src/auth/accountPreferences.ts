// The IDE preferences go with the account (04-12-2026, plan
// docs/archive/2026-12-04-impostazioni-progetto-preferenze-account.md).
//
// Theme, language, style, layout, icon size and keyboard shortcuts were only
// in the browser's localStorage: a different set on each PC and, in the
// cloud, on each project. Now:
//   - at the login the IDE reads the preferences of the account, and they win
//     over those of the browser;
//   - an account with none takes those of the browser, once;
//   - each change is sent to the account, 1 s after the last one;
//   - localStorage stays: it gives the right theme before the login, and it
//     is the only place when there is no account (a local IDE without users:
//     the server answers 404).
import { useSyncExternalStore } from "react";
import i18n from "i18next";
import { api } from "@/api/client";
import { setUiLang } from "@/i18n";
import { DISPOSIZIONI_IDE, MISURE_ICONE, useAppStore, type DisposizioneIde, type MisuraIcone } from "@/store";
import { leggiPersonalizzate, salvaPersonalizzate, type Personalizzate } from "@/scorciatoie/registro";
import { DEFAULT_SOBER, IDE_STYLES, type IdeStyle, type SoberColorSet, type ThemeMode } from "@/theme";
import {
  PROJECT_LIST_EVENT, readProjectList, validEngine, validSort, writeProjectList, type EngineFilter,
} from "@/components/benvenuto/projectListPrefs";
import type { Sort } from "@/components/benvenuto/projectTable";

/** What travels: the IDE owns these keys, the server keeps them as they are. */
export interface IdePrefs {
  v: 1;
  theme: ThemeMode;
  lang: string;
  style: IdeStyle;
  soberColors: SoberColorSet;
  layout: DisposizioneIde;
  iconSize: MisuraIcone;
  /** The status bar (phase 2c, 10-12-2026). */
  statusBar: boolean;
  shortcuts: Personalizzate;
  /** The order of the projects page and its engine filter (13-12-2026). */
  projectSort: Sort;
  projectEngine: EngineFilter;
}

/** Where the preferences are saved: in the account, or only in this browser. */
export type DovePreferenze = "account" | "browser";

const RITARDO_MS = 1000;
const TEMI: readonly string[] = ["light", "dark", "system"];
const LINGUE: readonly string[] = ["it", "en"];
const HEX = /^#[0-9a-fA-F]{6}$/;

let dove: DovePreferenze = "browser";
const ascoltatori = new Set<() => void>();
function impostaDove(d: DovePreferenze): void {
  if (dove === d) return;
  dove = d;
  ascoltatori.forEach((f) => f());
}

/** For the note of the preferences tab. */
export function useDovePreferenze(): DovePreferenze {
  return useSyncExternalStore(
    (f) => { ascoltatori.add(f); return () => { ascoltatori.delete(f); }; },
    () => dove,
  );
}

/** The preferences as they are now in this window. */
export function raccogli(): IdePrefs {
  const st = useAppStore.getState();
  return {
    v: 1,
    theme: st.themeMode,
    lang: i18n.language,
    style: st.ideStyle,
    soberColors: st.soberColors,
    layout: st.disposizioneIde,
    iconSize: st.misuraIcone,
    statusBar: st.barraStato,
    shortcuts: leggiPersonalizzate(),
    projectSort: readProjectList().sort,
    projectEngine: readProjectList().engine,
  };
}

function coloriValidi(v: unknown): v is SoberColorSet {
  if (!v || typeof v !== "object") return false;
  const set = v as Record<string, unknown>;
  return (["dark", "light"] as const).every((variante) => {
    const c = set[variante] as Record<string, unknown> | undefined;
    return !!c && Object.keys(DEFAULT_SOBER[variante]).every((k) => typeof c[k] === "string" && HEX.test(c[k] as string));
  });
}

/** Applies what the account says, key by key: a key that is missing or not
 *  valid (an older or a newer IDE wrote it) leaves the local value. */
export function applica(p: Record<string, unknown>): void {
  const st = useAppStore.getState();
  if (typeof p.theme === "string" && TEMI.includes(p.theme) && p.theme !== st.themeMode) st.setThemeMode(p.theme as ThemeMode);
  if (typeof p.lang === "string" && LINGUE.includes(p.lang) && p.lang !== i18n.language) setUiLang(p.lang);
  if (coloriValidi(p.soberColors) && JSON.stringify(p.soberColors) !== JSON.stringify(st.soberColors)) st.setSoberColors(p.soberColors);
  if (typeof p.style === "string" && (IDE_STYLES as readonly string[]).includes(p.style) && p.style !== st.ideStyle) st.setIdeStyle(p.style as IdeStyle);
  if (typeof p.layout === "string" && (DISPOSIZIONI_IDE as readonly string[]).includes(p.layout) && p.layout !== st.disposizioneIde) {
    st.setDisposizioneIde(p.layout as DisposizioneIde);
  }
  if (typeof p.iconSize === "number" && (MISURE_ICONE as readonly number[]).includes(p.iconSize) && p.iconSize !== st.misuraIcone) {
    st.setMisuraIcone(p.iconSize as MisuraIcone);
  }
  if (typeof p.statusBar === "boolean" && p.statusBar !== st.barraStato) st.setBarraStato(p.statusBar);
  if (validSort(p.projectSort)) writeProjectList({ sort: p.projectSort });
  if (validEngine(p.projectEngine)) writeProjectList({ engine: p.projectEngine });
  if (p.shortcuts && typeof p.shortcuts === "object" && !Array.isArray(p.shortcuts)) {
    const s = Object.fromEntries(Object.entries(p.shortcuts as Record<string, unknown>).filter(([, v]) => typeof v === "string")) as Personalizzate;
    if (JSON.stringify(s) !== JSON.stringify(leggiPersonalizzate())) salvaPersonalizzate(s);
  }
}

let avviato = false;
/** True while `applica` runs: its changes must not go back to the account. */
let applicando = false;
let timer: ReturnType<typeof setTimeout> | null = null;
let ultimoInviato = "";

function invia(): void {
  timer = null;
  if (dove !== "account") return;
  const prefs = raccogli();
  const testo = JSON.stringify(prefs);
  if (testo === ultimoInviato) return;
  ultimoInviato = testo;
  // A failed write leaves the browser copy; the next change tries again.
  void api.putIdePreferences(prefs).catch(() => { ultimoInviato = ""; });
}

function cambiata(): void {
  if (applicando || dove !== "account") return;
  if (timer) clearTimeout(timer);
  timer = setTimeout(invia, RITARDO_MS);
}

/** Reads the account of who is signed in. Exported for the tests. */
export async function caricaDallAccount(): Promise<void> {
  const chi = useAppStore.getState().authUser;
  if (!chi) { impostaDove("browser"); return; }
  let risposta: { prefs: Record<string, unknown> | null };
  try {
    risposta = await api.getIdePreferences();
  } catch {
    // No accounts on this installation (404), or the gateway does not answer.
    impostaDove("browser");
    return;
  }
  if (useAppStore.getState().authUser !== chi) return;
  if (risposta.prefs) {
    applicando = true;
    try { applica(risposta.prefs); } finally { applicando = false; }
    ultimoInviato = JSON.stringify(raccogli());
    impostaDove("account");
  } else {
    // The first time: the account takes the preferences of this browser.
    impostaDove("account");
    invia();
  }
}

/** Started once by the IDE (not by the viewer, which has no preferences). */
export function avviaPreferenzeAccount(): void {
  if (avviato) return;
  avviato = true;
  let prima = useAppStore.getState();
  void caricaDallAccount();
  useAppStore.subscribe((st) => {
    if (st.authUser !== prima.authUser || st.authToken !== prima.authToken) {
      prima = st;
      void caricaDallAccount();
      return;
    }
    if (st.themeMode !== prima.themeMode || st.ideStyle !== prima.ideStyle || st.soberColors !== prima.soberColors
      || st.disposizioneIde !== prima.disposizioneIde || st.misuraIcone !== prima.misuraIcone
      || st.barraStato !== prima.barraStato) cambiata();
    prima = st;
  });
  i18n.on("languageChanged", cambiata);
  try {
    window.addEventListener("hmi:scorciatoie", cambiata);
    window.addEventListener(PROJECT_LIST_EVENT, cambiata);
  } catch { /* tests without a window */ }
}

/** For the tests: back to the start. */
export function azzeraPreferenzeAccount(): void {
  if (timer) clearTimeout(timer);
  timer = null;
  applicando = false;
  ultimoInviato = "";
  dove = "browser";
}
