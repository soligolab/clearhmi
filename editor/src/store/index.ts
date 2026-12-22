import { prefissoSchermo } from "@/api/prefisso";
import type { CatalogImport } from "@/config/sorgenti/daCatalogo";
import type { ListDraft } from "@/tag/tagsDraft";
import { sostituisciFunzione } from "@/logica/rinominaFunzione";
import { inCodaLayout } from "@/layoutInCoda";
import { create } from "zustand";
import { impostaStileProgetto } from "@/symbols/stileProgetto";
import { setCustomSymbolPorts } from "@/symbols/lib/libreria";
import i18n from "i18next";
import { api, setAuthToken, ProjectChangedError, type RilievoProgetto, type DeployMode } from "@/api/client";
import { bloccoDeploy, confermaDopo428, NESSUNA_CONFERMA } from "./conferme428";
import type { EsitoDeploySalvataggio } from "@/config/dopoSalvataggio";
import { segnaPannelloCollegato } from "@/api/pannello";
import { aggiungi, ordinaPagine, posizioneDi, riconcilia, rimuovi, sposta } from "@/pageTree";
import { applyAppearance, getStoredMode, getStoredSoberColors, getStoredStyle, initThemeStorageListener, storeIdeStyle, type IdeStyle, type SoberColorSet, type ThemeMode } from "@/theme";
import type { AppConfigTab } from "@/config/schede";
import { genId } from "@/id";
import { getStoredProjectLang, setStoredProjectLang, getStoredEditorPreviewLang, setStoredEditorPreviewLang } from "@/i18n/projectI18n";
import { hrefImmagineProgetto, mettiInSospeso, togliDaSospeso } from "@/canvas/immaginiInSospeso";
import { dimenticaImmagine } from "@/canvas/ImmagineSvg";
import type { Planimetria } from "@/planimetrie/modello";
import { imageBlob, imageDataUri, type ProposalImage } from "@/ai/proposalImages";
import { normalizzaOggetti } from "@/store/normalizzaOggetti";
import { pianoCreazione } from "@/tag/riconciliaTag";
import { motivoIdNonValido, rinomina, type EsitoRinomina } from "@/tag/rinominaTag";
import { renameImageRefs, renameSymbolPhoto } from "@/images/usage";
import type { SegmentoScelto, WaypointScelto } from "@/canvas/percorsoMovimento";
import { effectiveSizeMode, referenceResolutionFor } from "@/pageLayout";
import { uguale } from "@/ai/confronto";
import { valoriDiNascita } from "@/formatoProgetto";
import {
  BOOT_TYPES, chiavePagina, eBoot, nomeBootLibero,
  paginePerNavigazione, pagineSpeciali, sinotticiPoiBoot,
} from "@/boot/tipi";
import {
  corniceAPagina, corniceDellaPagina, daModello, eCornice, idCornice, idLibero, nomeLibero, pagineCornice, paginaACornice,
  type ModelloCornice,
} from "@/cornici/modello";
import { freeAreaOfPage, reanchor, type Area } from "@/cornici/areaAnchor";
import {
  contieneFaceplate, eFaceplateDef, faceplateAPagina, firmaFaceplate, idFaceplate, idFaceplateLibero, idPaginaDiFaceplate,
  paginaAFaceplate, pagineFaceplate,
} from "@/faceplate/modello";
import { scalaCornice, scalaPagina, type Misura } from "@/scala/scalaPagina";
import { gruppiPerLeCopie } from "@/editor/gruppiSelezione";
import type { SymbolEditorTarget } from "@/symbols/editor/open";
import type {
  DescrizioneSimbolo,
  GlobalScriptDef,
  AlarmDef,
  PipePoint,
  LanguageTable,
  AlarmState,
  CustomSymbol,
  FaceplateDef,
  FunctionDef,
  GridCell,
  LogEvent,
  NotificationConfig,
  ObjectGroup,
  PageLayoutConfig,
  PageTreeNode,
  ProjectTarget,
  ProjectInfo,
  SourceDef,
  SubCellEntry,
  SubGrid,
  SynopticObject,
  SynopticPage,
  TagDef,
  RecipeDef,
  TagState,
  TypeDef,
  TagRename,
} from "@/types";

export interface HistoryEntry {
  pages: SynopticPage[];
  /** Chiave del catalogo (`history.*`), **non** una frase: chi mostra la
   *  history la traduce con `t(label, labelArgs)`. Tradurla alla `push`
   *  lascerebbe le voci vecchie nella lingua di prima a ogni cambio lingua. */
  label: string;
  labelArgs?: Record<string, string | number>;
  /** Value of `pagesRev` for the state stored in `pages`. Carried through
   *  undo/redo so the dirty check survives time travel: undoing back to the
   *  revision that was saved makes the project clean again. */
  rev: number;
  /** Snapshot di `project` — presente **solo** nelle voci spinte da una
   *  transazione dell'assistente (T-50).
   *
   *  La history nasce per le sole pagine, e per le modifiche a mano va bene:
   *  tag, sorgenti e allarmi si cambiano da ConfigView, che ha il proprio
   *  Salva. Una proposta dell'assistente però tocca le due metà insieme — un
   *  bottone MQTT è una sorgente, un tag e un oggetto in pagina — e un
   *  annullamento che ne recuperasse solo una sarebbe peggio di nessun
   *  annullamento, perché *sembra* funzionare.
   *
   *  Presente solo lì e non ovunque perché uno snapshot del progetto intero
   *  costa, e la history tiene 200 passi: si paga quando l'assistente lavora,
   *  non a ogni pixel di un drag. `undefined` = questa voce non cambia il
   *  progetto; il valore in vigore è quello della voce più vicina che ne porta
   *  uno. */
  project?: ProjectInfo | null;
  /** Le **funzioni** di prima, solo nelle voci di «rinomina funzione»
   *  (08-11-2026): la rinomina cambia insieme la funzione e i bottoni che la
   *  chiamano, e un Ctrl+Z che riportasse solo i bottoni li lascerebbe a
   *  chiamare un nome che non c'è più. Stessa regola di `pageTree`: la
   *  controparte nell'altra pila porta le funzioni di adesso. */
  functions?: FunctionDef[];
  /** Snapshot dell'**albero delle pagine**, presente solo nelle voci che lo
   *  cambiano (spostamento, aggiunta, eliminazione, duplicazione).
   *
   *  Un campo suo e non `project` qui sopra: l'albero è poche decine di nodi,
   *  il progetto intero è tag, sorgenti, allarmi e ricette, e spostare una
   *  pagina nell'elenco non è una transazione dell'assistente — si paga a ogni
   *  trascinamento.
   *
   *  Stessa regola di `project`: `undefined` = questa voce non tocca l'albero,
   *  e quello in vigore è della voce più vicina che ne porta uno. */
  pageTree?: PageTreeNode[];
  /** Le foto **in sospeso** che una proposta dell'assistente ha portato
   *  (href → data URI, 10-11-2026): si vedono subito dopo «Applica», prima del
   *  Salva (`canvas/immaginiInSospeso.ts`). Annullando la voce si tolgono;
   *  rifacendola tornano. La controparte nell'altra pila porta le stesse. */
  immagini?: Record<string, string>;
}

/** Una proposta dell'assistente, come arriva da `/ws/ai`. */
export interface AiProposta {
  id: string;
  motivo: string;
  /** Il progetto INTERO con la modifica dentro. Assente = non lo tocca. */
  project?: ProjectInfo | null;
  /** Le pagine INTERE modificate. Assente = non tocca pagine. */
  pages?: SynopticPage[] | null;
  /** Impronta del progetto su disco quando l'assistente ha cominciato. */
  impronta?: string | null;
  /** Gli sfondi generati che le pagine usano (JPEG base64): si scrivono in
   *  images/ del progetto al Salva, come le altre sezioni dell'assistente.
   *  Since G2 also the drawing of a floor plan (SVG text). */
  sfondi?: ProposalImage[] | null;
  /** The floor plans the pages are drawn on (G2): written in planimetrie/ at
   *  Save, so the person finds them in the floor-plan editor. */
  floor_plans?: Planimetria[] | null;
  /** The ids of `floor_plans` that take the place of a file of the project. */
  replaced_floor_plans?: string[] | null;
  /** I faceplate nuovi o cambiati, interi (06-11-2026): diventano pagine-faceplate
   *  e il Salva li scrive in faceplates/ come quelli disegnati a mano. */
  faceplates?: FaceplateDef[] | null;
}

/** Esito di `applyAiProposal`. `avviso` non blocca: informa. */
export interface EsitoProposta {
  ok: boolean;
  motivo?: string;
  avviso?: string;
}

// Cap the in-memory log list. The runtime keeps ~1000 events in its ring,
// but a long-running browser session will accumulate many more from the WS
// stream; trim aggressively so React stays responsive.
const LOG_LIMIT = 2000;

// ── Auth persistence ────────────────────────────────────────────────────
// Persist the session token in localStorage so a page refresh doesn't kick
// the operator back to the login screen. Username + token only — no secrets.

// Nello **schermo di un pannello** aperto dal cloud (29-10-2026) la pagina sta
// sulla stessa origine dell'IDE del cloud, quindi vede lo stesso localStorage.
// Con la stessa chiave manderebbe al pannello il gettone del cloud, e un login
// fatto lì sovrascriverebbe quello dell'IDE nelle altre schede. Il login dello
// schermo è del pannello: ha una chiave sua, una per pannello.
/** The key of the session kept in this browser for a page under `prefisso`
 *  (`prefissoSchermo`): the page of the link `/open/<panel>` clears the one
 *  of the screen before it opens it (phase L3 of the remote link). */
export const chiaveSessione = (prefisso: string) => (prefisso ? `hmi.auth@${prefisso}` : "hmi.auth");
const AUTH_KEY = chiaveSessione(prefissoSchermo());

type PersistedAuth = { token: string; username: string; role?: string; must_change_password?: boolean; expires_at_ms?: number | null };

function readPersistedAuth(): PersistedAuth | null {
  try {
    const raw = typeof localStorage !== "undefined" ? localStorage.getItem(AUTH_KEY) : null;
    if (!raw) return null;
    const parsed = JSON.parse(raw);
    if (typeof parsed?.token === "string" && typeof parsed?.username === "string") {
      // Discard already-expired sessions so we never restore a stale token.
      if (typeof parsed.expires_at_ms === "number" && Date.now() >= parsed.expires_at_ms) {
        return null;
      }
      return parsed;
    }
  } catch { /* ignore */ }
  return null;
}

function isRole(s: unknown): s is Role {
  return s === "Viewer" || s === "Operator" || s === "Supervisor" || s === "Admin";
}

function writePersistedAuth(payload: PersistedAuth | null) {
  try {
    if (payload) localStorage.setItem(AUTH_KEY, JSON.stringify(payload));
    else         localStorage.removeItem(AUTH_KEY);
  } catch { /* ignore */ }
}

function makePage(name: string): SynopticPage {
  return { id: genId(), name, objects: [] };
}

/** Shallow clone of a SynopticPage, deep-cloning the objects array. */
function clonePages(pages: SynopticPage[]): SynopticPage[] {
  return pages.map((p) => ({
    ...p,
    objects: p.objects.map((o) => ({ ...o })),
  }));
}

// ── Sub-cell tree traversal ───────────────────────────────────────────────
//
// The grid cell layout supports recursive split: a `GridCell` can have
// `sub: SubGrid { orientation, ratio, a?, b? }`, and each slot (a/b) is a
// `SubCellEntry` that may itself have a `sub`. The helpers below walk that
// tree by a `path: ("a" | "b")[]`. They return new objects (immutable
// update) so they're safe to drop into Zustand `set` callbacks.

/** Update the SubGrid at the given path inside `cell.sub`. Empty path =
 *  the cell-level sub. Path of length 1 = inside slot a/b's own sub.
 *  Returns a new GridCell. Bails (returns unchanged) if the path is
 *  invalid (e.g., walks into a slot whose `sub` is absent). */
function updateSubGridAtPath(
  cell: GridCell,
  path: ("a" | "b")[],
  fn: (sg: SubGrid) => SubGrid | undefined,
): GridCell {
  // Empty path: the target is cell.sub itself.
  if (path.length === 0) {
    if (!cell.sub) return cell;
    const next = fn(cell.sub);
    return { ...cell, sub: next };
  }
  // Recurse: target is path[0]'s entry, then walk path[1..].
  if (!cell.sub) return cell;
  const [head, ...rest] = path;
  const entry = cell.sub[head];
  if (!entry?.sub && rest.length > 0) return cell;
  // Build a synthetic cell where cell.sub is the entry's sub, recurse, and
  // splice the result back in.
  if (rest.length === 0) {
    // Path ends here — apply `fn` to entry.sub
    if (!entry?.sub) return cell;
    const nextSubGrid = fn(entry.sub);
    const nextEntry = { ...entry, sub: nextSubGrid };
    return { ...cell, sub: { ...cell.sub, [head]: nextEntry } };
  }
  // Deeper recursion: treat entry as a pseudo-cell. The early-return above
  // already ensured entry.sub exists when there are remaining path steps.
  const pseudoCell: GridCell = { row: 0, col: 0, sub: entry!.sub };
  const updatedPseudo = updateSubGridAtPath(pseudoCell, rest, fn);
  const nextEntry = { ...entry!, sub: updatedPseudo.sub };
  return { ...cell, sub: { ...cell.sub, [head]: nextEntry } };
}

/** Update the `SubCellEntry` at the given path (path must be non-empty —
 *  empty paths refer to the cell itself, which is a `GridCell`, not an entry). */
function updateSubCellEntryAtPath(
  cell: GridCell,
  path: ("a" | "b")[],
  fn: (entry: SubCellEntry | undefined) => SubCellEntry | undefined,
): GridCell {
  if (path.length === 0) return cell; // can't address a SubCellEntry with empty path
  const head = path[path.length - 1];
  const parentPath = path.slice(0, -1);
  return updateSubGridAtPath(cell, parentPath, (sg) => ({ ...sg, [head]: fn(sg[head]) }));
}

const HISTORY_LIMIT = 200;

/** F8.2 — campi copiati dal "copia stile". Solo aspetto: niente `tag`, niente
 *  geometria, niente azioni o binding. Aggiungere qui un campo nuovo di stile
 *  è l'unico passo necessario perché il pennello lo trasporti. */
const STYLE_KEYS = [
  "fill", "stroke", "stroke_width", "stroke_dasharray", "color", "bg_color", "bg_image",
  "corner_radius", "fill_gradient", "gradient_light_color", "gradient_dark_color",
  // `label_font_size` accanto a `font_size` dal 22-10-2026: dove un oggetto ha
  // due testi — un `radio`, uno `slider`, una barra — il pennello ne copiava
  // uno solo e lasciava l'altro com'era.
  "font_size", "label_font_size", "font_weight", "font_family", "text_anchor", "opacity",
  "quality_dot", "quality_dot_good_color", "quality_dot_bad_color", "quality_dot_uncertain_color",
  "transition_duration_ms", "blink_mode", "blink_rate_ms",
] as const satisfies readonly (keyof SynopticObject)[];

/** Object alignment commands operating on a set of objects.
 *  F8.1: `distribute-*` spazia a GAP uguali (prima distribuiva le posizioni,
 *  che con oggetti di larghezza diversa lascia spazi diversi); `match-*`
 *  uniforma le dimensioni al primo oggetto della selezione. */
export type AlignMode =
  | "left" | "center-x" | "right"
  | "top"  | "middle-y" | "bottom"
  | "distribute-x" | "distribute-y"
  | "match-width" | "match-height";

/** Le misure possibili delle icone degli strumenti (preferenza dell'IDE). */
export const MISURE_ICONE = [16, 20, 24, 28] as const;
export type MisuraIcone = (typeof MISURE_ICONE)[number];
const CHIAVE_MISURA_ICONE = "hmi.ide.misuraIcone";
/** 24 px se non c'è una scelta salvata (scelta del maintainer, 14-10-2026). */
function misuraIconeSalvata(): MisuraIcone {
  try {
    const v = Number(localStorage.getItem(CHIAVE_MISURA_ICONE));
    if ((MISURE_ICONE as readonly number[]).includes(v)) return v as MisuraIcone;
  } catch { /* storage non disponibile */ }
  return 24;
}

/** The pages that show the frame opened as `frame` (a page of the store). */
export function pagesUsingFrame(pages: readonly SynopticPage[], frame: SynopticPage, defaultFrame: string | undefined): SynopticPage[] {
  const id = idCornice(frame);
  return pages.filter((p) => corniceDellaPagina(p, defaultFrame) === id);
}

/** Records the free area of the frames in `ids` before their first change:
 *  a frame that has a recorded area keeps it. */
function withFrameBaselines(now: Record<string, Area>, pages: readonly SynopticPage[], ids: readonly string[]): Record<string, Area> {
  let out = now;
  for (const id of ids) {
    if (out[id]) continue;
    const p = pages.find((x) => x.id === id);
    if (p && eCornice(p)) out = { ...out, [id]: freeAreaOfPage(p) };
  }
  return out;
}

function withoutKey<T>(map: Record<string, T>, key: string): Record<string, T> {
  if (!(key in map)) return map;
  const out = { ...map };
  delete out[key];
  return out;
}

/** Le disposizioni dell'IDE (31-10-2026, piano
 *  docs/archive/2026-10-31-ide-stile-vscode.md): come sono ordinati i pannelli.
 *  Un elenco e non un interruttore: le prossime ci entrano senza rifare niente. */
export const DISPOSIZIONI_IDE = ["classica", "vscode", "concentrata"] as const;
export type DisposizioneIde = (typeof DISPOSIZIONI_IDE)[number];
const CHIAVE_DISPOSIZIONE = "hmi.ide.disposizione";
/** «Classica» se non c'è una scelta salvata: è quella di sempre. */
function disposizioneSalvata(): DisposizioneIde {
  try {
    const v = localStorage.getItem(CHIAVE_DISPOSIZIONE);
    if ((DISPOSIZIONI_IDE as readonly string[]).includes(v ?? "")) return v as DisposizioneIde;
  } catch { /* storage non disponibile */ }
  return "classica";
}

/** The status bar at the bottom of the IDE (10-12-2026, phase 2c): on unless
 *  the person turned it off from ☰ › View or from the IDE preferences. */
const CHIAVE_BARRA_STATO = "hmi.ide.barraStato";
function barraStatoSalvata(): boolean {
  try { return localStorage.getItem(CHIAVE_BARRA_STATO) !== "0"; } catch { return true; }
}

export type Role = "Viewer" | "Operator" | "Supervisor" | "Admin";
export type AppMode = "edit" | "config";
// L'elenco delle schede vive in `config/schede.ts`, il solo posto che lo dichiara.
export type { AppConfigTab };

/** Una foglia di secondo livello dell'albero della Configurazione. */
export interface VoceElencoConfig {
  id: string;
  etichetta: string;
  /** La bozza di questo elemento è diversa da quella salvata (25-09-2026):
   *  nell'albero porta il pallino. */
  modificato?: boolean;
  /** Un terzo livello (04-10-2026): i dispositivi di un bus Modbus. Il loro
   *  id è il focus della scheda, come per gli elementi. */
  figli?: VoceElencoConfig[];
  /** Il modello del catalogo da cui viene un dispositivo («pixsys/atr244@1»):
   *  l'albero ne mostra icona e descrizione. */
  modello?: string;
}

/** Who carries the session of the remote screen: see `sessioneDalGateway`. */
export type SessioneDalGateway = "pannello" | "cloud" | null;

interface AppState {
  // Auth
  authToken: string | null;
  authUser: string | null;
  authRole: Role | null;
  /** The name to show and the previous login of who is signed in, for the
   *  `{{user.*}}` placeholders (22-11-2026); `null` until `whoami` says. */
  authProfilo: { name?: string | null; lastLoginMs?: number | null } | null;
  /** Unix timestamp (ms) when the session expires. Used to schedule proactive
   *  token refresh. Null when unknown (old persisted sessions without expiry). */
  expiresAtMs: number | null;
  /** True while the server insists the current account changes its password.
   *  The App shell renders ChangePasswordScreen until this clears. */
  mustChangePassword: boolean;
  /** True when the runtime has no active project (GET /api/project → 503).
   *  The App shell renders WelcomeScreen until a project is opened. */
  noActiveProject: boolean;

  project: ProjectInfo | null;
  projectLoadError: string | null;
  customSymbols: CustomSymbol[];
  faceplates: FaceplateDef[];
  pages: SynopticPage[];
  currentPageId: string;
  /** Primary selection — `null` when nothing or many. Equals `selectedObjectIds[0]` when one. */
  selectedObjectId: string | null;
  /** Full selection set. Length === 0 → nothing selected; 1 → single; >1 → multi. */
  selectedObjectIds: string[];
  /** Currently-focused FunctionDef.id (when editing a function). Mutually
   *  exclusive with object selection — selecting one clears the other. */
  selectedFunctionId: string | null;
  /** Lo script aperto nell'editor della logica (08-11-2026, piano della logica
   *  unificata, L1): come una funzione, prende il posto del sinottico. Esclude
   *  la funzione aperta e la selezione di oggetti. È l'`id` dello script, che
   *  ne è anche il nome. */
  selectedScriptId: string | null;
  /** Gli script come sono su disco (JSON), dall'ultima lettura o scrittura:
   *  il Salva li scrive solo se sono cambiati. Riscriverli uguali li
   *  riavvierebbe sul runtime, e uno script perde il suo `state`. */
  savedGlobalScripts: string | null;
  /** Currently-selected grid cell in edit mode (moved from EditorShell local state). */
  selectedCell: { objectId: string; row: number; col: number } | null;
  /** The pipe label in hand (04-12-2026): pressed on the canvas (its cyan
   *  handle) or in the properties panel (its card). Each side marks it, so the
   *  card and the handle of the same label are seen together. */
  selectedPipeLabel: { objectId: string; index: number } | null;
  setSelectedPipeLabel: (l: { objectId: string; index: number } | null) => void;
  /** The child object inside the selected cell that has been individually clicked. */
  selectedCellChild: { objectId: string; row: number; col: number } | null;
  /** Rectangular range of grid cells selected for merge. Normalised so r1≤r2, c1≤c2. */
  selectedCellRange: { objectId: string; r1: number; c1: number; r2: number; c2: number } | null;
  /** Slot inside a split cell that the user clicked, for sub-cell property
   *  editing. `path` is the chain of slot keys from the cell down to the
   *  selected entry — `["a"]` for a first-level split, `["a","b"]` for a
   *  deeper one, and so on. */
  selectedSubCell: { objectId: string; row: number; col: number; path: ("a" | "b")[] } | null;
  /** Snapshot stacks for undo/redo. Each entry is a labeled clone of `pages`. */
  past: HistoryEntry[];
  future: HistoryEntry[];
  /** Cut/paste buffer (in-memory only — not persisted across reloads). */
  clipboard: SynopticObject[];
  /** Page id the clipboard contents came from. Used by pasteClipboard to
   *  decide whether to keep grouping (same page → yes) and whether to
   *  offset coords (same page → +20 to avoid overlap, cross-page → 0). */
  clipboardSourcePageId: string | null;

  tagValues: Record<string, TagState>;
  alarms: Record<string, AlarmState>;
  /** Recent runtime log events streamed from /ws/logs. Capped at LOG_LIMIT.
   *  Oldest first; new events append. */
  logs: LogEvent[];
  /** Errori e avvisi **arrivati dal vivo** da quando il log è stato guardato
   *  l'ultima volta (28-10-2026). Serve alla spia in barra: fino a oggi un
   *  `ERROR` poteva restare ore in un cassetto che nessuno apre.
   *
   *  Si conta solo quello che arriva dal socket, non l'istantanea iniziale di
   *  `GET /api/logs`: quella è la storia di prima, e accendere la spia
   *  all'apertura dell'IDE per una riga di ieri la renderebbe subito rumore.
   *  I due `ts_ms` servono ad aprire il cassetto **su quella riga**. */
  logNonVisti: {
    errori: number;
    avvisi: number;
    primoErroreTs: number | null;
    primoAvvisoTs: number | null;
  };
  gridSize: number;
  snapEnabled: boolean;
  gridColor: string;
  /** Canvas rulers visible. Two entry points (editor toolbar + the corner
   *  square inside the canvas), hence global rather than local to SvgCanvas. */
  showRulers: boolean;
  toggleRulers: () => void;

  saveStatus: "idle" | "saving" | "ok" | "error";
  saveError: string | null;
  /** Q30: l'ultimo salvataggio è stato **rifiutato** perché il progetto era
   *  cambiato da quando lo si è caricato.
   *
   *  Distinto da `saveError` perché il rimedio è diverso e opposto a quello
   *  istintivo: non si ritenta — con gli stessi dati vecchi si prenderebbe lo
   *  stesso rifiuto — si ricarica. Sul disco non è stato scritto niente e il
   *  lavoro di chi ha salvato prima è intatto. */
  saveConflict: boolean;
  setSaveConflict: (v: boolean) => void;
  /** The project lock (21-11-2026): set when another IDE tab holds it and this
   *  one is read-only — who holds it, for the banner. Saving is off. */
  lockReadOnly: import("@/api/client").LockHolder | null;
  setLockReadOnly: (h: import("@/api/client").LockHolder | null) => void;

  // ── Unsaved-changes tracking ──────────────────────────────────────────
  //
  // Two independent sources feed `selectIsDirty`:
  //
  //  1. `pages` — a monotonic revision counter. Every mutation bumps it and
  //     stamps the pre-mutation value into the history entry, so undo/redo
  //     restore the revision along with the pages. A save records the
  //     current revision in `savedPagesRev`.
  //  2. everything else — a registry of components that hold an unsaved
  //     draft (ConfigView tabs, the function editor). Each registers *how*
  //     to save itself, so `saveAll()` can flush them.
  //
  // Deliberately NOT dirty-tracked: the `updateProject*` setters. Those tabs
  // PUT to the API first and only then update the store, so the store copy
  // always matches disk — marking them dirty would make the project dirty
  // forever.
  /** Monotonic revision of `pages`. Only ever set by mutations and time travel. */
  pagesRev: number;
  /** Value of `pagesRev` at the last fully successful save. */
  savedPagesRev: number;
  /** L'albero delle pagine **com'è sul server**. `null` = non ancora saputo
   *  (nessun progetto caricato). Serve a due cose: sapere se il Salva deve
   *  scriverlo, e far contare l'albero nel «non salvato» come le pagine. */
  savedPageTree: PageTreeNode[] | null;
  /** Page names known to exist on disk, snapshotted whenever pages are freshly
   *  loaded (setPages). Used by saveAll() to detect pages deleted/renamed since
   *  then — a name that dropped out of the current `pages` array but is still
   *  in here means its file on disk needs to be removed, not just left orphaned. */
  persistedPageNames: string[];
  /** Esito dell'ultima generazione del PNG di ogni pagina di boot (per id). Non
   *  fa parte del progetto: dice all'anteprima se il PNG è aggiornato (T-72 F4). */
  bootPng: Record<string, { ok: boolean; messaggio?: string; quando: number; byte?: number }>;
  /** La pagina (serializzata) da cui è stato generato l'ultimo PNG: se non è
   *  cambiata, al salvataggio non si rigenera. */
  bootPngFirme: Record<string, string>;
  /** The free area of each frame before its first change (16-12-2026), by the
   *  id of the frame page. The properties of the frame compare it with the
   *  area of now and offer to adapt the pages: see `adaptPagesToFrame`. */
  frameAreaBaseline: Record<string, Area>;
  /** La definizione (serializzata) di ogni pagina-faceplate com'è su disco,
   *  per id di pagina (29-10-2026). Il salvataggio scrive solo i faceplate che
   *  ne differiscono: risalvare un predefinito identico lo farebbe diventare
   *  un file del progetto. */
  faceplateFirme: Record<string, string>;
  /** Da cosa è stata disegnata l'ultima miniatura del progetto (29-10-2026):
   *  se la pagina iniziale e la sua cornice non sono cambiate, il salvataggio
   *  non la rifà. `null` = mai in questa sessione. */
  anteprimaFirma: string | null;
  setBootPng: (id: string, esito: { ok: boolean; messaggio?: string; byte?: number }, firma?: string) => void;
  /** Sections with an unsaved draft, keyed by owner → flush function. */
  pendingSections: Record<string, () => Promise<void>>;
  /** Definizioni di variabili messe in attesa da «+var», dal modale rapido e
   *  dai wizard (Fase 0b): il Salva unico le crea se il loro id è ancora
   *  referenziato, altrimenti le scarta. Prima vivevano nello stato locale
   *  della scheda Sorgenti e cambiare scheda le perdeva. */
  tagInAttesa: TagDef[];
  /** Un allarme preparato fuori dalla scheda Allarmi (28-10-2026: «Crea
   *  l'allarme di disponibilità» nei Protocolli). La scheda Allarmi lo prende
   *  nella **sua** bozza e lo svuota: scriverlo nel progetto da fuori
   *  rifarebbe il salvataggio parziale che quella scheda evita. */
  allarmeInAttesa: AlarmDef | null;
  /** Prepara l'allarme e porta alla scheda Allarmi, con la riga scelta. */
  preparaAllarme: (a: AlarmDef) => void;
  svuotaAllarmeInAttesa: () => void;
  /** An inhibition to put on an alarm that exists (18-12-2026, plan
   *  `docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md`, phase P7:
   *  «Aggiungi l'inibizione» in Protocols). Same path as `allarmeInAttesa`:
   *  the Alarms tab writes it in **its** draft and clears it. */
  inibizioneInAttesa: { allarme: string; tag: string } | null;
  /** Prepares the inhibition and opens the Alarms tab on that alarm. */
  preparaInibizione: (allarme: string, tag: string) => void;
  svuotaInibizioneInAttesa: () => void;
  aggiungiTagInAttesa: (t: TagDef) => void;
  svuotaTagInAttesa: () => void;
  /** Catalogue imports that wait for the Save (05-12-2026, plan
   *  docs/plans/2026-12-05-valori-live-dei-dispositivi.md, phase 3): the
   *  device is in the draft of the Protocols tab; types and variable are born
   *  at the Save, with the rows left. */
  catalogImports: CatalogImport[];
  addCatalogImport: (i: CatalogImport) => void;
  clearCatalogImports: () => void;
  /** The draft of the variables, shared by the Tags tab and the device card
   *  (phase 4, 09-12-2026, `tag/tagsDraft.ts`). `null` = nothing to save: the
   *  views show `project.tags`. The store registers the section «tags»
   *  itself, so the Save writes the draft also when the Tags tab never opened. */
  tagsDraft: ListDraft<TagDef> | null;
  /** The same for the types: the Types tab and the leaves of a device row. */
  typesDraft: ListDraft<TypeDef> | null;
  putTagsDraft: (rows: TagDef[]) => void;
  /** Drops the draft: the views show the project again («Reload»). */
  clearTagsDraft: () => void;
  /** «Keep mine»: the draft takes the project of now as its base. */
  keepTagsDraft: () => void;
  /** Writes the draft (the rows with an empty id do not go) and drops it. */
  saveTagsDraft: () => Promise<void>;
  putTypesDraft: (rows: TypeDef[]) => void;
  clearTypesDraft: () => void;
  keepTypesDraft: () => void;
  /** Writes the draft (the types with an empty id and the members with an
   *  empty name do not go) and drops it. */
  saveTypesDraft: () => Promise<void>;
  /** Gli id creati dall'ultimo salvataggio riuscito, per il riepilogo. */
  ultimiTagCreati: string[];
  /** I rilievi semantici del progetto letti dopo l'ultimo salvataggio
   *  (Fase 0d): avvisi in testata, mai un blocco. */
  rilieviProgetto: RilievoProgetto[];
  aggiornaRilievi: () => Promise<void>;
  /** Crea al volo ogni tag referenziato dal progetto e non dichiarato (un
   *  PUT solo, dopo il flush delle bozze); ritorna gli id creati. */
  riconciliaTag: () => Promise<string[]>;
  /** Rinomina un tag in tutto il progetto e scrive subito (Fase 0c): richiede
   *  un progetto senza modifiche non salvate. `recipes` le passa chi ha già
   *  fatto l'anteprima, così non si ricaricano. Ritorna l'esito del walker. */
  rinominaTag: (vecchio: string, nuovo: string, recipes: RecipeDef[]) => Promise<EsitoRinomina>;
  /** Renames a project image and every page, popup and faceplate that uses
   *  it, and writes them (19-11-2026, the image library). Like `rinominaTag`,
   *  it wants a project with nothing unsaved. Returns how many places changed. */
  rinominaImmagine: (vecchio: string, nuovo: string) => Promise<number>;
  /** Register (or, with `save === null`, deregister) a section holding a draft. */
  registerPendingSection: (key: string, save: (() => Promise<void>) | null) => void;
  /** Mark the current page revision as persisted. Only after a *complete* save. */
  markPagesSaved: () => void;
  /** Drop all unsaved-changes state (used when closing a project or logging out). */
  resetDirty: () => void;
  /** True once the page leaves on purpose (a navigation the user already
   *  confirmed): the browser's «Leave site?» must not ask again. */
  leavingPage: boolean;
  /** The page is about to leave on purpose: no «Leave site?» (25-11-2026).
   *  `resetDirty()` is not enough: the listener goes away only after the next
   *  render, and `location.assign` fires `beforeunload` at once; the page tree
   *  and the scripts keep their own dirty flags too. */
  leavePage: () => void;
  setSaveStatus: (s: "idle" | "saving" | "ok" | "error", e?: string | null) => void;
  /** Segnala "salvataggio riuscito" per i tab che salvano fuori da saveAll()
   *  (Tag/Sorgenti/Allarmi) — vedi commento sull'implementazione. */
  markSaveOk: () => void;
  /** Persist everything: pending section drafts first, then all pages and
   *  (for Admins) the project-level collections. Callable from any mode. */
  saveAll: () => Promise<void>;
  /** The save before an explicit deploy (Connessione, Dispositivi, pull,
   *  «Send now»): waits for a save already running, saves what is unsaved,
   *  and holds back the deploy on save meanwhile. `false` when the save failed. */
  saveBeforeDeploy: () => Promise<boolean>;

  /** True when the session token expired mid-session. Shows ReAuthModal overlay. */
  reAuthNeeded: boolean;

  /** Il **progetto** ha utenti definiti? `null` = non ancora saputo.
   *
   *  Viene da `auth_required` di `GET /api/system`, che è `has_users()` sul
   *  progetto aperto. **Non** si deduce dal token: dal 14-09-2026 un'istanza
   *  IDE resta in modalità senza utenti comunque, quindi `authToken ===
   *  "no-auth"` dice «questo è un IDE», non «il progetto non ha utenti». Sono
   *  due cose diverse da quel giorno, e confonderle fa mentire l'avviso sul
   *  ruolo minimo. */
  progettoHaUtenti: boolean | null;
  /** On the remote screen (`/screen/<panel>/`, `/schermo/<panel>/` before phase D8), the session the gateway
   *  carries for this browser while the viewer itself holds only the
   *  `"no-auth"` sentinel (phase D7, 18-12-2026): `"pannello"` for a panel
   *  user who signed in on the page of the link, `"cloud"` for the cloud user
   *  of the company. `null` everywhere else. The operator sections read it to
   *  show who is in. */
  sessioneDalGateway: SessioneDalGateway;
  setSessioneDalGateway: (v: SessioneDalGateway) => void;

  setAuth: (token: string, username: string, role: Role, mustChangePassword?: boolean, expiresAtMs?: number | null) => void;
  setExpiresAtMs: (ms: number | null) => void;
  setMustChangePassword: (flag: boolean) => void;
  setReAuthNeeded: (v: boolean) => void;
  setProgettoHaUtenti: (v: boolean | null) => void;
  setAuthProfilo: (p: { name?: string | null; lastLoginMs?: number | null } | null) => void;
  clearAuth: () => void;
  setNoActiveProject: (flag: boolean) => void;

  /** Light/dark theme preference (persisted in localStorage by @/theme). */
  themeMode: ThemeMode;
  setThemeMode: (m: ThemeMode) => void;

  /** Misura delle icone degli strumenti, in px (14-10-2026): una preferenza di
   *  questo browser, per adattarsi a monitor diversi. */
  misuraIcone: MisuraIcone;
  setMisuraIcone: (px: MisuraIcone) => void;
  /** The status bar is shown (phase 2c). */
  barraStato: boolean;
  setBarraStato: (on: boolean) => void;
  /** When the last save ended well, for «Saved at 10:14». `null` = not in this session. */
  ultimoSalvataggioMs: number | null;
  /** The pointer on the sheet, in page pixels, for the status bar. `null` = outside. */
  puntatoreFoglio: { x: number; y: number } | null;
  setPuntatoreFoglio: (p: { x: number; y: number } | null) => void;
  /** The panels that open over the sheet («Focused» layout, and «Automatic» under
   *  1280 px). The two are independent: the tree on the left and the properties
   *  on the right can stay open together (collaudo of phase 2c, 10-12-2026). */
  overPanels: { tree: boolean; properties: boolean };
  toggleOverPanel: (p: "tree" | "properties") => void;
  closeOverPanels: () => void;

  /** La disposizione dei pannelli (31-10-2026): preferenza di questo browser. */
  disposizioneIde: DisposizioneIde;
  setDisposizioneIde: (d: DisposizioneIde) => void;

  /** The IDE style (14-11-2026, plan 2026-11-14-stile-sobrio): colourful as
   *  always, or sober with three colours per variant. A preference of this browser. */
  ideStyle: IdeStyle;
  soberColors: SoberColorSet;
  setIdeStyle: (style: IdeStyle) => void;
  setSoberColors: (colors: SoberColorSet) => void;

  /** Lingua CORRENTE dei contenuti di progetto (tabella lingue, T-40).
   *  Asse indipendente dalla lingua UI. "" = usa il default della tabella. */
  projectLang: string;
  setProjectLang: (code: string) => void;

  /** Lingua di ANTEPRIMA dell'editor: in quale lingua il canvas dell'IDE
   *  risolve i token degli oggetti. Impostata dal tab Lingue; "" = default
   *  della tabella. Indipendente da projectLang (lingua attiva del viewer). */
  editorPreviewLang: string;
  setEditorPreviewLang: (code: string) => void;

  setProject: (p: ProjectInfo) => void;
  setProjectLoadError: (msg: string | null) => void;
  updateProjectTags: (tags: TagDef[]) => void;
  /** I tipi struttura (Fase 2): li scrive la scheda «Tipi». */
  updateProjectTypes: (types: TypeDef[]) => void;
  updateProjectSources: (sources: SourceDef[]) => void;
  updateProjectLanguages: (languages: LanguageTable) => void;
  updateProjectAlarms: (alarms: AlarmDef[]) => void;
  updateProjectNotifications: (notifications: NotificationConfig | null) => void;
  updateProjectLdap: (ldap: import("@/api/client").LdapConfig | null) => void;
  updateProjectPageLayout: (pageLayout: PageLayoutConfig | null) => void;
  /** T-58 — il motore di rendering del progetto, cambiato dall'IDE. `null`
   *  toglie il campo: un progetto senza `target` è web. */
  updateProjectTarget: (target: ProjectTarget | null) => void;
  updateProjectFunctions: (functions: FunctionDef[]) => void;
  updateProjectCustomSymbols: (symbols: CustomSymbol[]) => void;
  setFaceplates: (faceplates: FaceplateDef[]) => void;
  /** Clears every project-scoped field (project, pages, custom symbols,
   *  faceplates, selection/history) back to "nothing loaded". Call this
   *  BEFORE switching `noActiveProject` in either direction, so the
   *  EditorShell never remounts showing the previous project's canvas
   *  while the new project's data is still in flight. */
  resetProjectState: () => void;

  // ── Function CRUD (project-level reusable Python). All mutations push to
  //    `past` for undo and need to be persisted with api.updateFunctions
  //    by the caller — the store keeps the project tree in memory only.
  addFunction: () => string;        // returns the new id
  duplicateFunction: (id: string) => string | null;
  updateFunction: (id: string, patch: Partial<FunctionDef>) => void;
  renameFunction: (id: string, name: string) => void;
  deleteFunction: (id: string) => void;
  selectFunction: (id: string | null) => void;
  selectScript: (id: string | null) => void;
  /** Uno script nuovo, aperto nell'editor; restituisce il suo id. */
  addScript: () => string;
  /** Le funzioni e gli script nati da un modello (L3, 10-11-2026): si
   *  aggiungono insieme, e si apre il primo. Le funzioni le persiste chi
   *  chiama, come per `addFunction`; gli script aspettano il Salva. */
  aggiungiDaModello: (nuovi: { funzioni: FunctionDef[]; script: GlobalScriptDef[] }) => void;
  /** Cambia uno script; con `patch.id` lo rinomina, e la selezione lo segue. */
  updateScript: (id: string, patch: Partial<GlobalScriptDef>) => void;
  deleteScript: (id: string) => void;
  /** La planimetria aperta nell'editor (29-10-2026): quando c'è, prende il
   *  posto del canvas come fa l'editor delle funzioni. */
  planimetriaAperta: string | null;
  apriPlanimetria: (id: string | null) => void;
  /** Goes up when floor plans are written outside their editor (a proposal of
   *  the assistant, at Save): the list in the left panel reads them again. */
  floorPlansRev: number;

  // Page management
  setPages: (pages: SynopticPage[], currentPageId?: string) => void;
  /** Una pagina nuova; `genitore` = nodo dell'albero sotto cui nasce (`null`/assente = radice). */
  addPage: (genitore?: string | null) => void;
  /** Una pagina di boot nuova (T-72): vuota, con la risoluzione di default. */
  addBootPage: () => void;
  /** Porta le pagine `ids` (sinottiche, cornici, di boot) alla misura `a`, con
   *  scala uniforme e centrata (`scala/scalaPagina.ts`): un passo di cronologia. */
  scalaProgetto: (ids: string[], a: Misura) => void;
  /** Una cornice nuova da un modello, aperta sul canvas (15-10-2026). */
  /** `misura`: quella con cui nasce; senza, la pagina aperta o il formato del
   *  progetto. */
  addCornice: (modello: ModelloCornice, misura?: { width: number; height: number }) => void;
  /** Un faceplate nuovo, aperto sul canvas come pagina (29-10-2026). */
  addFaceplate: () => void;
  /** Un faceplate predefinito personalizzato torna com'è nel runtime: il file
   *  del progetto si cancella subito (non passa dal Salva), e la pagina si
   *  rilegge. */
  ripristinaFaceplate: (pageId: string) => Promise<void>;
  /** La definizione intera scritta a mano (il pulsante JSON): riscrive la
   *  pagina-faceplate in un passo di cronologia. */
  applicaDefinizioneFaceplate: (pageId: string, def: FaceplateDef) => void;
  deletePage: (id: string) => void;
  renamePage: (id: string, name: string) => void;
  /** Una posizione su/giù fra i fratelli, nell'albero delle pagine. */
  reorderPage: (id: string, dir: "up" | "down") => void;
  /** Sposta una pagina (con i suoi figli) sotto `genitore` (`null` = radice) alla posizione
   *  `indice`. Rifiuta i cicli e le pagine di boot. Scrive l'albero sul server. */
  spostaPagina: (id: string, genitore: string | null, indice: number) => void;
  /** Sostituisce l'albero delle pagine (già valido: lo produce `pageTree`) e lo scrive sul
   *  server. Serve al trascinamento, che calcola da sé la posizione rispetto a una riga. */
  impostaAlberoPagine: (albero: PageTreeNode[]) => void;
  duplicatePage: (id: string) => void;
  /** Più pagine in un colpo solo: un solo passo di cronologia. */
  updatePagesProps: (patches: { id: string; patch: Partial<SynopticPage> }[]) => void;
  /** Moves the objects of the pages that use the frame from the recorded area
   *  to the area of now (`area_anchor`), in one history step. */
  adaptPagesToFrame: (framePageId: string) => void;
  /** Keeps the pages as they are and forgets the recorded area of the frame. */
  dismissFrameAdapt: (framePageId: string) => void;
  updatePageProps: (id: string, patch: Partial<Pick<SynopticPage, "name" | "background" | "background_dark" | "width" | "height" | "auto_rotate_skip" | "phone" | "zones" | "locked" | "cornice" | "cornice_testata" | "cornice_piede" | "finestra" | "finestra_parametri" | "faceplate_parametri">>) => void;
  updateGridCell: (pageId: string, objectId: string, cell: GridCell) => void;
  setSelectedCellRange: (range: { objectId: string; r1: number; c1: number; r2: number; c2: number } | null) => void;
  setSelectedSubCell: (sub: { objectId: string; row: number; col: number; path: ("a" | "b")[] } | null) => void;
  /** Merge an N×M range of cells into the top-left origin (rs/cs spans).
   *  Returns an error message if the range overlaps with another existing merge. */
  /** Errore restituito a chi chiama: una chiave `storeErr.*` da tradurre con `t(key, args)`. */
  mergeCellRange: (pageId: string, objectId: string, r1: number, c1: number, r2: number, c2: number) => { key: string; args?: Record<string, string | number> } | null;
  /** Reset rowspan/colspan on a previously-merged cell. */
  unmergeCell: (pageId: string, objectId: string, row: number, col: number) => void;
  /** Subdivide a cell or any sub-cell at the given path into 1×2 / 2×1.
   *  Empty path = cell level (migrates `child` to `sub.a`); non-empty path =
   *  recursive split of an existing sub-cell entry. */
  splitCell: (pageId: string, objectId: string, row: number, col: number, orientation: "rows" | "cols", path?: ("a" | "b")[]) => void;
  /** Remove the mini-grid at the given path. Empty path = cell level. */
  joinSplitCell: (pageId: string, objectId: string, row: number, col: number, path?: ("a" | "b")[]) => void;
  /** Update the `ratio` of the sub-grid at the given path during drag. */
  resizeSubBorder: (pageId: string, objectId: string, row: number, col: number, path: ("a" | "b")[], newRatio: number) => void;
  /** Patch fields of a sub-cell entry at the given path (bg_color, child, …).
   *  No-history per call: the panel coalesces edits via the existing interaction
   *  bracket only when needed; otherwise each save pushes one history entry. */
  updateSubCellAt: (pageId: string, objectId: string, row: number, col: number, path: ("a" | "b")[], patch: { bg_color?: string; bg_image?: string; visible?: boolean; visible_tag?: string; on_press_fn?: string; on_release_fn?: string; child?: SynopticObject; }) => void;
  setCurrentPage: (id: string) => void;
  setSelectedCell: (cell: { objectId: string; row: number; col: number } | null) => void;
  setSelectedCellChild: (cell: { objectId: string; row: number; col: number } | null) => void;

  // Object CRUD (operates on current page)
  selectObject: (id: string | null) => void;
  toggleSelection: (id: string) => void;
  selectMany: (ids: string[]) => void;
  clearSelection: () => void;
  /** Il gruppo aperto col doppio clic: lì un clic prende il singolo oggetto.
   *  Non si salva e non entra nell'undo (piano 2026-11-11-selezione-e-gruppi). */
  gruppoAperto: string | null;
  setGruppoAperto: (id: string | null) => void;
  addObject: (partial: Omit<SynopticObject, "id">) => void;
  /** Polilinea o tubo in disegno a clic (26-09-2026; il tubo dal 20-10-2026):
   *  `"nuova"` prima del primo clic, poi l'id dell'oggetto a cui i clic
   *  aggiungono punti; `null` = nessuno. */
  polilineaInDisegno: string | null;
  /** Che cosa sta nascendo: lo decide la palette, lo usa il primo clic. */
  tipoInDisegno: "polyline" | "pipe";
  setPolilineaInDisegno: (v: string | null, tipo?: "polyline" | "pipe") => void;
  /** `opts.separate` (13-12-2026, the presets of the gauge): the change is a
   *  step of its own in the history, never merged with the one before or after,
   *  with the label `opts.label`. */
  updateObject: (id: string, patch: Partial<SynopticObject>, opts?: ObjectEditOptions) => void;
  /** Cattura waypoint dal canvas (MOVIMENTO SU PERCORSO): id dell'oggetto in
   *  cattura, o null. Effimero, non persistito. */
  capturePathTarget: string | null;
  setCapturePathTarget: (id: string | null) => void;
  /** Toggle toolbar "Anteprima effetti": applica in editor blink/motion/
   *  bordo allarme/stale/flusso pipe/rotazioni. Effimero, default off. */
  previewEffects: boolean;
  setPreviewEffects: (on: boolean) => void;
  /** The symbol editor, open on a draft (plan 2026-11-18-editor-dei-simboli).
   *  Ephemeral and outside the page history: the editor keeps its own undo. */
  symbolEditor: SymbolEditorTarget | null;
  openSymbolEditor: (target: SymbolEditorTarget) => void;
  closeSymbolEditor: () => void;
  /** The project symbols (`project.simboli`) in memory; the caller saves them
   *  with `api.updateSimboli`. */
  updateProjectSimboli: (simboli: DescrizioneSimbolo[]) => void;
  /** Crocino sul canvas per il waypoint in focus nella tabella MOVIMENTO. */
  motionMarker: { x: number; y: number } | null;
  setMotionMarker: (pt: { x: number; y: number } | null) => void;
  /** T-53 — il tracciato del percorso di movimento si vede sul canvas, con i
   *  crocini trascinabili. **Acceso di default**: chi disegna un percorso lo
   *  vuole vedere; chi non ne ha non se ne accorge, perché senza punti non si
   *  disegna niente.
   *
   *  Effimero come `previewEffects` e non un campo dell'oggetto: è una
   *  preferenza di vista, non un dato del progetto — e un campo persistito
   *  farebbe scattare le guardie di schema e parità per niente. */
  mostraTracciato: boolean;
  setMostraTracciato: (on: boolean) => void;
  /** Il waypoint scelto sul canvas, quello che il tasto Canc elimina. */
  waypointScelto: WaypointScelto | null;
  setWaypointScelto: (w: WaypointScelto | null) => void;
  /** Il segmento scelto sul canvas, con il punto in cui si è cliccato: è lì
   *  che «Dividi qui» mette il punto nuovo. */
  segmentoScelto: SegmentoScelto | null;
  setSegmentoScelto: (sg: SegmentoScelto | null) => void;
  updateObjects: (ids: string[], patch: Partial<SynopticObject>, opts?: ObjectEditOptions) => void;
  duplicateObject: (id: string) => void;
  duplicateSelection: () => void;
  deleteObject: (id: string) => void;
  deleteSelection: () => void;
  /** Gli oggetti selezionati diventano un oggetto solo, al posto del primo
   *  («Crea faceplate dalla selezione», 25-10-2026). Un passo di cronologia. */
  sostituisciSelezione: (nuovo: SynopticObject, paginaNuova?: SynopticPage) => void;
  reorderObject: (id: string, dir: "front" | "forward" | "backward" | "back") => void;

  // Clipboard
  copySelection: () => void;
  pasteClipboard: () => void;
  /** F8.2 — copia stile: memorizza i campi di stile dell'oggetto indicato
   *  (o del primo selezionato) e li applica alla selezione corrente. */
  copyStyle: (objectId?: string) => void;
  applyStyle: () => void;
  styleClipboard: Partial<SynopticObject> | null;
  setClipboard: (objs: SynopticObject[], sourcePageId?: string | null) => void;

  // Alignment & distribution (multi-select)
  alignSelection: (mode: AlignMode) => void;

  // Undo / redo
  undo: () => void;
  redo: () => void;
  canUndo: () => boolean;
  canRedo: () => boolean;
  jumpToPast: (index: number) => void;
  jumpToFuture: (index: number) => void;

  /**
   * Bracketed interaction (drag, resize, etc.). Captures the pre-state in
   * a single history entry on `begin`, then suspends per-mutation history
   * pushes until `end`. Without this, a 200 px drag turns into 200 undo
   * steps because `updateObject` pushes on every pixel.
   */
  beginInteraction: (label: string, labelArgs?: HistoryEntry["labelArgs"]) => void;
  endInteraction: () => void;

  /** Applica una proposta dell'assistente come **una sola** transazione.
   *
   *  È il pezzo che tiene insieme le due metà del progetto. Le pagine stanno
   *  nella history e aspettano Salva; tag, sorgenti e allarmi no — ConfigView
   *  li scrive su disco subito, con il proprio Salva. Una proposta che tocca
   *  entrambe (un bottone MQTT è una sorgente, un tag e un oggetto) applicata
   *  per metà, e annullata per metà, è peggio di una non applicata.
   *
   *  Qui invece: un solo passo di history che porta anche il progetto, e le
   *  sezioni toccate registrate in `pendingSections` — così niente raggiunge
   *  il disco finché nessuno preme Salva, e Salva le scrive tutte insieme. */
  applyAiProposal: (p: AiProposta) => Promise<EsitoProposta>;

  // Object grouping (UI-only, no canvas effect)
  groupObjects: (ids: string[], name?: string) => void;
  ungroupObjects: (groupId: string) => void;
  renameGroup: (groupId: string, name: string) => void;
  moveObjectToGroup: (objId: string, groupId: string | null) => void;
  /** Reorder an object in the page array next to another object, inheriting its group_id. */
  moveObjectAdjacent: (objId: string, targetId: string, place: "before" | "after") => void;
  /** Append an object at the end of a group (or to the ungrouped tail when null). */
  moveObjectToGroupEnd: (objId: string, groupId: string | null) => void;
  /** Reorder a group next to another group. Target null = end of list. */
  moveGroupAdjacent: (groupId: string, targetGroupId: string | null, place: "before" | "after") => void;

  // Tag values from WebSocket
  updateTagValue: (id: string, state: TagState) => void;
  /** Più valori in una scrittura sola: è la strada del socket dei tag, una
   *  volta per fotogramma (`ws/coalescenza.ts`). Una voce con valore, qualità
   *  **e** timestamp uguali a quelli nello store si scarta e l'oggetto resta lo
   *  stesso; il timestamp conta perché serve allo stale e alla colonna «time»
   *  delle tabelle. Se non cambia niente, lo store non avvisa nessuno. È
   *  un'unione: i tag che non sono fra le voci restano come sono. */
  applicaValori: (voci: ReadonlyMap<string, TagState>) => void;

  // Alarms
  setAlarms: (list: AlarmState[]) => void;
  updateAlarm: (state: AlarmState) => void;

  // Logs
  setLogs: (list: LogEvent[]) => void;
  appendLog: (ev: LogEvent) => void;
  /** Più righe in un colpo solo: un `set`, un ridisegno (`ws/versaLog.ts`). */
  appendLogs: (evs: LogEvent[]) => void;
  clearLogs: () => void;
  /** Azzera la spia: il log è stato guardato. */
  segnaLogVisti: () => void;

  // Canvas settings
  setGridSize: (size: number) => void;
  setSnapEnabled: (enabled: boolean) => void;
  setGridColor: (color: string) => void;

  // App-level navigation (allows cross-view navigation, e.g. LeftPanel → ConfigView)
  appMode: AppMode;
  configTab: AppConfigTab;
  setAppMode: (mode: AppMode) => void;
  setConfigTab: (tab: AppConfigTab) => void;
  /** L'elemento scelto dentro la scheda (una sorgente, un faceplate, un
   *  utente…): le foglie di secondo livello dell'albero ⚙. `null` = la scheda
   *  intera, come prima del 24-09-2026. */
  configFocus: string | null;
  setConfigFocus: (focus: string | null) => void;
  navigateToConfig: (tab: AppConfigTab, focus?: string | null) => void;
  /** Gli elementi che le schede con un elenco pubblicano **dalla loro bozza**,
   *  così l'albero mostra anche una sorgente aggiunta e non ancora salvata.
   *  Assente finché la scheda non è mai stata aperta: l'albero legge allora il
   *  progetto (vedi `editor/AlberoConfigurazione.tsx`). */
  elenchiConfig: Partial<Record<AppConfigTab, VoceElencoConfig[]>>;
  pubblicaElencoConfig: (tab: AppConfigTab, voci: VoceElencoConfig[]) => void;

  // Kiosk auto-rotate
  autoRotate: boolean;
  autoRotateIntervalS: number;
  setAutoRotate: (v: boolean) => void;
  setAutoRotateIntervalS: (v: number) => void;

  /** Il runtime gira da un checkout del repo? (Q51)
   *
   *  `null` finché non si sa: fino ad allora la UI di sviluppo **non** si
   *  disegna, così non lampeggia comparendo e sparendo. Era uno `useState`
   *  privato di `RuntimeConnectionTab`; dal 25-09-2026 sta qui perché lo
   *  legge anche l'albero, che deve decidere se mostrare il sotto-ramo
   *  «Sviluppatore» — e su un'installazione di un cliente quel ramo non deve
   *  comparire affatto. */
  repoDisponibile: boolean | null;
  setRepoDisponibile: (v: boolean) => void;

  // Remote runtime bridge (relay via /ws/remote/*)
  remoteConnected: boolean;
  /** Il DEBUG del dispositivo collegato nel log (18-10-2026): solo per
   *  l'amministratore di piattaforma, che lo accende dal cassetto log. Il relay
   *  ricontrolla chi chiede. */
  logDispositivoDebug: boolean;
  setLogDispositivoDebug: (v: boolean) => void;
  remoteUrl: string | null;
  /** Falso quando il collegamento c'è ma la sessione col pannello non vale più
   *  (28-10-2026). Lo dice `GET /api/remote/status` col campo `autenticato`.
   *  Viveva solo dentro la scheda Connessione, cioè in un posto dove si va
   *  apposta: in barra il pallino restava verde mentre niente funzionava. */
  remoteAutenticato: boolean;
  /** False when the connected panel is out of the cloud tunnel now (no
   *  network, or off; 21-12-2026). The target stays: the panel comes back by
   *  itself. Before, the status bar and the Connection tab said «Connected»
   *  while the gateway answered «not connected». */
  remoteReachable: boolean;
  setRemoteConnected: (connected: boolean, url?: string | null) => void;
  setRemoteAutenticato: (v: boolean) => void;
  setRemoteReachable: (v: boolean) => void;
  remoteDeployStatus: "idle" | "syncing" | "ok" | "error";
  /** Perché l'ultimo deploy è fallito, per il tooltip della testata. */
  remoteDeployErrore: string | null;
  /** The deploy that followed the last save, for the save bar (collaudo of
   *  the dev.52, 18-12-2026): `null` = none followed it. */
  deployDopoSalvataggio: EsitoDeploySalvataggio;
  /** The users that the last deploy did not bring, because «Replace users
   *  too» was off and they differ on the panel (19-12-2026): the bar offers
   *  «Invia solo gli utenti». `null` = nothing to say. */
  utentiNonInviati: string[] | null;
  /** Deploy automatico a ogni salvataggio (26-09-2026: interruttore della
   *  testata, ricordato nel browser; acceso di default, com'era prima). */
  deployAlSalvataggio: boolean;
  setDeployAlSalvataggio: (v: boolean) => void;
  /** Deploy su comando: `completo` porta anche utenti e segreti (col 428 da
   *  confermare se il progetto non ha utenti); altrimenti solo il progetto. */
  /** `modo`: `"ask"` opens the choice between the hot deploy and the deploy
   *  with a restart (the header button, 13-12-2026); absent = restart. */
  deployOra: (completo: boolean, modo?: DeployMode | "ask") => Promise<void>;
}

const first = makePage("Page 1");

// Hydrate persisted auth at module load time so api.client picks up the
// token before the first network request fires.
const persisted = readPersistedAuth();
if (persisted) setAuthToken(persisted.token);

/** Pending timeout that flips `saveStatus` back from "ok" to "idle". */
let saveOkTimer: number | null = null;

const RULERS_KEY = "hmi.canvas.showRulers";
/** Rulers default to visible; only an explicit "0" hides them. */
function readShowRulers(): boolean {
  try { return localStorage.getItem(RULERS_KEY) !== "0"; }
  catch { return true; }
}

const errText = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** The history follows a tag rename (plan 2026-11-27-cambio-di-nome-del-progetto,
 *  part C). A runtime older than the route answers 404: then the rename stays
 *  as it was before, without the history, and only the console says so. */
export async function followTagRenameInHistory(from: string, to: string): Promise<TagRename | null> {
  try {
    return (await api.addTagRename(from, to)).rename;
  } catch (err) {
    if (/: 404\b/.test(errText(err))) {
      console.warn(`tag rename ${from} -> ${to}: the runtime has no /api/project/tag-renames, the history does not follow`);
      return null;
    }
    throw err;
  }
}

/**
 * After a successful save, push the project to the connected remote runtime.
 * Fire-and-forget: the header Deploy button reflects `remoteDeployStatus`.
 *
 * **Non porta gli utenti** (`replaceUsers: false`), a differenza del pulsante
 * Deploy. Decisione del maintainer dell'11-09-2026: cambiare chi accede a un
 * pannello resta un gesto voluto, non l'effetto di un salvataggio. E c'è un
 * motivo pratico: un progetto senza utenti farebbe rispondere 428 al server
 * («conferma che il pannello resti senza password»), conferma che qui nessuno
 * può dare — ogni salvataggio finirebbe col pallino rosso.
 */
function autoDeployIfConnected() {
  const { remoteConnected, deployAlSalvataggio, remoteDeployStatus } = useAppStore.getState();
  if (!remoteConnected || !deployAlSalvataggio || saltaDeployAutomatico > 0) return;
  // A deploy is running (an explicit one, or the one of a save before): this
  // save waits for it and goes after, once. Started alongside, it took 409
  // and its error covered the other's (review of the rc.30).
  useAppStore.setState({ deployDopoSalvataggio: "in-corso" });
  if (remoteDeployStatus === "syncing") { deployDopo = true; return; }
  // The deploy on save is always hot (13-12-2026): a save does not stop the
  // plant. When the hot deploy is not possible, the panel changes nothing and
  // the bar says why.
  void eseguiDeploy(false, "hot", true);
}

/** A save came while a deploy was running: one deploy on save follows it. */
let deployDopo = false;

/** Dove si ricorda l'interruttore «deploy al salvataggio». */
const CHIAVE_DEPLOY_AL_SALVATAGGIO = "hmi.deploy.alSalvataggio";
/** Non-zero while an explicit deploy saves first (`saveBeforeDeploy`): that
 *  save, and one already running, must not start the deploy on save too — two
 *  deploys started, the explicit one got 409 and the automatic one opened its
 *  confirmations (test of the rc.29, 23-11-2026). A counter, so two holders
 *  don't release each other. */
let saltaDeployAutomatico = 0;

/** The `saveAll` running now, if any: a second caller waits for it instead of
 *  starting another save alongside. */
let saveInFlight: Promise<void> | null = null;

/** The sections of the two drafts the store holds (`tagsDraft`, `typesDraft`). */
const TAGS_SECTION = "tags";
const TYPES_SECTION = "types";

function withoutDraftSections(p: Record<string, () => Promise<void>>): Record<string, () => Promise<void>> {
  const next = { ...p };
  delete next[TAGS_SECTION];
  delete next[TYPES_SECTION];
  return next;
}

/** The order of the pending sections at the Save: the alarms first (a
 *  section of project.yaml is refused while an alarm in the old format is on
 *  disk), then the types, then the variables (an instance names its type),
 *  then the others. The Protocols tab writes after the variables: it adds the
 *  variable of a catalogue import on top of the saved ones (09-12-2026). */
export function sectionRank(key: string): number {
  if (key === "alarms") return 0;
  if (key === TYPES_SECTION) return 1;
  if (key === TAGS_SECTION) return 2;
  return 3;
}

/** Resolves when no save is running; `true` if it had to wait for one. The
 *  running `saveAll` itself is awaited — its sections call `markSaveOk` one by
 *  one, so `saveStatus` leaves "saving" before the save is over; the status is
 *  only the fallback for the other writers (tag and image renames). */
async function saveSettled(): Promise<boolean> {
  if (saveInFlight) {
    await saveInFlight;
    return true;
  }
  if (useAppStore.getState().saveStatus !== "saving") return false;
  return new Promise((resolve) => {
    const stop = useAppStore.subscribe((s) => {
      if (s.saveStatus !== "saving") { stop(); resolve(true); }
    });
  });
}

/** After a deploy without the users: the panel compares, and the users that
 *  differ go in `utentiNonInviati` for the bar. A panel older than the
 *  comparison, or an error: nothing to say. */
export async function segnaUtentiNonInviati(): Promise<void> {
  try {
    const r = await api.compareUsersWithRuntime();
    const nomi = r.supported ? r.users.map((u) => u.username) : [];
    useAppStore.setState({ utentiNonInviati: nomi.length > 0 ? nomi : null });
  } catch {
    useAppStore.setState({ utentiNonInviati: null });
  }
}

// I testi e la catena delle conferme dopo un 428 stanno in `conferme428.ts`,
// un posto solo per i tre percorsi di deploy (F2, 05-11-2026).
export { testoSostituzione, testoSimboliMancanti } from "./conferme428";

/** L'unico punto che manda il progetto al runtime connesso (26-09-2026).
 *  - progetto (`completo = false`, pulsante «Invia ora» e salvataggio):
 *    niente utenti né segreti — il dispositivo tiene i suoi;
 *  - completo («Utenti e segreti»): progetto, utenti e segreti; se il
 *    progetto non ha utenti il server risponde 428 e chi guarda decide.
 *  Il registro in streaming si legge fino in fondo: l'ultima riga che inizia
 *  con ✗ è il motivo, e finisce nel tooltip della testata. */
async function eseguiDeploy(completo: boolean, modo: DeployMode = "restart", alSalvataggio = false): Promise<void> {
  useAppStore.setState({ remoteDeployStatus: "syncing", remoteDeployErrore: null, deployDopoSalvataggio: "in-corso", utentiNonInviati: null });
  let errore: string | null = null;
  try {
    let conferme = NESSUNA_CONFERMA;
    let res: Response;
    // Il server chiede una conferma alla volta (428): si chiede a chi guarda e
    // si rifà la richiesta coi flag già dati, finché non ne chiede più.
    for (;;) {
      res = await api.deployToRuntime({ replaceUsers: completo, conSegreti: completo, ...conferme, mode: modo });
      if (res.status !== 428) break;
      // A deploy started by a save asks too, the same question as the button
      // (decision of the maintainer, 24-11-2026): «no» stops it, nothing
      // touched. In rc.29 it stopped without asking, because two deploys ran
      // together and the question of one looked like the other's; now a save
      // during a deploy waits for it (`deployDopo`).
      const dati = await res.clone().json().catch(() => ({}));
      // A block (not a question) on a deploy started by a save: no window
      // (collaudo of the dev.52, 18-12-2026: the same window at every Save).
      // The save bar and the chip next to Deploy say it once, with the way.
      const blocco = alSalvataggio ? bloccoDeploy(dati) : null;
      if (blocco) { errore = blocco; break; }
      const esito = await confermaDopo428(dati, conferme);
      if (esito.tipo === "riprova") { conferme = esito.conferme; continue; }
      if (esito.tipo === "annullato") {
        useAppStore.setState({ remoteDeployStatus: "idle", deployDopoSalvataggio: "fermo" });
        return;
      }
      if (esito.tipo === "serve-admin") {
        useAppStore.setState({
          remoteDeployStatus: "error",
          remoteDeployErrore: i18n.t("abbinamento.serveAdminBreve"),
          deployDopoSalvataggio: "errore",
        });
        return;
      }
      break; // un 428 che non chiede niente: è l'errore qui sotto
    }
    // `errore` already set: a block of a deploy on save, said above.
    if (errore === null && (!res.ok || !res.body)) {
      errore = (await res.text().catch(() => "")).trim() || `${res.status} ${res.statusText}`;
    } else if (errore === null && res.body) {
      const rdr = res.body.getReader();
      const dec = new TextDecoder();
      let testo = "";
      for (;;) { const { done, value } = await rdr.read(); if (done) break; testo += dec.decode(value, { stream: true }); }
      const falliti = testo.split("\n").filter((l) => l.startsWith("✗"));
      if (falliti.length) errore = falliti[falliti.length - 1].slice(1).trim();
    }
  } catch (e) {
    errore = errText(e);
  }
  useAppStore.setState({
    remoteDeployStatus: errore ? "error" : "ok",
    remoteDeployErrore: errore,
    deployDopoSalvataggio: errore ? "errore" : "ok",
  });
  // A deploy without the users (19-12-2026, anomaly A1 of the collaudo on the
  // TC620): it said «done», and a change to the users stayed in the IDE.
  if (!errore && !completo) void segnaUtentiNonInviati();
  // A save that came meanwhile goes now, once.
  if (deployDopo) { deployDopo = false; autoDeployIfConnected(); }
  // **Un errore non si auto-cancella** (20-10-2026). Fino a oggi «Sync err.»
  // tornava «Deploy» dopo otto secondi, e il motivo viveva solo nel `title` del
  // pulsante: per leggerlo bisognava passarci sopra col mouse entro quegli otto
  // secondi, sapendo già che c'era qualcosa da leggere. È il motivo per cui il
  // deploy che fallisce dopo il primo è stato «curato» tre volte senza che
  // nessuno vedesse mai la riga vera. L'esito buono invece sparisce da solo:
  // una conferma che resta è rumore.
  if (!errore) {
    setTimeout(() => {
      if (useAppStore.getState().remoteDeployStatus === "ok") useAppStore.setState({ remoteDeployStatus: "idle" });
    }, 3000);
  }
}

/**
 * True when anything is unsaved: the canvas has moved away from the revision
 * that was last persisted, or some section holds a draft. Returns a boolean
 * (not an object), so it is safe with zustand's default equality check.
 */
/** I punti di un tubo o di una polilinea spostati di `d` su entrambi gli assi:
 *  duplica e incolla spostavano solo `x/y/x2/y2`, e la copia di un tubo
 *  finiva disegnata esattamente sopra l'originale (26-09-2026). */
function spostaPunti(punti: PipePoint[] | undefined, d: number): PipePoint[] | undefined {
  return punti && d !== 0 ? punti.map((p) => ({ x: p.x + d, y: p.y + d })) : punti;
}

/** How many parts wait for a save: the pages count as one, then each tab with
 *  a draft, the page tree and the scripts. For «3 unsaved changes» (phase 2c). */
export const selectDirtyCount = (s: AppState): number =>
  (s.pagesRev !== s.savedPagesRev ? 1 : 0)
  + Object.keys(s.pendingSections).length
  + (alberoCambiato(s) ? 1 : 0)
  + (scriptCambiati(s) ? 1 : 0);

export const selectIsDirty = (s: AppState) =>
  s.pagesRev !== s.savedPagesRev
  || Object.keys(s.pendingSections).length > 0
  || alberoCambiato(s)
  || scriptCambiati(s);

/** Gli script in memoria differiscono da quelli su disco? Dall'08-11-2026 si
 *  modificano nell'editor della logica, come le funzioni, e li scrive il Salva
 *  unico — non più una bozza della loro scheda. */
export function scriptCambiati(s: Pick<AppState, "savedGlobalScripts" | "project">): boolean {
  return s.savedGlobalScripts !== null && JSON.stringify(s.project?.global_scripts ?? []) !== s.savedGlobalScripts;
}

/** L'albero in memoria differisce da quello sul server?
 *
 *  Un confronto sul JSON e non un contatore di revisione come per le pagine:
 *  l'albero torna indietro con l'annulla, e un contatore direbbe «cambiato»
 *  anche dopo che Ctrl+Z l'ha rimesso esattamente com'era. Sono poche decine
 *  di nodi, quindi il costo non si vede. */
export function alberoCambiato(s: AppState): boolean {
  if (s.savedPageTree === null) return false;
  return JSON.stringify(s.project?.page_layout?.page_tree ?? [])
    !== JSON.stringify(s.savedPageTree);
}

/** Le pagine nell'ordine dell'albero delle pagine (`page_layout.page_tree`), con le
 *  pagine di boot in coda. Ritorna lo stesso array se l'ordine è già quello, per non
 *  far ridisegnare chi lo legge senza motivo. */
function conOrdineAlbero<T extends SynopticPage>(pages: readonly T[], layout: PageLayoutConfig | null | undefined): T[] {
  const ordinate = [...ordinaPagine(paginePerNavigazione(pages), layout?.page_tree), ...pagineSpeciali(pages)];
  const uguale = ordinate.length === pages.length && ordinate.every((p, i) => p === pages[i]);
  return uguale ? (pages as T[]) : ordinate;
}

/** L'albero riconciliato con le pagine sinottiche di adesso. */
function alberoDi(pages: readonly SynopticPage[], layout: PageLayoutConfig | null | undefined) {
  return riconcilia(layout?.page_tree, paginePerNavigazione(pages).map((p) => p.id));
}

/** Cosa cambia in `set` per rimettere l'albero di una voce di cronologia:
 *  niente se la voce non lo porta. Le pagine si riordinano di conseguenza,
 *  perché l'ordine dell'array è quello dell'albero (`conOrdineAlbero`). */
/** L'albero e le funzioni che la voce porta, sopra il progetto di adesso. */
function ripristinaVoce(
  voce: HistoryEntry,
): { project?: ProjectInfo | null; pages?: SynopticPage[] } {
  const albero = ripristinaAlbero(voce);
  if (voce.functions === undefined) return albero;
  const base = albero.project ?? useAppStore.getState().project;
  return base ? { ...albero, project: { ...base, functions: voce.functions } } : albero;
}

function ripristinaAlbero(
  voce: HistoryEntry,
): { project?: ProjectInfo | null; pages?: SynopticPage[] } {
  if (voce.pageTree === undefined) return {};
  const s = useAppStore.getState();
  if (!s.project) return {};
  const page_layout = {
    ...(s.project.page_layout ?? { size_mode: "fixed" as const }),
    page_tree: voce.pageTree,
  };
  return {
    project: { ...s.project, page_layout },
    pages: conOrdineAlbero(voce.pages, page_layout),
  };
}

/** Quanto a lungo modifiche consecutive allo stesso campo restano una voce
 *  sola di annulla: la pausa di chi smette di scrivere, non di chi pensa. */
export const UNIONE_MS = 1500;

/** How a change of the properties panel goes in the history. */
export interface ObjectEditOptions {
  /** A step of its own: never merged with the step before or after. */
  separate?: boolean;
  /** The label of the step (an i18n key of `history.*`). */
  label?: string;
}

/** La chiave di unione di una modifica: chi, dove e quali campi. */
const chiaveUnione = (...parti: unknown[]) => JSON.stringify(parti);

export const useAppStore = create<AppState>((set, get) => {
  // Suspend per-mutation history pushes while > 0. Lets a drag/resize
  // capture one history entry up front (at beginInteraction) instead of
  // one per pixel.
  let interactionDepth = 0;
  /** L'ultima voce spinta con una chiave di unione: vedi `pushHistory`. */
  let ultimaUnione: { chiave: string; quando: number; rev: number } | null = null;

  /** Etichetta (chiave + argomenti) da ricopiare sulla controparte di undo/redo. */
  const etichetta = (e?: HistoryEntry) =>
    e ? { label: e.label, labelArgs: e.labelArgs } : { label: "history.edit" };

  /**
   * Push a labeled snapshot of the current `pages` onto the history stack
   * before applying a mutation. Clears the redo stack. Capped at HISTORY_LIMIT.
   * Becomes a no-op while inside a bracketed interaction.
   */
  const pushHistory = (label: string, labelArgs?: HistoryEntry["labelArgs"], unione?: string) => {
    if (interactionDepth > 0) return;
    const { pages, past, pagesRev, future } = get();
    const ora = Date.now();
    // La stessa modifica che continua (31-10-2026): scrivere in un campo del
    // pannello proprietà spingeva una voce per tasto, e Ctrl+Z toglieva una
    // lettera alla volta. Se la voce in cima è nata dalla stessa `unione`
    // (stesso campo dello stesso oggetto), da meno di `UNIONE_MS` e nient'altro
    // ha toccato le pagine nel frattempo, si tiene quella: annullando si torna
    // a prima della raffica. `pagesRev` sale comunque, così il controllo
    // «non salvato» resta vero anche se si è salvato a metà.
    if (unione && ultimaUnione && ultimaUnione.chiave === unione && ultimaUnione.rev === pagesRev
        && ora - ultimaUnione.quando < UNIONE_MS && future.length === 0 && past.length > 0) {
      ultimaUnione = { chiave: unione, quando: ora, rev: pagesRev + 1 };
      set({ pagesRev: pagesRev + 1 });
      return;
    }
    const entry: HistoryEntry = { pages: clonePages(pages), label, labelArgs, rev: pagesRev };
    const trimmed = past.length >= HISTORY_LIMIT
      ? past.slice(past.length - HISTORY_LIMIT + 1)
      : past;
    ultimaUnione = unione ? { chiave: unione, quando: ora, rev: pagesRev + 1 } : null;
    set({ past: [...trimmed, entry], future: [], pagesRev: pagesRev + 1 });
  };

  /** Spinge una voce di cronologia che porta l'albero **di adesso**, cioè
   *  quello da ripristinare annullando. Da chiamare PRIMA di cambiarlo.
   *
   *  Passo 4 del piano di stabilizzazione: fino al 23-09-2026 l'albero si
   *  scriveva da solo sul server 300 ms dopo l'ultimo trascinamento, fuori
   *  dalla cronologia e fuori dal Salva. Tre conseguenze, tutte viste: Ctrl+Z
   *  non annullava uno spostamento, una pagina appena creata e mai salvata era
   *  già nell'albero sul server, e il viewer poteva leggere un ordine che
   *  nominava pagine che non esistevano ancora. */
  const pushHistoryAlbero = (label: string) => {
    if (interactionDepth > 0) return;
    const { pages, past, pagesRev, project } = get();
    const entry: HistoryEntry = {
      pages: clonePages(pages),
      label,
      rev: pagesRev,
      pageTree: project?.page_layout?.page_tree ?? [],
    };
    const trimmed = past.length >= HISTORY_LIMIT
      ? past.slice(past.length - HISTORY_LIMIT + 1)
      : past;
    set({ past: [...trimmed, entry], future: [], pagesRev: pagesRev + 1 });
  };

  /** Force-push a history entry even mid-interaction; used by begin.
   *  `project` va passato solo dalle transazioni dell'assistente — vedi il
   *  commento su `HistoryEntry.project`. */
  const pushHistoryUnconditional = (label: string, project?: ProjectInfo | null, labelArgs?: HistoryEntry["labelArgs"]) => {
    const { pages, past, pagesRev } = get();
    const entry: HistoryEntry = { pages: clonePages(pages), label, labelArgs, rev: pagesRev };
    if (project !== undefined) entry.project = project;
    const trimmed = past.length >= HISTORY_LIMIT
      ? past.slice(past.length - HISTORY_LIMIT + 1)
      : past;
    set({ past: [...trimmed, entry], future: [], pagesRev: pagesRev + 1 });
  };

  /** Helper: object id → page id (current page only). */
  const findObj = (id: string): SynopticObject | undefined => {
    const { pages, currentPageId } = get();
    return pages.find((p) => p.id === currentPageId)?.objects.find((o) => o.id === id);
  };

  return {
    authToken: persisted?.token ?? null,
    authUser:  persisted?.username ?? null,
    authRole:  isRole(persisted?.role) ? (persisted!.role as Role) : null,
    authProfilo: null,
    expiresAtMs: persisted?.expires_at_ms ?? null,
    mustChangePassword: persisted?.must_change_password === true,
    noActiveProject: false,
    reAuthNeeded: false,
    progettoHaUtenti: null,

    project: null,
    projectLoadError: null,
    customSymbols: [],
    faceplates: [],
    pages: [first],
    currentPageId: first.id,
    gruppoAperto: null,
    selectedObjectId: null,
    selectedObjectIds: [],
    selectedFunctionId: null,
    selectedScriptId: null,
    savedGlobalScripts: null,
    planimetriaAperta: null,
    floorPlansRev: 0,
    selectedCell: null,
    selectedPipeLabel: null,
    setSelectedPipeLabel: (l) => set({ selectedPipeLabel: l }),
    selectedCellChild: null,
    selectedCellRange: null,
    selectedSubCell: null,
    past: [],
    future: [],
    clipboard: [],
    clipboardSourcePageId: null,
    styleClipboard: null,
    tagValues: {},
    alarms: {},
    logs: [],
    logNonVisti: { errori: 0, avvisi: 0, primoErroreTs: null, primoAvvisoTs: null },
    gridSize: 10,
    snapEnabled: true,
    gridColor: "#1e293b" /* fixed-colour */,
    showRulers: readShowRulers(),
    saveStatus: "idle",
    saveConflict: false,
    setSaveConflict: (v: boolean) => set({ saveConflict: v }),
    lockReadOnly: null,
    setLockReadOnly: (h) => set({ lockReadOnly: h }),
    saveError: null,
    pagesRev: 0,
    savedPagesRev: 0,
    savedPageTree: null,
    persistedPageNames: [],
    bootPng: {},
    bootPngFirme: {},
    frameAreaBaseline: {},
    faceplateFirme: {},
    anteprimaFirma: null,
    pendingSections: {},
    tagInAttesa: [],
    catalogImports: [],
    tagsDraft: null,
    typesDraft: null,
    allarmeInAttesa: null,
    inibizioneInAttesa: null,
    ultimiTagCreati: [],
    rilieviProgetto: [],

    setAuth: (token, username, role, mustChangePassword = false, expiresAtMs) => {
      setAuthToken(token);
      writePersistedAuth({ token, username, role, must_change_password: mustChangePassword, expires_at_ms: expiresAtMs });
      // E spento anche qui: una sessione appena ottenuta non puo essere
      // scaduta, qualunque cosa sia successa un istante prima.
      set({ authToken: token, authUser: username, authRole: role, mustChangePassword, expiresAtMs: expiresAtMs ?? null, reAuthNeeded: false });
    },

    setExpiresAtMs: (ms) => {
      const { authToken, authUser, authRole, mustChangePassword } = get();
      if (authToken && authUser && authRole) {
        writePersistedAuth({ token: authToken, username: authUser, role: authRole, must_change_password: mustChangePassword, expires_at_ms: ms });
      }
      set({ expiresAtMs: ms });
    },

    sessioneDalGateway: null,
    setSessioneDalGateway: (v) => set({ sessioneDalGateway: v }),

    setReAuthNeeded: (v) => set({ reAuthNeeded: v }),
    setProgettoHaUtenti: (v) => set({ progettoHaUtenti: v }),
    setAuthProfilo: (p) => set({ authProfilo: p }),

    setMustChangePassword: (flag) => {
      const { authToken, authUser, authRole, expiresAtMs } = get();
      if (authToken && authUser && authRole) {
        writePersistedAuth({
          token: authToken,
          username: authUser,
          role: authRole,
          must_change_password: flag,
          expires_at_ms: expiresAtMs ?? undefined,
        });
      }
      set({ mustChangePassword: flag });
    },

    clearAuth: () => {
      setAuthToken(null);
      writePersistedAuth(null);
      // `reAuthNeeded` va spento qui, e non sopravvivere al logout.
      //
      // Un 401 in volo mentre si esce — una richiesta partita prima che il
      // server invalidasse il token — accende il modale «sessione scaduta»
      // mentre `authToken` c'e ancora. Nessuno lo spegneva piu: restava
      // acceso attraverso il logout e ricompariva **subito dopo il login
      // successivo**, su una sessione nuova di zecca. Segnalato dal
      // maintainer il 07-10-2026.
      set({ authToken: null, authUser: null, authRole: null, expiresAtMs: null, mustChangePassword: false, reAuthNeeded: false, sessioneDalGateway: null });
    },

    setNoActiveProject: (flag) => set({ noActiveProject: flag }),

    themeMode: getStoredMode(),
    setThemeMode: (m) => { applyAppearance(m); set({ themeMode: m }); },

    misuraIcone: misuraIconeSalvata(),
    setMisuraIcone: (px) => {
      try { localStorage.setItem(CHIAVE_MISURA_ICONE, String(px)); } catch { /* storage non disponibile */ }
      set({ misuraIcone: px });
    },

    barraStato: barraStatoSalvata(),
    setBarraStato: (on) => {
      try { localStorage.setItem(CHIAVE_BARRA_STATO, on ? "1" : "0"); } catch { /* storage non disponibile */ }
      set({ barraStato: on });
    },
    ultimoSalvataggioMs: null,
    puntatoreFoglio: null,
    setPuntatoreFoglio: (p) => {
      const q = get().puntatoreFoglio;
      if (p === q || (p && q && p.x === q.x && p.y === q.y)) return;
      set({ puntatoreFoglio: p });
    },
    overPanels: { tree: false, properties: false },
    toggleOverPanel: (p) => set((s) => ({ overPanels: { ...s.overPanels, [p]: !s.overPanels[p] } })),
    closeOverPanels: () => set({ overPanels: { tree: false, properties: false } }),

    disposizioneIde: disposizioneSalvata(),
    setDisposizioneIde: (d) => {
      try { localStorage.setItem(CHIAVE_DISPOSIZIONE, d); } catch { /* storage non disponibile */ }
      set({ disposizioneIde: d });
    },

    ideStyle: getStoredStyle(),
    soberColors: getStoredSoberColors(),
    setIdeStyle: (style) => {
      storeIdeStyle(style, get().soberColors);
      set({ ideStyle: style });
      applyAppearance(get().themeMode);
    },
    setSoberColors: (colors) => {
      storeIdeStyle(get().ideStyle, colors);
      set({ soberColors: colors });
      applyAppearance(get().themeMode);
    },

    projectLang: getStoredProjectLang(),
    setProjectLang: (code) => { setStoredProjectLang(code); set({ projectLang: code }); },

    editorPreviewLang: getStoredEditorPreviewLang(),
    setEditorPreviewLang: (code) => { setStoredEditorPreviewLang(code); set({ editorPreviewLang: code }); },

    setProject: (project) => {
      // Lo stile dei simboli lo legge `coloreEffettivo`, che non passa dallo store.
      impostaStileProgetto(project.symbol_style);
      return set((s) => ({
        project,
        projectLoadError: null,
        // A draft of another project goes: its changes are not for this one
        // (the rule of `useSezioneSincronizzata`).
        ...(s.project?.meta?.name !== project.meta?.name && (s.tagsDraft || s.typesDraft)
          ? { tagsDraft: null, typesDraft: null, pendingSections: withoutDraftSections(s.pendingSections) }
          : {}),
        customSymbols: project.custom_symbols ?? [],
        pages: conOrdineAlbero(s.pages, project.page_layout),
        // Appena letto dal server: è questo l'albero che sta su disco, e da
        // qui si misura se il Salva ha qualcosa da scrivere.
        savedPageTree: project.page_layout?.page_tree ?? [],
        savedGlobalScripts: JSON.stringify(project.global_scripts ?? []),
      }));
    },
    setProjectLoadError: (msg) => set({ projectLoadError: msg }),

    updateProjectTags: (tags) =>
      set((s) => ({ project: s.project ? { ...s.project, tags } : s.project })),

    updateProjectTypes: (types) =>
      set((s) => ({ project: s.project ? { ...s.project, types } : s.project })),

    updateProjectSources: (sources) =>
      set((s) => ({ project: s.project ? { ...s.project, sources } : s.project })),

    updateProjectLanguages: (languages) =>
      set((s) => ({ project: s.project ? { ...s.project, languages } : s.project })),

    updateProjectAlarms: (alarms) =>
      set((s) => ({ project: s.project ? { ...s.project, alarms } : s.project })),

    updateProjectNotifications: (notifications) =>
      set((s) => ({ project: s.project ? { ...s.project, notifications: notifications ?? undefined } : s.project })),

    updateProjectLdap: (ldap) =>
      set((s) => ({ project: s.project ? { ...s.project, ldap: ldap ?? undefined } : s.project })),

    updateProjectPageLayout: (pageLayout) =>
      set((s) => ({
        project: s.project ? { ...s.project, page_layout: pageLayout ?? undefined } : s.project,
        pages: conOrdineAlbero(s.pages, pageLayout),
        // Chi chiama questa (formato del progetto, pagina di boot, misure) ha
        // appena scritto il layout **intero** sul server, albero compreso: da
        // questo momento è quello il contenuto del disco. Senza rifissare la
        // baseline il progetto resterebbe «non salvato» per un albero che sul
        // server c'è già, e il puntino non si spegnerebbe più fino al Salva.
        savedPageTree: pageLayout?.page_tree ?? [],
      })),

    updateProjectTarget: (target) =>
      set((s) => ({ project: s.project ? { ...s.project, target: target ?? undefined } : s.project })),

    updateProjectFunctions: (functions) =>
      set((s) => ({ project: s.project ? { ...s.project, functions } : s.project })),

    updateProjectCustomSymbols: (symbols) =>
      set((s) => ({
        customSymbols: symbols,
        project: s.project ? { ...s.project, custom_symbols: symbols } : s.project,
      })),

    setFaceplates: (faceplates) => set({ faceplates }),

    resetProjectState: () => {
      get().setPages([], "");
      set({ project: null, projectLoadError: null, customSymbols: [], faceplates: [], alarms: {}, faceplateFirme: {} });
    },

    // ── Function CRUD ──────────────────────────────────────────────────────
    // Mutations live in the in-memory `project.functions`; the caller is
    // responsible for persisting via `api.updateFunctions(...)`. We DON'T
    // push history snapshots here — undo only tracks page edits.

    addFunction: () => {
      const id = genId();
      const fn: FunctionDef = {
        id,
        name: `funzione_${id.slice(-4)}`,
        description: undefined,
        code: i18n.t("functionEditor.newFunctionBody") + "\n",
        params: [],
      };
      set((s) => ({
        project: s.project
          ? { ...s.project, functions: [...(s.project.functions ?? []), fn] }
          : s.project,
        selectedFunctionId: id,
        selectedObjectId: null,
        selectedObjectIds: [],
      }));
      return id;
    },

    duplicateFunction: (id) => {
      const { project } = get();
      const src = project?.functions?.find((f) => f.id === id);
      if (!src) return null;
      const copyId = genId();
      const copy: FunctionDef = {
        ...src,
        id: copyId,
        name: `${src.name}_copia`,
        params: src.params.map((p) => ({ ...p })),
      };
      set((s) => ({
        project: s.project
          ? { ...s.project, functions: [...(s.project.functions ?? []), copy] }
          : s.project,
        selectedFunctionId: copyId,
      }));
      return copyId;
    },

    updateFunction: (id, patch) =>
      set((s) => ({
        project: s.project
          ? {
              ...s.project,
              functions: (s.project.functions ?? []).map((f) =>
                f.id === id ? { ...f, ...patch } : f),
            }
          : s.project,
      })),

    // Rinominare una funzione aggiorna gli oggetti che la chiamano per nome
    // (08-11-2026, piano della logica unificata): prima restavano a chiamare
    // una funzione che non c'era più. Le pagine si salvano col Salva.
    renameFunction: (id, name) => {
      const s0 = get();
      const vecchio = s0.project?.functions?.find((f) => f.id === id)?.name;
      const pagine = vecchio && vecchio !== name
        ? s0.pages.map((p) => sostituisciFunzione(p, vecchio, name))
        : [];
      if (pagine.some((r) => r.n > 0)) {
        pushHistory("history.renameFunction");
        // La voce appena spinta porta anche le funzioni di prima (vedi
        // `HistoryEntry.functions`). Dentro un'interazione non se ne spinge.
        const past = get().past;
        if (past !== s0.past) {
          const cima = past[past.length - 1];
          set({ past: [...past.slice(0, -1), { ...cima, functions: s0.project?.functions ?? [] }] });
        }
      }
      set((s) => ({
        project: s.project
          ? {
              ...s.project,
              functions: (s.project.functions ?? []).map((f) =>
                f.id === id ? { ...f, name } : f),
            }
          : s.project,
        ...(pagine.some((r) => r.n > 0) ? { pages: pagine.map((r) => r.valore) } : {}),
      }));
    },

    deleteFunction: (id) =>
      set((s) => ({
        project: s.project
          ? {
              ...s.project,
              functions: (s.project.functions ?? []).filter((f) => f.id !== id),
            }
          : s.project,
        selectedFunctionId: s.selectedFunctionId === id ? null : s.selectedFunctionId,
      })),

    setSelectedCell: (cell) =>
      set((s) => {
        const prev = s.selectedCell;
        const same = prev && cell &&
          prev.objectId === cell.objectId && prev.row === cell.row && prev.col === cell.col;
        // Setting a single cell clears multi-cell and sub-cell selection so
        // the panel can show the right UI without flicker.
        return {
          selectedCell: cell,
          selectedCellChild: same ? s.selectedCellChild : null,
          selectedCellRange: null,
          selectedSubCell: same ? s.selectedSubCell : null,
        };
      }),

    setSelectedCellChild: (cell) => set({ selectedCellChild: cell }),

    setSelectedCellRange: (range) =>
      set((s) => {
        if (!range) return { selectedCellRange: null };
        // Normalise to r1≤r2, c1≤c2 so consumers don't have to guess.
        const r1 = Math.min(range.r1, range.r2);
        const r2 = Math.max(range.r1, range.r2);
        const c1 = Math.min(range.c1, range.c2);
        const c2 = Math.max(range.c1, range.c2);
        // Setting a multi-cell range clears the sub-cell focus; the single
        // selectedCell stays put so the user can still see "where the range
        // started" if helpful.
        return {
          selectedCellRange: { objectId: range.objectId, r1, c1, r2, c2 },
          selectedSubCell: null,
          // Also drop any cell-child focus (range edits live at cell level).
          selectedCellChild: s.selectedCellChild,
        };
      }),

    setSelectedSubCell: (sub) => set({ selectedSubCell: sub }),

    setPages: (tutte, currentPageId) => {
      // Sinottici prima, pagine di boot in coda: l'elenco pagine usa gli indici
      // della sola parte sinottica, che così restano validi.
      const pages = conOrdineAlbero(sinotticiPoiBoot(tutte), get().project?.page_layout);
      // Migrazione trend legacy → trend_tags al load (taglio netto,
      // 2026-08-23), e xy_plot legacy → xy_series (stesso taglio,
      // 2026-09-12, F5.3x/T-70): il primo salvataggio scrive solo il
      // formato nuovo.
      const normalizzate = pages.map((p) => {
          // I faceplate restano come sono su disco: la normalizzazione li
          // farebbe risultare cambiati, e un predefinito salvato senza che
          // nessuno l'abbia toccato diventerebbe un file del progetto.
          if (eFaceplateDef(p)) return p;
          // E i colori `var(…)` scritti dall'IDE fino al 21-09-2026 → hex o
          // automatico (D2 del piano colori): stesso taglio, stesso momento.
          // E i predefiniti fissi mancanti scritti nel file (30-09-2026): un
          // valore che il file non dice, i due motori lo indovinano ciascuno
          // a modo suo — il `data_log` scuro sul web e bianco sul pannello.
          // E i colori di stato dei simboli uguali al predefinito, che lo stesso
          // riempimento aveva scritto: tolti, seguono lo stile del progetto (M6).
          // E i `font_family` scritti a mano (`monospace`, `Arial`…) → l'id
          // dell'elenco dei font (18-10-2026), che anche il pannello conosce.
          const objs = normalizzaOggetti(p.objects);
          return objs === p.objects ? p : { ...p, objects: objs };
      });
      // Se la normalizzazione ha cambiato qualcosa, quello che l'IDE mostra non
      // è più quello che c'è su disco: il progetto **non** è pulito. Prima lo si
      // dichiarava pulito d'ufficio, e «Invia ora» spediva il disco — la versione
      // vecchia (SystemInfo col trend legacy, collaudo WP630 del 14-10-2026).
      // Ora l'indicatore lo dice e ogni deploy salva prima.
      const cambiate = normalizzate.some((p, i) => p !== pages[i]);
      set({
        pages: normalizzate,
        currentPageId: currentPageId ?? paginePerNavigazione(pages)[0]?.id ?? pages[0]?.id ?? first.id,
        selectedObjectId: null,
        selectedObjectIds: [],
        selectedCell: null,
        selectedCellChild: null,
        selectedCellRange: null,
        waypointScelto: null,
        segmentoScelto: null,
        selectedSubCell: null,
        past: [],
        future: [],
        // Appena letto dal disco: pulito, a meno che la normalizzazione non
        // abbia cambiato qualcosa (sopra).
        pagesRev: cambiate ? 1 : 0,
        savedPagesRev: 0,
        // Snapshot of what's actually on disk right now, so saveAll() can
        // later tell a deleted/renamed page apart from one that was simply
        // never loaded in the first place.
        persistedPageNames: pages.map(chiavePagina),
        bootPng: {},
        bootPngFirme: {},
        frameAreaBaseline: {},
        faceplateFirme: Object.fromEntries(pagineFaceplate(normalizzate).map((p) => [p.id, firmaFaceplate(p)])),
        anteprimaFirma: null,
      });
    },

    addPage: (genitore = null) => {
      pushHistoryAlbero("history.newPage");
      const page = makePage(`Page ${paginePerNavigazione(get().pages).length + 1}`);
      // Q38 — in modalità «ratio» la pagina nasce già con la risoluzione di
      // riferimento scritta: le misure nel file sono ciò che TUTTI i motori
      // leggono (editor, viewer web, LVGL, validatore), e una pagina senza
      // misure in ratio è un foglio senza bordo per il motivo sbagliato.
      // Stessa materializzazione che il salvataggio del layout fa già su
      // tutte le pagine (EditorShell, ProjectPageLayoutSettings).
      const layout = get().project?.page_layout;
      // T-72 F3: misure e sfondo predefiniti di progetto. In «rapporto» le misure
      // sono quelle della risoluzione di riferimento (sotto), qui restano gli sfondi.
      Object.assign(page, valoriDiNascita(layout, "sinottica"));
      if (effectiveSizeMode(layout) === "ratio") {
        const ref = referenceResolutionFor(layout?.aspect_ratio);
        page.width = ref.width;
        page.height = ref.height;
      }
      set((s) => {
        const albero = aggiungi(alberoDi(s.pages, s.project?.page_layout), page.id, genitore);
        const project = s.project
          ? { ...s.project, page_layout: { ...(s.project.page_layout ?? { size_mode: "fixed" as const }), page_tree: albero } }
          : s.project;
        return {
          project,
          // Le pagine di boot restano in coda; l'ordine è quello dell'albero.
          pages: conOrdineAlbero([...s.pages, page], project?.page_layout),
          currentPageId: page.id,
          selectedObjectId: null,
          selectedObjectIds: [],
        };
      });
    },

    addCornice: (modello, misura) => {
      pushHistory("history.newCornice");
      const s0 = get();
      const usati = new Set(pagineCornice(s0.pages).map(idCornice));
      const nome = nomeLibero(pagineCornice(s0.pages).map((p) => p.name), i18n.t("history.corniceBaseName"));
      // Le misure della pagina aperta, se è una sinottica: la cornice nasce per
      // le pagine su cui si sta lavorando. Altrimenti il formato del progetto.
      const nascita = valoriDiNascita(s0.project?.page_layout, "sinottica");
      const corrente = s0.pages.find((p) => p.id === s0.currentPageId);
      const sinottica = corrente && !corrente.kind ? corrente : undefined;
      const w = misura?.width ?? sinottica?.width ?? nascita.width ?? 1280;
      const h = misura?.height ?? sinottica?.height ?? nascita.height ?? 800;
      const page = corniceAPagina(daModello(modello, idLibero(nome, usati), nome, w, h));
      if (nascita.background) page.background = nascita.background;
      set((s) => ({
        pages: [...s.pages, page],
        currentPageId: page.id,
        selectedObjectId: null,
        selectedObjectIds: [],
      }));
    },

    addFaceplate: () => {
      pushHistory("history.newFaceplate");
      const s0 = get();
      const nome = nomeLibero(pagineFaceplate(s0.pages).map((p) => p.name), i18n.t("history.faceplateBaseName"));
      const id = idFaceplateLibero(nome, new Set(pagineFaceplate(s0.pages).map(idFaceplate)));
      // I due parametri con cui nasceva nella Configurazione, e un foglio
      // della misura tipica di un'istanza.
      const page = faceplateAPagina({
        id, label: nome, objects: [], width: 240, height: 160,
        params: [{ name: "tag_prefix", type: "istanza" }, { name: "label", type: "string" }],
      });
      set((s) => ({
        pages: [...s.pages, page],
        currentPageId: page.id,
        selectedObjectId: null,
        selectedObjectIds: [],
      }));
    },

    ripristinaFaceplate: async (pageId) => {
      const page = get().pages.find((p) => p.id === pageId);
      if (!page || page.faceplate_predefinito !== "personalizzato") return;
      const id = idFaceplate(page);
      await api.deleteFaceplate(id);
      const def = await api.getFaceplate(id);
      const nuova = faceplateAPagina(def, "intatto");
      set((s) => ({
        pages: s.pages.map((p) => (p.id === pageId ? nuova : p)),
        faceplateFirme: { ...s.faceplateFirme, [pageId]: firmaFaceplate(nuova) },
        selectedObjectId: null,
        selectedObjectIds: [],
        // La cronologia resta: annullare rimette la versione personalizzata
        // nella pagina, e il Salva la riscrive — perché ora differisce dalla
        // firma, che è quella del predefinito.
      }));
    },

    applicaDefinizioneFaceplate: (pageId, def) => {
      const page = get().pages.find((p) => p.id === pageId);
      if (!page || !eFaceplateDef(page) || contieneFaceplate(def.objects ?? [])) return;
      pushHistory("history.faceplateJson");
      // L'id non cambia da qui: le istanze lo citano, e rinominarlo vuol dire
      // rinominare anche loro.
      const nuova = { ...faceplateAPagina({ ...def, id: idFaceplate(page) }), faceplate_predefinito: page.faceplate_predefinito };
      set((s) => ({
        pages: s.pages.map((p) => (p.id === pageId ? nuova : p)),
        selectedObjectId: null,
        selectedObjectIds: [],
      }));
    },

    addBootPage: () => {
      pushHistory("history.newBootPage");
      const nome = nomeBootLibero(get().pages, i18n.t("history.bootPageBaseName"));
      const page: SynopticPage = {
        ...makePage(nome),
        kind: "boot",
        ...valoriDiNascita(get().project?.page_layout, "boot"),
      };
      set((s) => ({
        pages: [...s.pages, page],
        currentPageId: page.id,
        selectedObjectId: null,
        selectedObjectIds: [],
      }));
    },

    deletePage: (id) => {
      const { pages, currentPageId } = get();
      const page = pages.find((p) => p.id === id);
      if (!page) return;
      // «Non si elimina l'ultima pagina» vale per le sinottiche: una pagina di
      // boot, una cornice o un faceplate non sono pagine del pannello, e
      // togliere l'ultima è lecito.
      if (!page.kind && paginePerNavigazione(pages).length <= 1) return;
      // Un faceplate predefinito non si elimina: lo porta il runtime, e
      // tornerebbe al caricamento. Si ripristina.
      if (eFaceplateDef(page) && page.faceplate_predefinito) return;
      pushHistoryAlbero("history.deletePage");
      const next = pages.filter((p) => p.id !== id);
      // Una pagina sinottica esce anche dall'albero: i suoi figli salgono al suo posto.
      const s0 = get();
      const project = !page.kind && s0.project
        ? {
            ...s0.project,
            page_layout: {
              ...(s0.project.page_layout ?? { size_mode: "fixed" as const }),
              page_tree: rimuovi(alberoDi(pages, s0.project.page_layout), id),
            },
          }
        : s0.project;
      set({
        project,
        pages: conOrdineAlbero(next, project?.page_layout),
        currentPageId: currentPageId === id
          ? (paginePerNavigazione(next)[0]?.id ?? next[0]?.id ?? currentPageId)
          : currentPageId,
        selectedObjectId: null,
        selectedObjectIds: [],
      });
    },

    renamePage: (id, name) => {
      pushHistory("history.renamePage");
      set((s) => ({ pages: s.pages.map((p) => (p.id === id ? { ...p, name } : p)) }));
    },

    reorderPage: (id, dir) => {
      const s0 = get();
      const albero = alberoDi(s0.pages, s0.project?.page_layout);
      const pos = posizioneDi(albero, id);
      if (!pos) return;
      get().spostaPagina(id, pos.genitore, dir === "up" ? Math.max(0, pos.indice - 1) : pos.indice + 1);
    },

    spostaPagina: (id, genitore, indice) => {
      const s0 = get();
      const page = s0.pages.find((p) => p.id === id);
      if (!page || eBoot(page) || !s0.project) return;
      const nuovo = sposta(alberoDi(s0.pages, s0.project.page_layout), id, genitore, indice);
      if (nuovo) get().impostaAlberoPagine(nuovo);
    },

    impostaAlberoPagine: (albero) => {
      const s0 = get();
      if (!s0.project) return;
      // Passa dalla cronologia come le pagine (Passo 4): la voce porta
      // l'albero di PRIMA, quindi Ctrl+Z rimette l'ordine che c'era. Si
      // scrive col Salva del progetto, non da qui.
      pushHistoryAlbero("history.pageTree");
      const project = {
        ...s0.project,
        page_layout: { ...(s0.project.page_layout ?? { size_mode: "fixed" as const }), page_tree: riconcilia(albero, paginePerNavigazione(s0.pages).map((p) => p.id)) },
      };
      set({ project, pages: conOrdineAlbero(s0.pages, project.page_layout) });
    },

    duplicatePage: (id) => {
      pushHistoryAlbero("history.duplicatePage");
      set((s) => {
        const page = s.pages.find((p) => p.id === id);
        if (!page) return s;
        const ts = Date.now();
        const copy: SynopticPage = {
          ...page,
          id: `page_${ts}`,
          name: `${page.name} (copia)`,
          objects: page.objects.map((o, i) => ({
            ...o,
            id: `${o.id}_c${i}`,
          })),
        };
        // La copia sta subito dopo l'originale, fra i suoi fratelli.
        const albero0 = alberoDi(s.pages, s.project?.page_layout);
        const pos = eBoot(page) ? null : posizioneDi(albero0, id);
        const albero = pos
          ? sposta(aggiungi(albero0, copy.id, pos.genitore), copy.id, pos.genitore, pos.indice + 1) ?? albero0
          : albero0;
        const project = s.project && pos
          ? { ...s.project, page_layout: { ...(s.project.page_layout ?? { size_mode: "fixed" as const }), page_tree: albero } }
          : s.project;
        return { project, pages: conOrdineAlbero([...s.pages, copy], project?.page_layout), currentPageId: copy.id };
      });
    },

    updatePageProps: (id, patch) => {
      pushHistory("history.pageProps", undefined, chiaveUnione("pagina", id, Object.keys(patch).sort()));
      set((s) => ({
        frameAreaBaseline: withFrameBaselines(s.frameAreaBaseline, s.pages, [id]),
        pages: s.pages.map((p) => (p.id === id ? { ...p, ...patch } : p)),
      }));
    },

    adaptPagesToFrame: (framePageId) => {
      const s0 = get();
      const frame = s0.pages.find((p) => p.id === framePageId);
      const before = s0.frameAreaBaseline[framePageId];
      if (!frame || !eCornice(frame) || !before) return;
      const after = freeAreaOfPage(frame);
      const ids = new Set(pagesUsingFrame(s0.pages, frame, s0.project?.page_layout?.cornice_predefinita).map((p) => p.id));
      pushHistory("history.adaptPagesToFrame");
      set((s) => ({
        frameAreaBaseline: withoutKey(s.frameAreaBaseline, framePageId),
        pages: s.pages.map((p) => (ids.has(p.id) ? { ...p, objects: reanchor(p.objects, before, after) } : p)),
      }));
    },

    dismissFrameAdapt: (framePageId) =>
      set((s) => ({ frameAreaBaseline: withoutKey(s.frameAreaBaseline, framePageId) })),

    setBootPng: (id, esito, firma) =>
      set((s) => ({
        bootPng: { ...s.bootPng, [id]: { ...esito, quando: Date.now() } },
        bootPngFirme: firma === undefined ? s.bootPngFirme : { ...s.bootPngFirme, [id]: firma },
      })),

    scalaProgetto: (ids, a) => {
      if (ids.length === 0) return;
      pushHistory("history.scalaProgetto");
      const scelte = new Set(ids);
      set((s) => ({
        // I faceplate non si scalano col progetto: le istanze li scalano già,
        // e cambiare la loro misura sposterebbe ogni istanza.
        pages: s.pages.map((p) => (!scelte.has(p.id) || eFaceplateDef(p) ? p : eCornice(p) ? scalaCornice(p, a) : scalaPagina(p, a))),
        selectedObjectId: null,
        selectedObjectIds: [],
      }));
    },

    updatePagesProps: (patches) => {
      if (patches.length === 0) return;
      pushHistory("history.pageProps");
      const perId = new Map(patches.map((x) => [x.id, x.patch]));
      set((s) => ({
        frameAreaBaseline: withFrameBaselines(s.frameAreaBaseline, s.pages, [...perId.keys()]),
        pages: s.pages.map((p) => (perId.has(p.id) ? { ...p, ...perId.get(p.id) } : p)),
      }));
    },

    updateGridCell: (pageId, objectId, cell) => {
      pushHistory("history.editCell");
      set((s) => ({
        pages: s.pages.map((p) =>
          p.id === pageId
            ? {
                ...p,
                objects: p.objects.map((o) => {
                  if (o.id !== objectId) return o;
                  const cells = (o.grid_cells ?? []) as GridCell[];
                  const idx = cells.findIndex((c) => c.row === cell.row && c.col === cell.col);
                  const next = idx >= 0
                    ? cells.map((c, i) => (i === idx ? cell : c))
                    : [...cells, cell];
                  return { ...o, grid_cells: next };
                }),
              }
            : p
        ),
      }));
    },

    mergeCellRange: (pageId, objectId, r1, c1, r2, c2) => {
      // Normalise + bail on degenerate ranges.
      const rs = Math.max(r1, r2) - Math.min(r1, r2) + 1;
      const cs = Math.max(c1, c2) - Math.min(c1, c2) + 1;
      if (rs < 1 || cs < 1) return { key: "storeErr.invalidRange" };
      if (rs === 1 && cs === 1) return { key: "storeErr.selectTwoCells" };
      const topR = Math.min(r1, r2);
      const topC = Math.min(c1, c2);

      // Look up the grid object first so we can validate before mutating.
      const page = get().pages.find((p) => p.id === pageId);
      const obj = page?.objects.find((o) => o.id === objectId);
      if (!obj || obj.type !== "grid") return { key: "storeErr.objectNotFound" };
      const cells = (obj.grid_cells ?? []) as GridCell[];

      // Reject if any cell inside the range is already the origin of a merge
      // whose footprint extends outside the new range — that would orphan the
      // overlapping portion.
      for (const c of cells) {
        const cRs = c.rowspan ?? 1;
        const cCs = c.colspan ?? 1;
        if (cRs === 1 && cCs === 1) continue;
        const inside = c.row >= topR && c.row < topR + rs && c.col >= topC && c.col < topC + cs;
        if (!inside) continue;
        const extendsOut = c.row + cRs > topR + rs || c.col + cCs > topC + cs;
        if (extendsOut) {
          return { key: "storeErr.mergeOverflow", args: { row: c.row, col: c.col } };
        }
      }

      pushHistory("history.mergeCells");
      set((s) => ({
        pages: s.pages.map((p) =>
          p.id !== pageId ? p : {
            ...p,
            objects: p.objects.map((o) => {
              if (o.id !== objectId || o.type !== "grid") return o;
              const list = (o.grid_cells ?? []) as GridCell[];
              // Drop every entry strictly inside the range (origin is updated below).
              const survivors = list.filter((c) =>
                !(c.row >= topR && c.row < topR + rs &&
                  c.col >= topC && c.col < topC + cs) ||
                (c.row === topR && c.col === topC)
              );
              const originIdx = survivors.findIndex((c) => c.row === topR && c.col === topC);
              const origin: GridCell = originIdx >= 0
                ? { ...survivors[originIdx], rowspan: rs, colspan: cs }
                : { row: topR, col: topC, rowspan: rs, colspan: cs };
              const next = originIdx >= 0
                ? survivors.map((c, i) => (i === originIdx ? origin : c))
                : [...survivors, origin];
              return { ...o, grid_cells: next };
            }),
          }
        ),
        selectedCellRange: null,
        selectedCell: { objectId, row: topR, col: topC },
      }));
      return null;
    },

    unmergeCell: (pageId, objectId, row, col) => {
      pushHistory("history.unmergeCells");
      set((s) => ({
        pages: s.pages.map((p) =>
          p.id !== pageId ? p : {
            ...p,
            objects: p.objects.map((o) => {
              if (o.id !== objectId || o.type !== "grid") return o;
              const list = (o.grid_cells ?? []) as GridCell[];
              const next = list.map((c) => {
                if (c.row !== row || c.col !== col) return c;
                // Strip span fields; preserve everything else.
                const { rowspan: _rs, colspan: _cs, ...rest } = c;
                return rest;
              });
              return { ...o, grid_cells: next };
            }),
          }
        ),
      }));
    },

    splitCell: (pageId, objectId, row, col, orientation, path = []) => {
      pushHistory(path.length === 0 ? "history.splitCell" : "history.splitSubCell");
      set((s) => ({
        pages: s.pages.map((p) =>
          p.id !== pageId ? p : {
            ...p,
            objects: p.objects.map((o) => {
              if (o.id !== objectId || o.type !== "grid") return o;
              const list = (o.grid_cells ?? []) as GridCell[];
              const idx = list.findIndex((c) => c.row === row && c.col === col);
              const prev: GridCell = idx >= 0 ? list[idx] : { row, col };
              let updated: GridCell;
              if (path.length === 0) {
                // Cell-level split: migrate any existing `child` to sub.a.
                const newSub: SubGrid = {
                  orientation,
                  ratio: 0.5,
                  a: prev.child ? { child: prev.child } : undefined,
                };
                updated = { ...prev, child: undefined, sub: newSub };
              } else {
                // Sub-level split: target the entry at `path`, migrate its
                // child into the new mini-grid's slot A.
                updated = updateSubCellEntryAtPath(prev, path, (entry) => {
                  const e = entry ?? {};
                  const newSub: SubGrid = {
                    orientation,
                    ratio: 0.5,
                    a: e.child ? { child: e.child } : undefined,
                  };
                  return { ...e, child: undefined, sub: newSub };
                });
              }
              const next = idx >= 0
                ? list.map((c, i) => (i === idx ? updated : c))
                : [...list, updated];
              return { ...o, grid_cells: next };
            }),
          }
        ),
      }));
    },

    joinSplitCell: (pageId, objectId, row, col, path = []) => {
      pushHistory(path.length === 0 ? "history.removeSplit" : "history.removeSubSplit");
      set((s) => ({
        pages: s.pages.map((p) =>
          p.id !== pageId ? p : {
            ...p,
            objects: p.objects.map((o) => {
              if (o.id !== objectId || o.type !== "grid") return o;
              const list = (o.grid_cells ?? []) as GridCell[];
              const next = list.map((c) => {
                if (c.row !== row || c.col !== col) return c;
                if (path.length === 0) {
                  // Cell-level un-split: lift `sub.a.child` (or .b.child) back to cell-level.
                  const promoted = c.sub?.a?.child ?? c.sub?.b?.child;
                  const { sub: _sub, ...rest } = c;
                  return promoted ? { ...rest, child: promoted } : rest;
                }
                // Sub-level un-split: clear the entry's `sub`, promote its
                // sub.a.child (or .b.child) back into the entry's child.
                return updateSubCellEntryAtPath(c, path, (entry) => {
                  if (!entry?.sub) return entry;
                  const promoted = entry.sub.a?.child ?? entry.sub.b?.child;
                  const { sub: _sub, ...rest } = entry;
                  return promoted ? { ...rest, child: promoted } : rest;
                });
              });
              return { ...o, grid_cells: next };
            }),
          }
        ),
        selectedSubCell: null,
      }));
    },

    resizeSubBorder: (pageId, objectId, row, col, path, newRatio) => {
      // No pushHistory — the SvgCanvas drag interaction bracket covers it.
      set((s) => ({
        pages: s.pages.map((p) =>
          p.id !== pageId ? p : {
            ...p,
            objects: p.objects.map((o) => {
              if (o.id !== objectId || o.type !== "grid") return o;
              const list = (o.grid_cells ?? []) as GridCell[];
              const next = list.map((c) => {
                if (c.row !== row || c.col !== col) return c;
                // path is the path TO THE SUBGRID being resized. Empty path
                // means cell.sub itself; non-empty means a nested SubGrid
                // inside that path's entry.
                if (path.length === 0) {
                  if (!c.sub) return c;
                  return { ...c, sub: { ...c.sub, ratio: newRatio } };
                }
                return updateSubGridAtPath(c, path, (sg) => ({ ...sg, ratio: newRatio }));
              });
              return { ...o, grid_cells: next };
            }),
          }
        ),
      }));
    },

    updateSubCellAt: (pageId, objectId, row, col, path, patch) => {
      pushHistory("history.editSubCell", undefined, chiaveUnione("sottocella", pageId, objectId, row, col, path, Object.keys(patch).sort()));
      set((s) => ({
        pages: s.pages.map((p) =>
          p.id !== pageId ? p : {
            ...p,
            objects: p.objects.map((o) => {
              if (o.id !== objectId || o.type !== "grid") return o;
              const list = (o.grid_cells ?? []) as GridCell[];
              const next = list.map((c) => {
                if (c.row !== row || c.col !== col) return c;
                return updateSubCellEntryAtPath(c, path, (entry) => ({ ...(entry ?? {}), ...patch }));
              });
              return { ...o, grid_cells: next };
            }),
          }
        ),
      }));
    },

    setCurrentPage: (id) => set({
      currentPageId: id,
      gruppoAperto: null,
      // Scegliere una pagina torna al canvas, anche da una planimetria aperta.
      planimetriaAperta: null,
      selectedObjectId: null,
      selectedObjectIds: [],
      selectedFunctionId: null,
      selectedScriptId: null,
      selectedCell: null,
      selectedCellChild: null,
      selectedCellRange: null,
      waypointScelto: null,
      segmentoScelto: null,
      selectedSubCell: null,
    }),

    selectObject: (id) =>
      set({
        selectedObjectId: id,
        selectedObjectIds: id ? [id] : [],
        selectedFunctionId: null,
        selectedScriptId: null,
        selectedCell: null,
        selectedCellChild: null,
        selectedCellRange: null,
        waypointScelto: null,
        segmentoScelto: null,
        selectedSubCell: null,
      }),

    toggleSelection: (id) => set((s) => {
      const has = s.selectedObjectIds.includes(id);
      const ids = has
        ? s.selectedObjectIds.filter((x) => x !== id)
        : [...s.selectedObjectIds, id];
      return {
        selectedObjectIds: ids,
        selectedObjectId: ids.length === 1 ? ids[0] : null,
        selectedFunctionId: null,
        selectedScriptId: null,
      };
    }),

    selectMany: (ids) =>
      set({
        selectedObjectIds: [...ids],
        selectedObjectId: ids.length === 1 ? ids[0] : null,
        selectedFunctionId: null,
        selectedScriptId: null,
      }),

    setGruppoAperto: (id) => set({ gruppoAperto: id }),

    clearSelection: () =>
      set({ selectedObjectId: null, selectedObjectIds: [], selectedFunctionId: null, selectedScriptId: null,
            selectedCell: null, selectedCellChild: null,
            selectedCellRange: null, selectedSubCell: null }),

    apriPlanimetria: (id) => set({ planimetriaAperta: id, selectedFunctionId: null, selectedScriptId: null }),
    selectFunction: (id) =>
      set({
        selectedFunctionId: id,
        selectedScriptId: null,
        planimetriaAperta: null,
        // Editing a function preempts the object/page properties panel.
        selectedObjectId: null,
        selectedObjectIds: [],
      }),
    selectScript: (id) =>
      set({
        selectedScriptId: id,
        selectedFunctionId: null,
        planimetriaAperta: null,
        selectedObjectId: null,
        selectedObjectIds: [],
      }),

    addScript: () => {
      const usati = new Set((get().project?.global_scripts ?? []).map((g) => g.id));
      let n = usati.size + 1;
      while (usati.has(`script_${n}`)) n++;
      const id = `script_${n}`;
      const nuovo: GlobalScriptDef = { id, trigger: { kind: "startup" }, code: i18n.t("cfgUi.scriptThatRunsWhenThe"), enabled: true };
      set((s) => ({
        project: s.project ? { ...s.project, global_scripts: [...(s.project.global_scripts ?? []), nuovo] } : s.project,
        selectedScriptId: id, selectedFunctionId: null, planimetriaAperta: null, selectedObjectId: null, selectedObjectIds: [],
      }));
      return id;
    },

    aggiungiDaModello: ({ funzioni, script }) =>
      set((s) => ({
        project: s.project
          ? {
              ...s.project,
              functions: [...(s.project.functions ?? []), ...funzioni],
              global_scripts: [...(s.project.global_scripts ?? []), ...script],
            }
          : s.project,
        selectedFunctionId: funzioni[0]?.id ?? null,
        selectedScriptId: funzioni[0] ? null : script[0]?.id ?? null,
        planimetriaAperta: null, selectedObjectId: null, selectedObjectIds: [],
      })),

    updateScript: (id, patch) =>
      set((s) => ({
        project: s.project
          ? { ...s.project, global_scripts: (s.project.global_scripts ?? []).map((g) => (g.id === id ? { ...g, ...patch } : g)) }
          : s.project,
        selectedScriptId: patch.id !== undefined && s.selectedScriptId === id ? patch.id : s.selectedScriptId,
      })),

    deleteScript: (id) =>
      set((s) => ({
        project: s.project ? { ...s.project, global_scripts: (s.project.global_scripts ?? []).filter((g) => g.id !== id) } : s.project,
        selectedScriptId: s.selectedScriptId === id ? null : s.selectedScriptId,
      })),

    addObject: (partial) => {
      // Una pagina di boot ammette solo oggetti statici (`BOOT_TYPES`): il server
      // rifiuterebbe il salvataggio, e il PNG non li mostrerebbe fedelmente.
      const corrente = get().pages.find((p) => p.id === get().currentPageId);
      if (eBoot(corrente) && !BOOT_TYPES.includes(partial.type)) return;
      // Niente faceplate dentro un faceplate: il pannello non lo disegna.
      if (eFaceplateDef(corrente) && partial.type === "faceplate") return;
      pushHistory("history.add", { type: partial.type });
      const obj: SynopticObject = { ...partial, id: genId() };
      set((s) => {
        // Nessuna pagina corrente valida (progetto vuoto senza sinottici, o
        // currentPageId disallineato): crea al volo una prima pagina con dentro
        // l'oggetto, così la palette funziona anche a progetto appena creato.
        if (!s.pages.some((p) => p.id === s.currentPageId)) {
          const page: SynopticPage = { ...makePage(`Page ${paginePerNavigazione(s.pages).length + 1}`), objects: [obj] };
          return {
            pages: [...s.pages, page],
            currentPageId: page.id,
            selectedObjectId: obj.id,
            selectedObjectIds: [obj.id],
          };
        }
        return {
          pages: s.pages.map((p) =>
            p.id === s.currentPageId ? { ...p, objects: [...p.objects, obj] } : p
          ),
          selectedObjectId: obj.id,
          selectedObjectIds: [obj.id],
        };
      });
    },

    polilineaInDisegno: null,
    tipoInDisegno: "polyline",
    setPolilineaInDisegno: (v, tipo) =>
      set(tipo ? { polilineaInDisegno: v, tipoInDisegno: tipo } : { polilineaInDisegno: v }),
    capturePathTarget: null,
    setCapturePathTarget: (id) => set({ capturePathTarget: id }),
    previewEffects: false,
    setPreviewEffects: (on) => set({ previewEffects: on }),
    symbolEditor: null,
    openSymbolEditor: (target) => set({ symbolEditor: target }),
    closeSymbolEditor: () => set({ symbolEditor: null }),
    updateProjectSimboli: (simboli) =>
      set((s) => ({ project: s.project ? { ...s.project, simboli } : s.project })),
    motionMarker: null,
    setMotionMarker: (pt) => set({ motionMarker: pt }),
    mostraTracciato: true,
    setMostraTracciato: (on) => set({ mostraTracciato: on }),
    waypointScelto: null,
    // Scegliere un waypoint scioglie la scelta del segmento e viceversa: sono
    // due bersagli dello stesso percorso e il tasto Canc deve sapere qual è.
    setWaypointScelto: (w) => set({ waypointScelto: w, segmentoScelto: null }),
    segmentoScelto: null,
    setSegmentoScelto: (sg) => set({ segmentoScelto: sg, waypointScelto: null }),
    updateObject: (id, patch, opts) => {
      pushHistory(opts?.label ?? "history.editObject", undefined,
        opts?.separate ? undefined : chiaveUnione("oggetto", get().currentPageId, id, Object.keys(patch).sort()));
      set((s) => ({
        pages: s.pages.map((p) =>
          p.id === s.currentPageId
            ? { ...p, objects: p.objects.map((o) => (o.id === id ? { ...o, ...patch } : o)) }
            : p
        ),
      }));
    },

    updateObjects: (ids, patch, opts) => {
      pushHistory(opts?.label ?? "history.editObjects", undefined,
        opts?.separate ? undefined : chiaveUnione("oggetti", get().currentPageId, ids, Object.keys(patch).sort()));
      set((s) => ({
        pages: s.pages.map((p) =>
          p.id === s.currentPageId
            ? { ...p, objects: p.objects.map((o) => (ids.includes(o.id) ? { ...o, ...patch } : o)) }
            : p
        ),
      }));
    },

    duplicateObject: (id) => {
      const src = findObj(id);
      if (!src) return;
      pushHistory("history.duplicateObject");
      const copy: SynopticObject = {
        ...src,
        id: genId(),
        name: src.name ? `${src.name} ${i18n.t("common.copiaSuffisso")}` : undefined,
        x: (src.x ?? 0) + 20,
        y: (src.y ?? 0) + 20,
        x2: src.x2 != null ? src.x2 + 20 : undefined,
        y2: src.y2 != null ? src.y2 + 20 : undefined,
        points: spostaPunti(src.points, 20),
      };
      set((s) => ({
        pages: s.pages.map((p) =>
          p.id === s.currentPageId ? { ...p, objects: [...p.objects, copy] } : p
        ),
        selectedObjectId: copy.id,
        selectedObjectIds: [copy.id],
      }));
    },

    duplicateSelection: () => {
      const { selectedObjectIds, pages, currentPageId } = get();
      if (selectedObjectIds.length === 0) return;
      const page = pages.find((p) => p.id === currentPageId);
      if (!page) return;
      pushHistory("history.duplicateSelection");
      const newIds: string[] = [];
      const grezze: SynopticObject[] = selectedObjectIds
        .map((id) => page.objects.find((o) => o.id === id))
        .filter((o): o is SynopticObject => !!o)
        .map((src) => {
          const id = genId();
          newIds.push(id);
          return {
            ...src,
            id,
            name: src.name ? `${src.name} ${i18n.t("common.copiaSuffisso")}` : undefined,
            x: (src.x ?? 0) + 20,
            y: (src.y ?? 0) + 20,
            x2: src.x2 != null ? src.x2 + 20 : undefined,
            y2: src.y2 != null ? src.y2 + 20 : undefined,
            points: spostaPunti(src.points, 20),
          };
        });
      const { copie: copies, gruppi } = gruppiPerLeCopie(
        grezze, page.objects, page.groups ?? [], genId, i18n.t("common.copiaSuffisso"));
      set((s) => ({
        pages: s.pages.map((p) =>
          p.id === currentPageId
            ? { ...p, objects: [...p.objects, ...copies],
                ...(gruppi.length > 0 ? { groups: [...(p.groups ?? []), ...gruppi] } : {}) }
            : p
        ),
        selectedObjectIds: newIds,
        selectedObjectId: newIds.length === 1 ? newIds[0] : null,
      }));
    },

    deleteObject: (id) => {
      pushHistory("history.deleteObject");
      set((s) => {
        const ids = s.selectedObjectIds.filter((x) => x !== id);
        return {
          pages: s.pages.map((p) =>
            p.id === s.currentPageId
              ? { ...p, objects: p.objects.filter((o) => o.id !== id) }
              : p
          ),
          selectedObjectIds: ids,
          selectedObjectId: ids.length === 1 ? ids[0] : null,
        };
      });
    },

    deleteSelection: () => {
      const { selectedObjectIds } = get();
      if (selectedObjectIds.length === 0) return;
      pushHistory("history.deleteSelection");
      const deleting = new Set(selectedObjectIds);
      set((s) => ({
        pages: s.pages.map((p) =>
          p.id === s.currentPageId
            ? { ...p, objects: p.objects.filter((o) => !deleting.has(o.id)) }
            : p
        ),
        selectedObjectId: null,
        selectedObjectIds: [],
      }));
    },

    sostituisciSelezione: (nuovo, paginaNuova) => {
      const { selectedObjectIds } = get();
      if (selectedObjectIds.length === 0) return;
      pushHistory("history.faceplateDaSelezione");
      const via = new Set(selectedObjectIds);
      set((s) => ({
        // La definizione nasce come pagina nello stesso passo: un annulla toglie
        // insieme il faceplate e la sua prima istanza.
        pages: [...s.pages, ...(paginaNuova ? [paginaNuova] : [])].map((p) => {
          if (p.id !== s.currentPageId) return p;
          // L'istanza prende il posto del primo oggetto selezionato nell'ordine
          // di disegno: resta sotto e sopra le stesse cose.
          const primo = p.objects.findIndex((o) => via.has(o.id));
          const resto = p.objects.filter((o) => !via.has(o.id));
          resto.splice(Math.max(0, primo), 0, nuovo);
          return { ...p, objects: resto };
        }),
        selectedObjectId: nuovo.id,
        selectedObjectIds: [nuovo.id],
      }));
    },

    reorderObject: (id, dir) => {
      pushHistory("history.reorderObject");
      set((s) => {
        const page = s.pages.find((p) => p.id === s.currentPageId);
        if (!page) return s;
        const idx = page.objects.findIndex((o) => o.id === id);
        if (idx < 0) return s;
        const objs = [...page.objects];
        const [obj] = objs.splice(idx, 1);
        if      (dir === "front")   objs.push(obj);
        else if (dir === "back")    objs.unshift(obj);
        else if (dir === "forward") objs.splice(Math.min(idx + 1, objs.length), 0, obj);
        else                        objs.splice(Math.max(idx - 1, 0), 0, obj);
        return { pages: s.pages.map((p) => p.id === s.currentPageId ? { ...p, objects: objs } : p) };
      });
    },

    copySelection: () => {
      const { selectedObjectIds, pages, currentPageId } = get();
      if (selectedObjectIds.length === 0) return;
      const page = pages.find((p) => p.id === currentPageId);
      if (!page) return;
      const picked = selectedObjectIds
        .map((id) => page.objects.find((o) => o.id === id))
        .filter((o): o is SynopticObject => !!o)
        .map((o) => ({ ...o })); // shallow clone — values are primitives or arrays we'll overwrite on paste
      set({ clipboard: picked, clipboardSourcePageId: currentPageId });
    },

    // F8.2 — format painter. La whitelist è esplicita: mai `tag`, `id`, `type`,
    // geometria o azioni, altrimenti "copia stile" copierebbe anche il dato e
    // due oggetti finirebbero a leggere la stessa variabile.
    copyStyle: (objectId) => {
      const { selectedObjectIds, pages, currentPageId } = get();
      const page = pages.find((p) => p.id === currentPageId);
      if (!page) return;
      const id = objectId ?? selectedObjectIds[0];
      const src = page.objects.find((o) => o.id === id);
      if (!src) return;
      const style: Partial<SynopticObject> = {};
      for (const k of STYLE_KEYS) {
        if (src[k] !== undefined) (style as Record<string, unknown>)[k] = src[k];
      }
      set({ styleClipboard: style });
    },

    applyStyle: () => {
      const { styleClipboard, selectedObjectIds, currentPageId } = get();
      if (!styleClipboard || selectedObjectIds.length === 0) return;
      pushHistory("history.applyStyle");
      set((s) => ({
        pages: s.pages.map((p) => p.id !== currentPageId ? p : {
          ...p,
          objects: p.objects.map((o) =>
            selectedObjectIds.includes(o.id) ? { ...o, ...styleClipboard } : o),
        }),
      }));
    },

    pasteClipboard: () => {
      const { clipboard, currentPageId, clipboardSourcePageId } = get();
      if (clipboard.length === 0) return;
      // Same-page paste behaves like a duplicate: offset by +20 to make the
      // copies visually distinct. Cross-page paste keeps the original
      // coordinates (no overlap risk on the destination page).
      // Un gruppo copiato intero diventa un gruppo **nuovo**, su qualunque
      // pagina (`gruppiPerLeCopie`): con lo stesso `group_id` la copia entrava
      // nel gruppo dell'originale.
      const samePage = clipboardSourcePageId === currentPageId;
      // Su una pagina di boot si incollano solo oggetti statici.
      const paginaCorrente = get().pages.find((p) => p.id === currentPageId);
      if (eBoot(paginaCorrente) && clipboard.some((o) => !BOOT_TYPES.includes(o.type))) return;
      if (eFaceplateDef(paginaCorrente) && contieneFaceplate(clipboard)) return;
      pushHistory("history.paste");
      const newIds: string[] = [];
      const grezze = clipboard.map((src) => {
        const id = genId();
        newIds.push(id);
        const offset = samePage ? 20 : 0;
        const out: SynopticObject = {
          ...src,
          id,
          name: src.name ? `${src.name} ${i18n.t("common.incollaSuffisso")}` : undefined,
          x: (src.x ?? 0) + offset,
          y: (src.y ?? 0) + offset,
          x2: src.x2 != null ? src.x2 + offset : undefined,
          y2: src.y2 != null ? src.y2 + offset : undefined,
          points: spostaPunti(src.points, offset),
        };
        return out;
      });
      const origine = get().pages.find((p) => p.id === clipboardSourcePageId);
      // Senza la pagina d'origine (appunti da un'altra fonte) i gruppi si
      // contano sugli appunti stessi: un gruppo copiato intero resta gruppo.
      const { copie: copies, gruppi } = gruppiPerLeCopie(
        grezze, origine?.objects ?? clipboard, origine?.groups ?? [], genId,
        i18n.t("common.incollaSuffisso"));
      set((s) => ({
        pages: s.pages.map((p) =>
          p.id === currentPageId
            ? { ...p, objects: [...p.objects, ...copies],
                ...(gruppi.length > 0 ? { groups: [...(p.groups ?? []), ...gruppi] } : {}) }
            : p
        ),
        selectedObjectIds: newIds,
        selectedObjectId: newIds.length === 1 ? newIds[0] : null,
      }));
    },

    setClipboard: (objs, sourcePageId = null) =>
      set({ clipboard: objs, clipboardSourcePageId: sourcePageId }),

    alignSelection: (mode) => {
      const { selectedObjectIds, pages, currentPageId } = get();
      if (selectedObjectIds.length < 2) return;
      const page = pages.find((p) => p.id === currentPageId);
      if (!page) return;
      const targets = page.objects.filter((o) => selectedObjectIds.includes(o.id));
      if (targets.length < 2) return;

      // For alignment we treat each object's anchor as (x, y) and its size as
      // (width, height) where defined; line endpoints (x2, y2) move along with
      // the anchor by the same delta so the geometry stays consistent.
      const xs = targets.map((o) => o.x ?? 0);
      const ys = targets.map((o) => o.y ?? 0);
      const rights  = targets.map((o) => (o.x ?? 0) + (o.width ?? 0));
      const bottoms = targets.map((o) => (o.y ?? 0) + (o.height ?? 0));

      const minX = Math.min(...xs);
      const maxR = Math.max(...rights);
      const minY = Math.min(...ys);
      const maxB = Math.max(...bottoms);
      const cx = (minX + maxR) / 2;
      const cy = (minY + maxB) / 2;

      pushHistory("history.align", { mode });
      const patches = new Map<string, { x?: number; y?: number; x2?: number; y2?: number; width?: number; height?: number; points?: PipePoint[] }>();

      const move = (o: SynopticObject, dx: number, dy: number) => {
        const p: { x?: number; y?: number; x2?: number; y2?: number; points?: PipePoint[] } = {};
        if (dx !== 0) { p.x = (o.x ?? 0) + dx; if (o.x2 != null) p.x2 = o.x2 + dx; }
        if (dy !== 0) { p.y = (o.y ?? 0) + dy; if (o.y2 != null) p.y2 = o.y2 + dy; }
        // Tubo e polilinea sono i loro punti (26-09-2026): senza, allineare
        // spostava solo `x/y` e la forma restava dov'era.
        if ((dx !== 0 || dy !== 0) && o.points) p.points = o.points.map((q) => ({ x: q.x + dx, y: q.y + dy }));
        return p;
      };

      if (mode === "left") {
        for (const o of targets) patches.set(o.id, move(o, minX - (o.x ?? 0), 0));
      } else if (mode === "right") {
        for (const o of targets) {
          const right = (o.x ?? 0) + (o.width ?? 0);
          patches.set(o.id, move(o, maxR - right, 0));
        }
      } else if (mode === "center-x") {
        for (const o of targets) {
          const ocx = (o.x ?? 0) + (o.width ?? 0) / 2;
          patches.set(o.id, move(o, cx - ocx, 0));
        }
      } else if (mode === "top") {
        for (const o of targets) patches.set(o.id, move(o, 0, minY - (o.y ?? 0)));
      } else if (mode === "bottom") {
        for (const o of targets) {
          const bottom = (o.y ?? 0) + (o.height ?? 0);
          patches.set(o.id, move(o, 0, maxB - bottom));
        }
      } else if (mode === "middle-y") {
        for (const o of targets) {
          const ocy = (o.y ?? 0) + (o.height ?? 0) / 2;
          patches.set(o.id, move(o, 0, cy - ocy));
        }
      } else if (mode === "distribute-x" && targets.length >= 3) {
        // F8.1 — GAP uguali, non posizioni equidistanti: con larghezze diverse
        // le due cose non coincidono e a occhio il risultato sembrava storto.
        // Primo e ultimo restano fermi; lo spazio libero fra i bordi si divide
        // in parti uguali fra gli intervalli.
        const sorted = [...targets].sort((a, b) => (a.x ?? 0) - (b.x ?? 0));
        const first = sorted[0];
        const last  = sorted[sorted.length - 1];
        const span = ((last.x ?? 0) + (last.width ?? 0)) - (first.x ?? 0);
        const totalW = sorted.reduce((acc, o) => acc + (o.width ?? 0), 0);
        const gap = (span - totalW) / (sorted.length - 1);
        let cursor = (first.x ?? 0) + (first.width ?? 0) + gap;
        sorted.slice(1, -1).forEach((o) => {
          patches.set(o.id, move(o, cursor - (o.x ?? 0), 0));
          cursor += (o.width ?? 0) + gap;
        });
      } else if (mode === "distribute-y" && targets.length >= 3) {
        const sorted = [...targets].sort((a, b) => (a.y ?? 0) - (b.y ?? 0));
        const first = sorted[0];
        const last  = sorted[sorted.length - 1];
        const span = ((last.y ?? 0) + (last.height ?? 0)) - (first.y ?? 0);
        const totalH = sorted.reduce((acc, o) => acc + (o.height ?? 0), 0);
        const gap = (span - totalH) / (sorted.length - 1);
        let cursor = (first.y ?? 0) + (first.height ?? 0) + gap;
        sorted.slice(1, -1).forEach((o) => {
          patches.set(o.id, move(o, 0, cursor - (o.y ?? 0)));
          cursor += (o.height ?? 0) + gap;
        });
      } else if (mode === "match-width" || mode === "match-height") {
        // F8.1 — uniforma le dimensioni al PRIMO oggetto selezionato (il
        // riferimento è quello che l'utente ha scelto per primo, non il più
        // grande: così l'esito è prevedibile).
        const refId = selectedObjectIds[0];
        const ref = targets.find((o) => o.id === refId) ?? targets[0];
        const key = mode === "match-width" ? "width" : "height";
        const val = ref[key];
        if (val === undefined) return;
        for (const o of targets) {
          if (o.id === ref.id || o[key] === undefined) continue;
          patches.set(o.id, { [key]: val } as { width?: number; height?: number });
        }
      }

      if (patches.size === 0) return;
      set((s) => ({
        pages: s.pages.map((p) =>
          p.id === currentPageId
            ? {
                ...p,
                objects: p.objects.map((o) =>
                  patches.has(o.id) ? { ...o, ...patches.get(o.id) } : o
                ),
              }
            : p
        ),
      }));
    },

    undo: () => {
      const { past, future, pages, pagesRev, project } = get();
      if (past.length === 0) return;
      const prev = past[past.length - 1];
      // Se la voce che si sta ripristinando porta uno snapshot del progetto,
      // anche la sua controparte nell'altra pila deve portarlo: altrimenti il
      // redo riporterebbe le pagine e non i tag, cioè metà transazione.
      const controparte: HistoryEntry = { pages: clonePages(pages), ...etichetta(prev), rev: pagesRev };
      if (prev.project !== undefined) controparte.project = project;
      // Se la voce ripristinata porta un albero, la sua controparte deve
      // portare quello di adesso: altrimenti il giro inverso riporterebbe le
      // pagine e non il loro ordine, cioè metà annullamento.
      if (prev.pageTree !== undefined) controparte.pageTree = project?.page_layout?.page_tree ?? [];
      if (prev.functions !== undefined) controparte.functions = project?.functions ?? [];
      if (prev.immagini) {
        controparte.immagini = prev.immagini;
        for (const href of Object.keys(prev.immagini)) togliDaSospeso(href);
      }
      set({
        past: past.slice(0, past.length - 1),
        future: [controparte, ...future].slice(0, HISTORY_LIMIT),
        pages: prev.pages,
        pagesRev: prev.rev,
        ...(prev.project !== undefined ? { project: prev.project } : {}),
        ...ripristinaVoce(prev),
        selectedObjectId: null,
        selectedObjectIds: [],
        selectedCell: null,
        selectedCellChild: null,
        selectedCellRange: null,
        waypointScelto: null,
        segmentoScelto: null,
        selectedSubCell: null,
      });
    },

    redo: () => {
      const { past, future, pages, pagesRev, project } = get();
      if (future.length === 0) return;
      const next = future[0];
      const controparte: HistoryEntry = { pages: clonePages(pages), ...etichetta(next), rev: pagesRev };
      if (next.project !== undefined) controparte.project = project;
      // Se la voce ripristinata porta un albero, la sua controparte deve
      // portare quello di adesso: altrimenti il giro inverso riporterebbe le
      // pagine e non il loro ordine, cioè metà annullamento.
      if (next.pageTree !== undefined) controparte.pageTree = project?.page_layout?.page_tree ?? [];
      if (next.functions !== undefined) controparte.functions = project?.functions ?? [];
      if (next.immagini) {
        controparte.immagini = next.immagini;
        for (const [href, dati] of Object.entries(next.immagini)) mettiInSospeso(href, dati);
      }
      set({
        past: [...past, controparte].slice(-HISTORY_LIMIT),
        future: future.slice(1),
        pages: next.pages,
        pagesRev: next.rev,
        ...(next.project !== undefined ? { project: next.project } : {}),
        ...ripristinaVoce(next),
        selectedObjectId: null,
        selectedObjectIds: [],
        selectedCell: null,
        selectedCellChild: null,
        selectedCellRange: null,
        waypointScelto: null,
        segmentoScelto: null,
        selectedSubCell: null,
      });
    },

    canUndo: () => get().past.length > 0,
    canRedo: () => get().future.length > 0,

    jumpToPast: (index) => {
      const { past, future, pages, pagesRev, project } = get();
      if (index < 0 || index >= past.length) return;
      const target = past[index];
      // Il progetto in vigore a `index`: solo le transazioni dell'assistente
      // ne registrano uno, quindi una voce senza snapshot vale quanto la prima
      // che ne porta uno **più avanti** nella pila — fra le due non è cambiato
      // niente. Se nessuna ne porta, il progetto di oggi è già quello giusto.
      const progettoLi = past.slice(index).find((e) => e.project !== undefined)?.project;
      const controparte: HistoryEntry = { pages: clonePages(pages), ...etichetta(past[past.length - 1]), rev: pagesRev };
      if (progettoLi !== undefined) controparte.project = project;
      const newFuture = [
        ...past.slice(index + 1),
        controparte,
        ...future,
      ].slice(0, HISTORY_LIMIT);
      set({
        pages: target.pages,
        pagesRev: target.rev,
        ...(progettoLi !== undefined ? { project: progettoLi } : {}),
        past: past.slice(0, index),
        future: newFuture,
        selectedObjectId: null,
        selectedObjectIds: [],
        selectedCell: null,
        selectedCellChild: null,
        selectedCellRange: null,
        waypointScelto: null,
        segmentoScelto: null,
        selectedSubCell: null,
      });
    },

    jumpToFuture: (index) => {
      const { past, future, pages, pagesRev, project } = get();
      if (index < 0 || index >= future.length) return;
      const target = future[index];
      // `future` è ordinata in avanti nel tempo, quindi qui si guarda
      // all'indietro: la voce con snapshot più vicina fra 0 e `index`.
      const progettoLi = future.slice(0, index + 1).reverse()
        .find((e) => e.project !== undefined)?.project;
      const controparte: HistoryEntry = { pages: clonePages(pages), ...etichetta(past[past.length - 1]), rev: pagesRev };
      if (progettoLi !== undefined) controparte.project = project;
      const newPast = [
        ...past,
        controparte,
        ...future.slice(0, index),
      ].slice(-HISTORY_LIMIT);
      set({
        pages: target.pages,
        pagesRev: target.rev,
        ...(progettoLi !== undefined ? { project: progettoLi } : {}),
        past: newPast,
        future: future.slice(index + 1),
        selectedObjectId: null,
        selectedObjectIds: [],
        selectedCell: null,
        selectedCellChild: null,
        selectedCellRange: null,
        waypointScelto: null,
        segmentoScelto: null,
        selectedSubCell: null,
      });
    },

    beginInteraction: (label, labelArgs) => {
      // Only the outermost begin actually pushes — nested begins (which
      // would otherwise happen if a resize handler also called begin)
      // just bump the depth counter.
      if (interactionDepth === 0) pushHistoryUnconditional(label, undefined, labelArgs);
      interactionDepth += 1;
    },

    endInteraction: () => {
      if (interactionDepth > 0) interactionDepth -= 1;
    },

    applyAiProposal: async (p) => {
      const s = get();
      if (!s.project) return { ok: false, motivo: "storeErr.noProject" };

      // ── 1. Il progetto è ancora quello su cui l'assistente ha ragionato? ──
      // Un turno dura decine di secondi. Se nel frattempo il progetto su disco
      // è cambiato — un'altra scheda, un deploy, un'altra persona — applicare
      // alla cieca cancella quel lavoro.
      if (p.impronta) {
        try {
          const ora = await api.getProjectFingerprint();
          if (ora.sha256 !== p.impronta) {
            return { ok: false, motivo: "storeErr.projectChanged" };
          }
        } catch {
          // Impronta non verificabile (runtime irraggiungibile): si procede,
          // ma non si finge di aver controllato.
          return { ok: false, motivo: "storeErr.cannotVerify" };
        }
      }

      // ── 2. Cosa tocca davvero ─────────────────────────────────────────────
      const prima = s.project;
      // Cintura oltre alla bretella. Il server ricompone gli script mancanti
      // prima di validare e manda indietro il progetto ricomposto
      // (`validate::ricomponi_script`), quindi qui non dovrebbero arrivare
      // proposte lacunose. «Non dovrebbero» non basta per una collezione che
      // il Salva riscrive per intero: una proposta che omette `functions`
      // diventerebbe `updateFunctions([])`, cioè tutte le funzioni via dal
      // disco senza niente nel diff. È già successo sui tag il 2026-07-28.
      const grezzo = p.project ?? prima;
      const dopo = grezzo === prima ? prima : {
        ...grezzo,
        functions:      grezzo.functions      ?? prima.functions,
        global_scripts: grezzo.global_scripts ?? prima.global_scripts,
      };
      // Solo se c'è davvero qualcosa da perdere. Un avviso che scatta su un
      // progetto senza script è rumore, e — visto in un test — copriva
      // l'avviso sulle modifiche non salvate, che è più importante.
      const c_era_python = (prima.functions?.length ?? 0) > 0
                        || (prima.global_scripts?.length ?? 0) > 0;
      const lacunoso = grezzo !== prima && c_era_python
        && (grezzo.functions === undefined || grezzo.global_scripts === undefined);
      const tocca = {
        tags:    !uguale(prima.tags,    dopo.tags),
        sources: !uguale(prima.sources, dopo.sources),
        alarms:  !uguale(prima.alarms,  dopo.alarms),
        functions:      !uguale(prima.functions      ?? [], dopo.functions      ?? []),
        global_scripts: !uguale(prima.global_scripts ?? [], dopo.global_scripts ?? []),
        // Un sinottico intero dell'assistente porta tipi e simboli nuovi
        // (03-11-2026): senza queste due voci si vedevano nel canvas e al
        // reload sparivano, come gli script globali prima del 2026-09-02.
        types:   !uguale(prima.types   ?? [], dopo.types   ?? []),
        simboli: !uguale(prima.simboli ?? [], dopo.simboli ?? []),
        // I testi della pagina (04-11-2026): l'assistente scrive `{{t0002}}`
        // negli oggetti e le voci nella tabella lingue. Senza questa voce le
        // voci restavano in memoria e il Salva scriveva solo le pagine: al
        // reload, 40 oggetti mostravano il token nudo. Visto su Opus e su Kimi.
        languages: !uguale(prima.languages, dopo.languages),
      };
      // The custom symbols the proposal brings (a symbol the assistant drew as
      // free SVG, G3). The canvas and the Save read `customSymbols`, not
      // `project.custom_symbols`: they are merged there, see `mergeCustomSymbols`.
      const customSymbols = grezzo === prima
        ? s.customSymbols
        : mergeCustomSymbols(s.customSymbols, grezzo.custom_symbols);

      // Le pagine proposte si sovrappongono per nome; le altre restano.
      //
      // **Oggetto per oggetto, non pagina per pagina.** L'assistente legge la
      // pagina dal disco e la rimanda intera, ma passando dalla struct Rust i
      // campi escono in ordine di dichiarazione mentre l'API li serve
      // nell'ordine del file YAML. Gli oggetti sono gli stessi; rimpiazzare la
      // pagina intera li riscriverebbe tutti — misurato il 2026-08-31: su una
      // proposta che aggiungeva UN bottone, 46 oggetti su 47 risultavano
      // toccati. Il diff diventava illeggibile e il salvataggio avrebbe
      // riordinato ogni chiave di ogni oggetto in YAML, per niente.
      //
      // Tenendo l'istanza esistente dove è semanticamente uguale, una proposta
      // può cambiare solo quello che cambia davvero.
      // Normalizzate come quelle che l'editor ha già (`setPages`): senza, ogni
      // oggetto coi predefiniti da scrivere risultava «cambiato» (10-11-2026).
      const proposte = (p.pages ?? []).map((pg) => {
        const objects = normalizzaOggetti(pg.objects ?? []);
        return objects === pg.objects ? pg : { ...pg, objects };
      });
      const fondi = (attuale: SynopticPage, proposta: SynopticPage): SynopticPage => {
        const perId = new Map(attuale.objects.map((o) => [o.id, o]));
        const objects = proposta.objects.map((o) => {
          const vecchio = perId.get(o.id);
          return vecchio && uguale(vecchio, o) ? vecchio : o;
        });
        return uguale({ ...attuale, objects: [] }, { ...proposta, objects: [] })
          ? { ...attuale, objects }
          : { ...proposta, objects };
      };
      // L'assistente lavora sulle pagine sinottiche: una pagina di boot, una
      // cornice o un faceplate con lo stesso nome non sono la stessa pagina.
      const nuovePages = sinotticiPoiBoot([
        ...s.pages.map((pg) => {
          const q = pg.kind ? undefined : proposte.find((x) => x.name === pg.name);
          return q ? fondi(pg, q) : pg;
        }),
        ...proposte.filter((q) => !s.pages.some((pg) => !pg.kind && pg.name === q.name)),
      ]);
      // I faceplate proposti (06-11-2026): uno con l'id di uno esistente lo
      // sostituisce, tenendo l'origine (un predefinito cambiato diventa
      // «personalizzato», come quando lo si ritocca a mano); gli altri si
      // aggiungono. Il Salva li scrive perché la firma non è più quella del disco.
      for (const def of p.faceplates ?? []) {
        const pid = idPaginaDiFaceplate(def.id);
        const i = nuovePages.findIndex((pg) => pg.id === pid);
        const origine = i >= 0 && nuovePages[i].faceplate_predefinito ? "personalizzato" : undefined;
        const pagina = faceplateAPagina(def, origine);
        if (i >= 0) nuovePages[i] = pagina;
        else nuovePages.push(pagina);
      }

      // ── 3. Un solo passo, con dentro anche il progetto ────────────────────
      pushHistoryUnconditional("history.assistant", prima, { motivo: p.motivo });
      // Le foto della proposta si vedono **subito** (10-11-2026), non dopo il
      // Salva che le carica: fino ad allora la pagina puntava a un file che il
      // server non aveva, ed era senza sfondo. La voce appena spinta le ricorda,
      // così Ctrl+Z le toglie.
      if (p.sfondi?.length) {
        const immagini: Record<string, string> = {};
        for (const f of p.sfondi) immagini[hrefImmagineProgetto(f.file)] = imageDataUri(f);
        for (const [href, dati] of Object.entries(immagini)) mettiInSospeso(href, dati);
        set((st) => ({ past: st.past.map((e, i) => (i === st.past.length - 1 ? { ...e, immagini } : e)) }));
      }
      // Se la modifica è su un'altra pagina, ci si va: applicare qualcosa che
      // non si vede è il modo più veloce per smettere di guardare il diff.
      const toccata = proposte[0]
        ? nuovePages.find((pg) => pg.name === proposte[0].name)
        : undefined;
      const vaSuAltraPagina = toccata !== undefined
        && !proposte.some((q) => nuovePages.find((pg) => pg.name === q.name)?.id === s.currentPageId);
      set({
        pages: nuovePages,
        project: customSymbols === s.customSymbols ? dopo : { ...dopo, custom_symbols: customSymbols },
        customSymbols,
        ...(vaSuAltraPagina ? { currentPageId: toccata.id } : {}),
        selectedObjectId: null,
        selectedObjectIds: [],
        selectedCell: null,
        selectedCellChild: null,
        selectedCellRange: null,
        waypointScelto: null,
        segmentoScelto: null,
        selectedSubCell: null,
      });

      // ── 4. Le sezioni fuori dalle pagine, differite a Salva ───────────────
      //
      // `saveAll()` di proposito NON scrive tags/sources/alarms: spingeva la
      // copia in memoria sopra quella su disco, e un momento in cui la copia è
      // più povera del disco cancella dati (audit del 2026-07-28,
      // `{"count": 0, "what": "tags"}` su un progetto che ne aveva 16).
      //
      // Passare da `pendingSections` non riapre quella ferita, e la ragione è
      // il punto 1: la proposta parte da una lettura fresca del disco, e
      // l'impronta la rifiuta se il disco è cambiato da allora. La copia che
      // scriviamo non può essere più povera di quella che c'è.
      const registra = (chiave: string, scrivi: () => Promise<void>) =>
        get().registerPendingSection(chiave, async () => {
          await scrivi();
          // Scritta una volta, la sezione non è più in sospeso: senza questo
          // resterebbe a riscriversi a ogni Salva successivo.
          get().registerPendingSection(chiave, null);
        });

      // I tipi PRIMA delle variabili: un'istanza nuova (`laminatoio1`) nomina
      // un tipo nuovo (`laminatoio`), e il runtime la rifiuterebbe se il tipo
      // non c'è ancora. Le sezioni si scrivono nell'ordine in cui si registrano.
      // Se un'altra proposta non salvata aveva già registrato le variabili, la
      // sua voce starebbe davanti ai tipi: la si toglie e si rimette dopo.
      const tagGiaInSospeso = "ai:tags" in get().pendingSections;
      if (tocca.types) {
        if (tagGiaInSospeso) get().registerPendingSection("ai:tags", null);
        registra("ai:types", async () => { await api.updateTypes(get().project?.types ?? []); });
      }
      if (tocca.tags || (tocca.types && tagGiaInSospeso)) {
        registra("ai:tags", async () => { await api.updateTags(get().project?.tags ?? []); });
      }
      if (tocca.simboli) {
        registra("ai:simboli", async () => { await api.updateSimboli(get().project?.simboli ?? []); });
      }
      if (p.sfondi?.length) {
        const sfondi = p.sfondi;
        // Una voce per proposta: le foto stanno solo qui (sul server erano nel
        // banco di quella conversazione), e una seconda proposta applicata prima
        // del Salva non deve cancellare la prima.
        registra(`ai:sfondi:${p.id}`, async () => {
          for (const f of sfondi) {
            await api.uploadProjectImage(f.file, imageBlob(f));
            // Sul server adesso c'è: si disegna da lì, con una versione nuova
            // dell'URL — chi l'aveva chiesto prima del Salva aveva preso un 404.
            dimenticaImmagine(hrefImmagineProgetto(f.file));
          }
        });
      }
      if (p.floor_plans?.length) {
        const plans = p.floor_plans;
        // One entry per proposal, like the images: the plans are only here.
        registra(`ai:floor_plans:${p.id}`, async () => {
          for (const plan of plans) await api.salvaPlanimetria(plan);
          set((st) => ({ floorPlansRev: st.floorPlansRev + 1 }));
        });
      }
      if (tocca.languages && dopo.languages) {
        registra("ai:languages", async () => {
          const l = get().project?.languages;
          if (l) await api.updateLanguages(l);
        });
      }
      if (tocca.sources) {
        registra("ai:sources", async () => { await api.updateSources(get().project?.sources ?? []); });
      }
      if (tocca.alarms) {
        registra("ai:alarms", async () => { await api.updateAlarms(get().project?.alarms ?? []); });
      }
      if (tocca.functions) {
        // `saveAll` scrive già le functions, ma passa dallo stesso
        // `project.yaml` di queste altre sezioni: registrandola qui la
        // scrittura viene **incatenata** invece di affiancata, che è la
        // ragione per cui due Salva insieme se ne perdevano uno.
        registra("ai:functions",
          async () => { await api.updateFunctions(get().project?.functions ?? []); });
      }
      if (tocca.global_scripts) {
        // Questo è il terzo difetto della famiglia, e il più silenzioso:
        // `saveGlobalScripts` è chiamato **solo** dal Salva della sua tab in
        // Configurazione, e `saveAll` non lo chiama affatto. Una proposta che
        // cambiava uno script globale finiva nello store, si vedeva sul canvas
        // — e al reload non c'era più. Approvata e sparita.
        registra("ai:global_scripts", async () => {
          const scritti = get().project?.global_scripts ?? [];
          await api.saveGlobalScripts(scritti);
          set({ savedGlobalScripts: JSON.stringify(scritti) });
        });
      }

      // ── 5. Quello che questo controllo NON copre ──────────────────────────
      // L'assistente legge le pagine dal **disco**. Se qui in memoria c'erano
      // modifiche non ancora salvate su una pagina che la proposta rimpiazza,
      // quelle modifiche se ne vanno — l'impronta non se ne accorge, perché il
      // disco non è cambiato. Un Ctrl+Z le riporta indietro, ma è giusto
      // dirlo prima invece di lasciarlo scoprire.
      const sporco = s.pagesRev !== s.savedPagesRev;
      const avviso = lacunoso
        ? "storeErr.scriptsKept"
        : sporco && proposte.length > 0
        ? "storeErr.unsavedNote"
        : undefined;

      return { ok: true, avviso };
    },

    updateTagValue: (id, state) => get().applicaValori(new Map([[id, state]])),

    applicaValori: (voci) =>
      set((s) => {
        const cambiate: [string, TagState][] = [];
        for (const [id, nuovo] of voci) {
          const prima = s.tagValues[id];
          if (
            prima !== undefined &&
            Object.is(prima.value, nuovo.value) &&
            prima.quality === nuovo.quality &&
            prima.timestamp_ms === nuovo.timestamp_ms
          ) continue;
          cambiate.push([id, nuovo]);
        }
        // Restituire `s` com'è, per zustand, vuol dire «niente di nuovo»:
        // nessun selettore riparte. Altrimenti la mappa si copia una volta.
        if (cambiate.length === 0) return s;
        return { tagValues: { ...s.tagValues, ...Object.fromEntries(cambiate) } };
      }),

    setAlarms: (list) =>
      set({ alarms: Object.fromEntries(list.map((a) => [a.def.id, a])) }),

    updateAlarm: (state) =>
      set((s) => ({ alarms: { ...s.alarms, [state.def.id]: state } })),

    setLogs: (list) => {
      // Snapshot replaces the current list but stays within the cap.
      const trimmed = list.length > LOG_LIMIT ? list.slice(list.length - LOG_LIMIT) : list;
      set({ logs: trimmed });
    },

    appendLog: (ev) => get().appendLogs([ev]),

    appendLogs: (evs) =>
      set((s) => {
        if (evs.length === 0) return {};
        const tutte = s.logs.concat(evs);
        const next = tutte.length > LOG_LIMIT ? tutte.slice(tutte.length - LOG_LIMIT) : tutte;
        // L'oggetto si ricrea **solo** quando cambia davvero: la spia lo
        // osserva per identità, e un nuovo oggetto a ogni riga INFO la
        // farebbe ridisegnare per niente.
        let v = s.logNonVisti;
        for (const ev of evs) {
          if (ev.level === "ERROR") v = { ...v, errori: v.errori + 1, primoErroreTs: v.primoErroreTs ?? ev.ts_ms };
          else if (ev.level === "WARN") v = { ...v, avvisi: v.avvisi + 1, primoAvvisoTs: v.primoAvvisoTs ?? ev.ts_ms };
        }
        return v === s.logNonVisti ? { logs: next } : { logs: next, logNonVisti: v };
      }),

    clearLogs: () => set({ logs: [], logNonVisti: { errori: 0, avvisi: 0, primoErroreTs: null, primoAvvisoTs: null } }),

    segnaLogVisti: () => set((s) =>
      s.logNonVisti.errori === 0 && s.logNonVisti.avvisi === 0
        ? {}
        : { logNonVisti: { errori: 0, avvisi: 0, primoErroreTs: null, primoAvvisoTs: null } }),

    setGridSize: (gridSize) => set({ gridSize }),
    setSnapEnabled: (snapEnabled) => set({ snapEnabled }),
    setGridColor: (gridColor) => set({ gridColor }),
    toggleRulers: () => set((s) => {
      const showRulers = !s.showRulers;
      try { localStorage.setItem(RULERS_KEY, showRulers ? "1" : "0"); }
      catch { /* quota — ignore */ }
      return { showRulers };
    }),

    appMode: "edit",
    configTab: "tags",
    setAppMode: (appMode) => set({ appMode }),
    setConfigTab: (configTab) => set({ configTab, configFocus: null }),
    configFocus: null,
    setConfigFocus: (configFocus) => set({ configFocus }),
    navigateToConfig: (tab, focus = null) => set({ appMode: "config", configTab: tab, configFocus: focus }),
    elenchiConfig: {},
    pubblicaElencoConfig: (tab, voci) => set((s) => {
      const prima = s.elenchiConfig[tab];
      // Le schede pubblicano a ogni disegno della bozza: senza questo
      // confronto ogni tasto premuto in una card ridisegnerebbe l'albero.
      if (prima && prima.length === voci.length
          && prima.every((v, i) => v.id === voci[i].id && v.etichetta === voci[i].etichetta
            && !!v.modificato === !!voci[i].modificato
            && JSON.stringify(v.figli ?? []) === JSON.stringify(voci[i].figli ?? []))) return {};
      return { elenchiConfig: { ...s.elenchiConfig, [tab]: voci } };
    }),

    // Ripreso da localStorage: `setAutoRotate` lo scriveva ma nessuno lo
    // rileggeva all'avvio, quindi dopo un reboot del pannello la rotazione
    // tornava sempre spenta — ed è l'unico modo di cambiare pagina su un
    // viewer a schermo pieno senza oggetti navbutton.
    autoRotate: (() => {
      try { return localStorage.getItem("hmi:autoRotate") === "true"; }
      catch { return false; }
    })(),
    autoRotateIntervalS: parseInt(localStorage.getItem("hmi:autoRotateIntervalS") ?? "30", 10) || 30,
    setAutoRotate: (autoRotate) => {
      localStorage.setItem("hmi:autoRotate", String(autoRotate));
      set({ autoRotate });
    },
    setAutoRotateIntervalS: (autoRotateIntervalS) => {
      localStorage.setItem("hmi:autoRotateIntervalS", String(autoRotateIntervalS));
      set({ autoRotateIntervalS });
    },

    repoDisponibile: null,
    setRepoDisponibile: (repoDisponibile) => set({ repoDisponibile }),

    remoteConnected: false,
    remoteUrl: null,
    remoteAutenticato: true,
    remoteReachable: true,
    logDispositivoDebug: false,
    setLogDispositivoDebug: (logDispositivoDebug) => set({ logDispositivoDebug }),
    setRemoteConnected: (connected, url = null) =>
      set((st) => ({
        remoteConnected: connected,
        remoteUrl: connected ? (url ?? null) : null,
        // Un collegamento nuovo nasce autenticato; uno chiuso non ha niente da
        // dire. In tutti e due i casi l'avviso di prima non vale più.
        remoteAutenticato: true,
        // The polls repeat the same connection: it keeps what the reachability
        // check said. A new or closed connection starts from «reachable».
        remoteReachable: connected && st.remoteConnected && st.remoteUrl === (url ?? null)
          ? st.remoteReachable
          : true,
      })),
    setRemoteAutenticato: (remoteAutenticato) => set({ remoteAutenticato }),
    setRemoteReachable: (remoteReachable) => set({ remoteReachable }),
    remoteDeployStatus: "idle",
    remoteDeployErrore: null,
    utentiNonInviati: null,
    deployDopoSalvataggio: null,
    deployAlSalvataggio: (() => { try { return localStorage.getItem(CHIAVE_DEPLOY_AL_SALVATAGGIO) !== "0"; } catch { return true; } })(),
    setDeployAlSalvataggio: (v) => {
      try { localStorage.setItem(CHIAVE_DEPLOY_AL_SALVATAGGIO, v ? "1" : "0"); } catch { /* senza memoria */ }
      set({ deployAlSalvataggio: v });
    },
    deployOra: async (completo, modo) => {
      if (!get().remoteConnected || get().remoteDeployStatus === "syncing") return;
      // Prima si salva ciò che è in sospeso, così parte quello che si vede — e
      // il salvataggio non deve far partire il deploy automatico: ne partirebbero due.
      if (!(await get().saveBeforeDeploy())) return;
      let scelto: DeployMode = modo === "hot" ? "hot" : "restart";
      if (modo === "ask") {
        // The panel compares what is saved now: after the save, not before.
        const { chiediModoDeploy } = await import("./DomandeDeploy");
        const m = await chiediModoDeploy(completo);
        if (!m) return;
        scelto = m;
      }
      await eseguiDeploy(completo, scelto);
    },

    saveBeforeDeploy: async () => {
      saltaDeployAutomatico += 1;
      try {
        // A save already running (Ctrl+S a moment before): `saveAll` would
        // return at once and the deploy would ship the old files, and that
        // save's own deploy on save would start too (test of the rc.29, 23-11-2026).
        const waited = await saveSettled();
        let ok = !waited || get().saveStatus !== "error";
        if (selectIsDirty(get())) {
          await get().saveAll();
          ok = get().saveStatus !== "error";
        }
        return ok;
      } finally {
        saltaDeployAutomatico -= 1;
      }
    },

    setSaveStatus: (saveStatus, saveError = null) => set({ saveStatus, saveError }),

    /** Per i salvataggi che non passano da saveAll() (tab Tag/Sorgenti/Allarmi
     *  in ConfigView, che salvano da sole) ma devono comunque alimentare
     *  `lastLocalSaveAt` in App.tsx — altrimenti il watcher del progetto
     *  scambia il loro salvataggio per un cambio esterno. Stesso
     *  saveOkTimer di saveAll() così i due non si pestano i piedi. */
    markSaveOk: () => {
      if (saveOkTimer !== null) { window.clearTimeout(saveOkTimer); saveOkTimer = null; }
      set({ saveStatus: "ok", ultimoSalvataggioMs: Date.now() });
      saveOkTimer = window.setTimeout(() => {
        saveOkTimer = null;
        if (get().saveStatus === "ok") set({ saveStatus: "idle" });
      }, 2000);
    },

    aggiornaRilievi: async () => {
      // Un errore qui non è un errore di salvataggio: i rilievi sono un
      // servizio in più, e senza rete o senza progetto restano quelli di prima.
      try {
        set({ rilieviProgetto: await api.projectFindings() });
      } catch { /* vedi sopra */ }
    },

    aggiungiTagInAttesa: (t) =>
      set((s) => ({
        // Lo stesso id due volte: vince l'ultima definizione, niente doppioni.
        tagInAttesa: [...s.tagInAttesa.filter((x) => x.id !== t.id), t],
      })),
    svuotaTagInAttesa: () => set({ tagInAttesa: [] }),
    // The same variable twice: the last import wins.
    addCatalogImport: (i) =>
      set((s) => ({ catalogImports: [...s.catalogImports.filter((x) => x.tag.id !== i.tag.id), i] })),
    clearCatalogImports: () => set({ catalogImports: [] }),

    putTagsDraft: (rows) => {
      set((s) => ({ tagsDraft: { rows, base: s.tagsDraft?.base ?? s.project?.tags ?? [] } }));
      get().registerPendingSection(TAGS_SECTION, () => get().saveTagsDraft());
    },
    clearTagsDraft: () => {
      set({ tagsDraft: null });
      get().registerPendingSection(TAGS_SECTION, null);
    },
    keepTagsDraft: () =>
      set((s) => (s.tagsDraft ? { tagsDraft: { ...s.tagsDraft, base: s.project?.tags ?? [] } } : {})),
    saveTagsDraft: async () => {
      const draft = get().tagsDraft;
      if (!draft) return;
      const valid = draft.rows.filter((t) => t.id.trim() !== "");
      await api.updateTags(valid);
      get().updateProjectTags(valid);
      // A change made while the PUT ran stays: only the draft that went is dropped.
      if (get().tagsDraft === draft) get().clearTagsDraft();
      // Same signal as `saveAll`: a save of ours, not a change from outside.
      get().markSaveOk();
    },
    putTypesDraft: (rows) => {
      set((s) => ({ typesDraft: { rows, base: s.typesDraft?.base ?? s.project?.types ?? [] } }));
      get().registerPendingSection(TYPES_SECTION, () => get().saveTypesDraft());
    },
    clearTypesDraft: () => {
      set({ typesDraft: null });
      get().registerPendingSection(TYPES_SECTION, null);
    },
    keepTypesDraft: () =>
      set((s) => (s.typesDraft ? { typesDraft: { ...s.typesDraft, base: s.project?.types ?? [] } } : {})),
    saveTypesDraft: async () => {
      const draft = get().typesDraft;
      if (!draft) return;
      const valid = draft.rows
        .filter((x) => x.id.trim() !== "")
        .map((x) => ({ ...x, members: x.members.filter((m) => m.name.trim() !== "") }));
      await api.updateTypes(valid);
      get().updateProjectTypes(valid);
      if (get().typesDraft === draft) get().clearTypesDraft();
      get().markSaveOk();
    },
    preparaAllarme: (a) => set({ allarmeInAttesa: a, appMode: "config", configTab: "alarms", configFocus: a.id }),
    svuotaAllarmeInAttesa: () => set({ allarmeInAttesa: null }),
    preparaInibizione: (allarme, tag) =>
      set({ inibizioneInAttesa: { allarme, tag }, appMode: "config", configTab: "alarms", configFocus: allarme }),
    svuotaInibizioneInAttesa: () => set({ inibizioneInAttesa: null }),

    riconciliaTag: async () => {
      const s = get();
      if (!s.project) return [];
      const nuovi = pianoCreazione({
        project: s.project, pages: s.pages, faceplates: s.faceplates, tagInAttesa: s.tagInAttesa,
      });
      if (nuovi.length === 0) {
        set({ tagInAttesa: [] });
        return [];
      }
      // Un PUT solo, con i nuovi in coda ai dichiarati: stesso endpoint della
      // scheda Variabili, così il server installa i tag nel TagDb come sempre.
      const tutti = [...(s.project.tags ?? []), ...nuovi];
      await api.updateTags(tutti);
      get().updateProjectTags(tutti);
      set({ tagInAttesa: [] });
      return nuovi.map((t) => t.id);
    },

    rinominaTag: async (vecchio, nuovo, recipes) => {
      const s = get();
      if (!s.project) throw new Error("nessun progetto");
      // A progetto sporco la rinomina si fonderebbe con nove bozze diverse:
      // si scrive prima, poi si rinomina ciò che è scritto.
      if (selectIsDirty(s)) throw new Error(i18n.t("rinomina.salvaPrima"));
      const motivo = motivoIdNonValido(nuovo, new Set(s.project.tags.map((t) => t.id)), vecchio);
      if (motivo) throw new Error(motivo);
      // Le pagine-faceplate entrano come faceplate, non come pagine: il walker
      // le conosce già come definizioni.
      const e = rinomina(vecchio, nuovo.trim(), {
        pages: s.pages.filter((p) => !eFaceplateDef(p)), faceplates: s.faceplates, tags: s.project.tags, sources: s.project.sources,
        alarms: s.project.alarms ?? [], globalScripts: s.project.global_scripts ?? [],
        functions: s.project.functions ?? [], recipes,
      });
      // In serie: tutto ciò che passa da project.yaml prima (Q30), poi i file
      // distinti. Un errore a metà lascia il progetto parzialmente rinominato:
      // il chiamante lo dice e il salvataggio successivo non lo peggiora.
      set({ saveStatus: "saving", saveError: null });
      let tagRenames = s.project.tag_renames ?? [];
      try {
        if (e.tagsCambiati) await api.updateTags(e.tags);
        if (e.sourcesCambiate) await api.updateSources(e.sources);
        if (e.alarmsCambiati) await api.updateAlarms(e.alarms);
        if (e.scriptCambiati) {
          await api.saveGlobalScripts(e.globalScripts);
          set({ savedGlobalScripts: JSON.stringify(e.globalScripts) });
        }
        if (e.funzioniCambiate) await api.updateFunctions(e.functions);
        for (const pg of e.pages) {
          if (!e.pagineCambiate.has(pg.id)) continue;
          if (eBoot(pg)) await api.saveBootPage(pg);
          else if (eCornice(pg)) await api.saveCornice(paginaACornice(pg));
          else await api.saveSynoptic(pg);
        }
        for (const fp of e.faceplates) if (e.faceplateCambiati.has(fp.id)) await api.saveFaceplate(fp);
        for (const r of e.recipes) if (e.ricetteCambiate.has(r.id)) await api.saveRecipe(r);
        // Last, when all the parts are saved: the history follows the new name.
        const entry = await followTagRenameInHistory(vecchio, nuovo.trim());
        if (entry) tagRenames = [...tagRenames, entry];
      } catch (err) {
        set({ saveStatus: "error", saveError: errText(err) });
        throw err;
      }
      const perId = new Map(e.faceplates.map((f) => [f.id, f]));
      const conFaceplate = (pg: SynopticPage): SynopticPage => {
        const f = perId.get(idFaceplate(pg));
        return f && e.faceplateCambiati.has(f.id) ? { ...pg, objects: f.objects, faceplate_parametri: faceplateAPagina(f).faceplate_parametri } : pg;
      };
      const pagineFp = pagineFaceplate(s.pages).map(conFaceplate);
      set((st) => ({
        project: st.project ? {
          ...st.project, tags: e.tags, sources: e.sources, alarms: e.alarms, global_scripts: e.globalScripts,
          functions: e.functions, tag_renames: tagRenames,
        } : st.project,
        pages: [...e.pages, ...pagineFp],
        faceplateFirme: { ...st.faceplateFirme, ...Object.fromEntries(pagineFp.map((p) => [p.id, firmaFaceplate(p)])) },
        // Le pagine sono già su disco: la revisione salvata segue quella corrente.
        savedPagesRev: st.pagesRev,
      }));
      get().markSaveOk();
      return e;
    },

    rinominaImmagine: async (vecchio, nuovo) => {
      const s = get();
      if (!s.project) throw new Error("nessun progetto");
      if (selectIsDirty(s)) throw new Error(i18n.t("rinomina.salvaPrima"));
      await api.renameProjectImage(vecchio, nuovo);
      // The popups are written as faceplates, not as pages (as for the tags).
      const pages = s.pages.filter((p) => !eFaceplateDef(p)).map((p) => renameImageRefs(p, vecchio, nuovo));
      const faceplates = s.faceplates.map((f) => renameImageRefs(f, vecchio, nuovo));
      const pagineCambiate = pages.filter((p, i) => p !== s.pages.filter((q) => !eFaceplateDef(q))[i]);
      const faceplateCambiati = faceplates.filter((f, i) => f !== s.faceplates[i]);
      // The photos of the project symbols follow too (plan 2026-11-21-simboli-fase-3-foto).
      const simboliPrima = s.project.simboli ?? [];
      const simboli = simboliPrima.map((d) => renameSymbolPhoto(d, vecchio, nuovo));
      const simboliCambiati = simboli.filter((d, i) => d !== simboliPrima[i]).length;
      set({ saveStatus: "saving", saveError: null });
      try {
        for (const pg of pagineCambiate) {
          if (eBoot(pg)) await api.saveBootPage(pg);
          else if (eCornice(pg)) await api.saveCornice(paginaACornice(pg));
          else await api.saveSynoptic(pg);
        }
        for (const fp of faceplateCambiati) await api.saveFaceplate(fp);
        if (simboliCambiati) {
          await api.updateSimboli(simboli);
          get().updateProjectSimboli(simboli);
        }
      } catch (err) {
        set({ saveStatus: "error", saveError: errText(err) });
        throw err;
      }
      const perId = new Map(faceplates.map((f) => [f.id, f]));
      const pagineFp = pagineFaceplate(s.pages).map((pg) => {
        const f = perId.get(idFaceplate(pg));
        return f && faceplateCambiati.includes(f) ? { ...pg, objects: f.objects } : pg;
      });
      set((st) => ({
        pages: [...pages, ...pagineFp],
        faceplates,
        faceplateFirme: { ...st.faceplateFirme, ...Object.fromEntries(pagineFp.map((p) => [p.id, firmaFaceplate(p)])) },
        savedPagesRev: st.pagesRev,
      }));
      get().markSaveOk();
      return pagineCambiate.length + faceplateCambiati.length + simboliCambiati;
    },

    registerPendingSection: (key, save) =>
      set((s) => {
        const next = { ...s.pendingSections };
        if (save) next[key] = save; else delete next[key];
        return { pendingSections: next };
      }),

    markPagesSaved: () => set((s) => ({ savedPagesRev: s.pagesRev })),

    // The two drafts go with their sections: a draft without its section
    // would never be saved, and would still show in the Tags tab.
    resetDirty: () => set((s) => ({ savedPagesRev: s.pagesRev, pendingSections: {}, tagsDraft: null, typesDraft: null })),

    leavingPage: false,
    leavePage: () => set({ leavingPage: true }),

    saveAll: async () => {
      // One save at a time: who asks while one runs waits for that one,
      // pending sections included. Waiting on `saveStatus` ended at the first
      // section's `markSaveOk`, and a second save started alongside — its PUT
      // left with an old If-Match: 409 (review of the rc.30, 23-11-2026).
      if (saveInFlight) return saveInFlight;
      let finish!: () => void;
      saveInFlight = new Promise<void>((resolve) => { finish = resolve; });
      try {
        if (get().saveStatus === "saving") return;
        // Read-only (another tab holds the lock): nothing would be accepted.
        if (get().lockReadOnly) {
          set({ saveStatus: "error", saveError: i18n.t("projectLock.writeRefused") });
          return;
        }
        if (saveOkTimer !== null) { window.clearTimeout(saveOkTimer); saveOkTimer = null; }
        // The deploy of the save before does not speak for this one.
        set({ saveStatus: "saving", saveError: null, saveConflict: false, ultimiTagCreati: [], deployDopoSalvataggio: null });

        const failures: string[] = [];

        // 1. Flush section drafts owned by ConfigView tabs / the function
        //    editor. Each PUTs to its own endpoint and refreshes the store.
        //
        //    **Una per volta, non in parallelo.** Tags, sources e alarms
        //    finiscono tutti in `project.yaml` attraverso `patch_project`, che è
        //    un leggi-modifica-scrivi senza lock (`router.rs:1963`): due PUT in
        //    volo insieme leggono lo stesso file di partenza e l'ultimo che
        //    scrive cancella l'altro, in silenzio.
        //
        //    Misurato il 2026-08-31 con l'assistente: una proposta che creava un
        //    tag *e* una sorgente salvava la sorgente e perdeva il tag. Non è un
        //    difetto dell'assistente — bastano due tab di Configurazione
        //    modificate insieme, ed è così da sempre.
        //
        //    Questo mette al sicuro il salvataggio dell'editor. La corsa lato
        //    server resta possibile da altre strade (due schede, uno script,
        //    l'API): è Q30 in `docs/OPEN_QUESTIONS.md`.
        // Q30: un rifiuto per versione non è un fallimento fra i tanti — ha un
        // rimedio suo (ricaricare, non ritentare) e va riconosciuto qui, dove si
        // sa che stiamo salvando. Si ferma il ciclo: le sezioni successive
        // partono dagli stessi dati vecchi e prenderebbero lo stesso rifiuto,
        // riempiendo l'elenco degli errori di righe che dicono la stessa cosa.
        // **Allarmi per primi** (26-09-2026). Finché su disco c'è un allarme nel
        // formato vecchio il server rifiuta il salvataggio di *ogni* sezione di
        // project.yaml; chi l'ha appena convertito nella scheda Allarmi e salva
        // tutto insieme vedeva rifiutate variabili e funzioni solo perché
        // partivano prima. `sort` è stabile: le altre restano nel loro ordine.
        // Then the types and the variables (`sectionRank`, 09-12-2026).
        const pending = Object.entries(get().pendingSections)
          .sort(([a], [b]) => sectionRank(a) - sectionRank(b));
        let conflitto = false;
        for (const [key, save] of pending) {
          try {
            await save();
          } catch (e) {
            if (e instanceof ProjectChangedError) {
              conflitto = true;
              failures.push(errText(e));
              break;
            }
            failures.push(`${key}: ${errText(e)}`);
          }
        }
        if (conflitto) {
          set({ saveStatus: "error", saveError: failures.join("; "), saveConflict: true });
          return;
        }

        // 1b. Le variabili che il progetto cita e nessuno ha dichiarato (Fase
        //     0b): DOPO il flush delle bozze, così vede le sorgenti e i tag
        //     finali, e PRIMA delle pagine — nella stessa catena seriale dei
        //     PUT su `project.yaml`, per la ragione del punto 1.
        let tagCreati: string[] = [];
        try {
          tagCreati = await get().riconciliaTag();
        } catch (e) {
          if (e instanceof ProjectChangedError) {
            set({ saveStatus: "error", saveError: errText(e), saveConflict: true });
            return;
          }
          failures.push(`tags: ${errText(e)}`);
        }

        // Re-read: the flush above mutated `project`.
        const state = get();
        const isAdmin = state.authRole === "Admin";

        // 2. Le pagine (tutte, non solo quella corrente) più le sole collezioni
        //    di cui l'editor è proprietario.
        //
        //    Tags, sources e alarms NON si scrivono più da qui, ed è una
        //    correzione, non una semplificazione: questa funzione spingeva la
        //    copia in memoria sopra quella su disco, e un momento in cui la
        //    copia è più povera del disco cancella dati. È successo davvero —
        //    audit log del 2026-07-28, `{"count": 0, "what": "tags"}` su un
        //    progetto che sul disco aveva 16 variabili. Quelle tre collezioni
        //    appartengono alle tab di Configurazione, che si salvano da sole
        //    attraverso i propri endpoint; `pendingSections` copre il caso in
        //    cui l'utente abbia una bozza aperta.
        //
        //    Restano functions e custom_symbols: si modificano dall'editor
        //    (FunctionEditor, symbol picker) e non hanno altro percorso di
        //    salvataggio.
        // I faceplate solo se cambiati (29-10-2026): un predefinito risalvato
        // identico diventerebbe un file del progetto.
        const faceplateDaScrivere = pagineFaceplate(state.pages).filter((p) => state.faceplateFirme[p.id] !== firmaFaceplate(p));
        const tasks: Promise<unknown>[] = state.pages.filter((p) => !eFaceplateDef(p)).map((p) =>
          eBoot(p) ? api.saveBootPage(p) : eCornice(p) ? api.saveCornice(paginaACornice(p)) : api.saveSynoptic(p));
        tasks.push(...faceplateDaScrivere.map((p) => api.saveFaceplate(paginaAFaceplate(p))));
        if (isAdmin && state.project) {
          // Anche questi due passano da `patch_project` sullo stesso
          // `project.yaml`: incatenati, non affiancati, per la stessa ragione
          // spiegata al punto 1. Le pagine invece sono file distinti e restano
          // in parallelo.
          tasks.push((async () => {
            await api.updateFunctions(state.project?.functions ?? []);
            await api.updateCustomSymbols(state.customSymbols ?? []);
            // Gli script solo se cambiati (08-11-2026): riscritti uguali
            // ripartirebbero sul runtime.
            if (scriptCambiati(state)) {
              const scritti = state.project?.global_scripts ?? [];
              await api.saveGlobalScripts(scritti);
              set({ savedGlobalScripts: JSON.stringify(scritti) });
            }
          })());
        }
        // Names present when pages were last loaded but missing from the
        // current array: deleted, or renamed (old name orphaned, new name
        // already covered by the upsert above). Their files never disappear
        // from disk on their own — list_synoptics just enumerates *.yaml, so
        // a page "deleted" only in memory silently reappears on next load.
        // Le chiavi distinguono le pagine di boot (`boot/<nome>`) dalle sinottiche.
        const currentNames = new Set(state.pages.map(chiavePagina));
        const namesToDelete = state.persistedPageNames.filter((n) => !currentNames.has(n));
        tasks.push(...namesToDelete.map((n) =>
          n.startsWith("boot/") ? api.deleteBootPage(n.slice("boot/".length))
            : n.startsWith("cornice/") ? api.deleteCornice(n.slice("cornice/".length))
            : n.startsWith("faceplate/") ? api.deleteFaceplate(n.slice("faceplate/".length))
            : api.deleteSynoptic(n)));
        const results = await Promise.allSettled(tasks);
        results.forEach((r) => {
          if (r.status === "rejected") {
            if (r.reason instanceof ProjectChangedError) conflitto = true;
            failures.push(errText(r.reason));
          }
        });

        if (failures.length > 0) {
          set({ saveStatus: "error", saveError: failures.join("; "), saveConflict: conflitto });
          return;
        }

        // All-or-nothing: only a fully successful save clears the dirty flag.
        // On a partial failure some pages are on disk and some are not, so
        // "modified" is the only honest answer; a retry re-PUTs everything
        // (the endpoints are idempotent).
        set((st) => ({
          persistedPageNames: state.pages.map(chiavePagina),
          // Quello che è stato scritto ora è su disco: le firme lo seguono, e un
          // predefinito appena scritto è diventato personalizzato.
          faceplateFirme: { ...st.faceplateFirme, ...Object.fromEntries(faceplateDaScrivere.map((p) => [p.id, firmaFaceplate(p)])) },
          pages: faceplateDaScrivere.some((p) => p.faceplate_predefinito === "intatto")
            ? st.pages.map((p) => (faceplateDaScrivere.some((q) => q.id === p.id) && p.faceplate_predefinito === "intatto"
              ? { ...p, faceplate_predefinito: "personalizzato" as const } : p))
            : st.pages,
        }));

        // L'albero delle pagine, DOPO le pagine (Passo 4). L'ordine conta: se
        // arrivasse prima, il viewer potrebbe leggere un ordine che nomina una
        // pagina che su disco non c'è ancora — ed è metà del motivo per cui
        // l'albero non si scrive più da solo.
        const layoutOra = get().project?.page_layout;
        if (layoutOra && alberoCambiato(get())) {
          try {
            // Dalla coda delle scritture di `page_layout` (08-11-2026): il layout
            // si rilegge quando tocca a lui, così una scrittura della finestra
            // «Impostazioni progetto» partita prima non va persa.
            const scritto = await inCodaLayout(async () => {
              const l = get().project?.page_layout ?? layoutOra;
              await api.updatePageLayout(l);
              return l;
            });
            set({ savedPageTree: scritto.page_tree ?? [] });
          } catch (e) {
            set({
              saveStatus: "error",
              saveError: errText(e),
              saveConflict: e instanceof ProjectChangedError,
            });
            return;
          }
        }

        // T-72 F4 — il PNG delle pagine di boot cambiate. Un errore qui **non**
        // blocca il salvataggio (le pagine sono già su disco): resta nello stato,
        // e l'anteprima dice «PNG non aggiornato».
        const bootDaFotografare = state.pages.filter(
          (p) => eBoot(p) && get().bootPngFirme[p.id] !== JSON.stringify(p));
        if (bootDaFotografare.length > 0) {
          try {
            const { rasterizzaPagina, MAX_PNG_BYTES } = await import("@/boot/rasterizza");
            for (const p of bootDaFotografare) {
              try {
                const { png, avvisi } = await rasterizzaPagina(p, state.customSymbols ?? []);
                if (png.size > MAX_PNG_BYTES) throw new Error(i18n.t("boot.pngTooLarge", { kb: Math.round(png.size / 1024) }));
                await api.putBootPng(p.name, png);
                get().setBootPng(p.id, { ok: true, byte: png.size, messaggio: avvisi.join(" ") || undefined }, JSON.stringify(p));
              } catch (e) {
                get().setBootPng(p.id, { ok: false, messaggio: errText(e) });
              }
            }
          } catch (e) {
            for (const p of bootDaFotografare) get().setBootPng(p.id, { ok: false, messaggio: errText(e) });
          }
        }
        set({ saveStatus: "ok", ultimiTagCreati: tagCreati });
        get().markPagesSaved();
        // La miniatura della pagina iniziale per l'elenco dei progetti
        // (29-10-2026). Non si aspetta e non fa fallire il salvataggio: senza,
        // l'elenco mostra l'icona come prima.
        void aggiornaAnteprima(get, set);
        // Fase 0d: dopo aver scritto, cosa dice il validatore del progetto su
        // disco. Non si aspetta: la testata si aggiorna quando arriva.
        void get().aggiornaRilievi();
        saveOkTimer = window.setTimeout(() => {
          saveOkTimer = null;
          if (get().saveStatus === "ok") set({ saveStatus: "idle" });
        }, 2000);

        autoDeployIfConnected();
      } finally {
        saveInFlight = null;
        finish();
      }
    },

    groupObjects: (ids, name) => {
      if (ids.length < 1) return;
      pushHistory("history.group");
      const groupId = genId();
      const groupName = name ?? `${i18n.t("common.gruppo")} ${Date.now() % 10000}`;
      set((s) => {
        const page = s.pages.find((p) => p.id === s.currentPageId);
        if (!page) return s;
        const newGroup: ObjectGroup = { id: groupId, name: groupName };
        return {
          pages: s.pages.map((p) => p.id !== s.currentPageId ? p : {
            ...p,
            groups: [...(p.groups ?? []), newGroup],
            objects: p.objects.map((o) =>
              ids.includes(o.id) ? { ...o, group_id: groupId } : o
            ),
          }),
        };
      });
    },

    ungroupObjects: (groupId) => {
      pushHistory("history.ungroup");
      set((s) => ({
        pages: s.pages.map((p) => p.id !== s.currentPageId ? p : {
          ...p,
          groups: (p.groups ?? []).filter((g) => g.id !== groupId),
          objects: p.objects.map((o) =>
            o.group_id === groupId ? { ...o, group_id: undefined } : o
          ),
        }),
      }));
    },

    renameGroup: (groupId, name) => {
      pushHistory("history.renameGroup");
      set((s) => ({
        pages: s.pages.map((p) => p.id !== s.currentPageId ? p : {
          ...p,
          groups: (p.groups ?? []).map((g) => g.id === groupId ? { ...g, name } : g),
        }),
      }));
    },

    moveObjectToGroup: (objId, groupId) => {
      pushHistory(groupId ? "history.moveToGroup" : "history.removeFromGroup");
      set((s) => ({
        pages: s.pages.map((p) => p.id !== s.currentPageId ? p : {
          ...p,
          objects: p.objects.map((o) =>
            o.id === objId ? { ...o, group_id: groupId ?? undefined } : o
          ),
        }),
      }));
    },

    moveObjectAdjacent: (objId, targetId, place) => {
      if (objId === targetId) return;
      pushHistory("history.reorderObject");
      set((s) => {
        const page = s.pages.find((p) => p.id === s.currentPageId);
        if (!page) return s;
        const srcIdx = page.objects.findIndex((o) => o.id === objId);
        if (srcIdx < 0) return s;
        const src = page.objects[srcIdx];
        const objs = [...page.objects];
        objs.splice(srcIdx, 1);
        const tgtIdx = objs.findIndex((o) => o.id === targetId);
        if (tgtIdx < 0) return s;
        const target = objs[tgtIdx];
        const insertAt = place === "before" ? tgtIdx : tgtIdx + 1;
        // Inherit target's group_id so the move is consistent with the
        // group the drop landed inside.
        objs.splice(insertAt, 0, { ...src, group_id: target.group_id });
        return { pages: s.pages.map((p) => p.id === s.currentPageId ? { ...p, objects: objs } : p) };
      });
    },

    moveObjectToGroupEnd: (objId, groupId) => {
      pushHistory(groupId ? "history.moveToGroup" : "history.removeFromGroup");
      set((s) => {
        const page = s.pages.find((p) => p.id === s.currentPageId);
        if (!page) return s;
        const srcIdx = page.objects.findIndex((o) => o.id === objId);
        if (srcIdx < 0) return s;
        const src = page.objects[srcIdx];
        const objs = [...page.objects];
        objs.splice(srcIdx, 1);
        // For "drop on group header" we insert at the END of that group's
        // member streak so it appears as the last member. Ungrouped (null)
        // goes to the very end of the array.
        if (groupId == null) {
          objs.push({ ...src, group_id: undefined });
        } else {
          let lastMemberIdx = -1;
          for (let i = 0; i < objs.length; i++) {
            if (objs[i].group_id === groupId) lastMemberIdx = i;
          }
          const insertAt = lastMemberIdx + 1;
          objs.splice(insertAt, 0, { ...src, group_id: groupId });
        }
        return { pages: s.pages.map((p) => p.id === s.currentPageId ? { ...p, objects: objs } : p) };
      });
    },

    moveGroupAdjacent: (groupId, targetGroupId, place) => {
      if (groupId === targetGroupId) return;
      pushHistory("history.reorderGroup");
      set((s) => {
        const page = s.pages.find((p) => p.id === s.currentPageId);
        if (!page) return s;
        const groups = [...(page.groups ?? [])];
        const srcIdx = groups.findIndex((g) => g.id === groupId);
        if (srcIdx < 0) return s;
        const [src] = groups.splice(srcIdx, 1);
        if (targetGroupId == null) {
          groups.push(src);
        } else {
          const tgtIdx = groups.findIndex((g) => g.id === targetGroupId);
          if (tgtIdx < 0) { groups.push(src); }
          else {
            const insertAt = place === "before" ? tgtIdx : tgtIdx + 1;
            groups.splice(insertAt, 0, src);
          }
        }
        return { pages: s.pages.map((p) => p.id === s.currentPageId ? { ...p, groups } : p) };
      });
    },
  };
});

/** The custom symbols after a proposal of the assistant: the ones of now, with
 *  the proposed ones added or put in place of the one with the same id.
 *
 *  **Never fewer.** `saveAll` writes this list whole, and the proposal comes
 *  from a reading of the disk: a symbol imported meanwhile, or a proposal that
 *  for any reason arrives without the list, must not delete what the project
 *  has. For the same reason undoing the proposal does not take the symbol
 *  away again: it stays among the symbols of the project, unused, where the
 *  person can remove it. The same array comes back when nothing changes. */
export function mergeCustomSymbols(now: CustomSymbol[], proposed: CustomSymbol[] | undefined | null): CustomSymbol[] {
  let out = now;
  for (const p of proposed ?? []) {
    const i = out.findIndex((x) => x.id === p.id);
    if (i >= 0 && uguale(out[i], p)) continue;
    if (out === now) out = [...now];
    if (i >= 0) out[i] = p;
    else out.push(p);
  }
  return out;
}

// The ports of the custom symbols drawn as free SVG (G3) follow the custom
// symbols of the store, wherever they are set: a project opened, a symbol
// imported, a proposal of the assistant applied. The pipes read them from the
// library module (`bocchePer`), in the editor and in the viewer alike.
setCustomSymbolPorts(useAppStore.getState().customSymbols);
useAppStore.subscribe((st, before) => {
  if (st.customSymbols !== before.customSymbols) setCustomSymbolPorts(st.customSymbols);
});

// Le chiamate sull'impianto (`suImpianto` in api/client) devono sapere se c'è un
// pannello collegato; si abbonano qui anche ai `setState` diretti dei test.
segnaPannelloCollegato(useAppStore.getState().remoteConnected);
useAppStore.subscribe((st) => segnaPannelloCollegato(st.remoteConnected));

/** Rifà la miniatura del progetto se la pagina iniziale o la sua cornice sono
 *  cambiate dall'ultima volta. Il disegno sta in un modulo caricato a parte,
 *  come quello delle pagine di boot: monta un canvas, e lo store non deve
 *  portarselo dietro. */
async function aggiornaAnteprima(
  get: () => AppState,
  set: (p: Partial<AppState>) => void,
): Promise<void> {
  const st = get();
  if (!st.project) return;
  try {
    const { corniceDellAnteprima, firmaAnteprima, paginaDellAnteprima, LARGHEZZA_ANTEPRIMA, MAX_ANTEPRIMA_BYTES } =
      await import("@/progetto/anteprima");
    const layout = st.project.page_layout;
    const pagina = paginaDellAnteprima(st.pages, layout?.home_page_id);
    if (!pagina) return;
    const cornice = corniceDellAnteprima(pagina, st.pages, layout?.cornice_predefinita);
    const firma = firmaAnteprima(pagina, cornice);
    if (firma === st.anteprimaFirma) return;
    const { rasterizzaPagina } = await import("@/boot/rasterizza");
    // Coi valori che l'editor mostra in quel momento: la miniatura è la pagina
    // come la si vede, non con i nomi dei tag al posto dei numeri.
    const { png } = await rasterizzaPagina(pagina, st.customSymbols ?? [], {
      larghezza: LARGHEZZA_ANTEPRIMA, cornice, valori: st.tagValues,
    });
    // Oltre il tetto non si manda: il runtime la rifiuterebbe, e l'elenco
    // mostra l'icona.
    if (png.size <= MAX_ANTEPRIMA_BYTES) await api.putAnteprima(png);
    set({ anteprimaFirma: firma });
  } catch (e) {
    console.warn("miniatura del progetto non aggiornata:", e);
  }
}

// ── I faceplate dell'editor vengono dalle loro pagine (29-10-2026) ──────────
//
// Nell'IDE la fonte è `pages`: un faceplate si disegna come una pagina. Tutto
// il resto — istanze sul canvas, pannello proprietà, ricerca, rinomina e
// riconciliazione dei tag, la vista Runtime — legge `faceplates`, e lo legge
// da qui: così una modifica non ancora salvata si vede subito nelle istanze
// delle altre pagine, come il sottofondo delle cornici.
//
// Solo quando le pagine portano faceplate, o li portavano: il viewer carica
// le pagine senza e i faceplate a parte, e lì `faceplates` resta suo.
const definizioniPerPagina = new WeakMap<SynopticPage, FaceplateDef>();
const definizione = (p: SynopticPage): FaceplateDef => {
  let d = definizioniPerPagina.get(p);
  if (!d) { d = paginaAFaceplate(p); definizioniPerPagina.set(p, d); }
  return d;
};
useAppStore.subscribe((st, prima) => {
  if (st.pages === prima.pages) return;
  const ora = pagineFaceplate(st.pages);
  const prec = pagineFaceplate(prima.pages);
  if (ora.length === 0 && prec.length === 0) return;
  // Le stesse pagine-faceplate di prima: niente da rifare, e chi legge
  // `faceplates` non ridisegna a ogni spostamento su un'altra pagina.
  if (ora.length === prec.length && ora.every((p, i) => p === prec[i])) return;
  useAppStore.setState({ faceplates: ora.map(definizione) });
});

export type { AppState, SynopticObject, ObjectGroup };

/** Le finestre staccate (la chat) seguono l'accesso fatto nell'editor
 *  (10-11-2026). Leggono `hmi.auth` solo all'avvio: un accesso fatto dopo,
 *  nella finestra dell'editor, non lo vedevano, e il socket della chat restava
 *  col token di prima. L'evento `storage` arriva alle **altre** finestre della
 *  stessa origine quando una scrive la chiave; qui si applica allo store, e
 *  `setAuthToken` fa rifare il socket. Restituisce la funzione che smette. */
export function seguiAccessoDalleAltreFinestre(): () => void {
  if (typeof window === "undefined") return () => {};
  const h = (e: StorageEvent) => {
    if (e.key !== null && e.key !== AUTH_KEY) return;
    const p = readPersistedAuth();
    const st = useAppStore.getState();
    if (p) {
      if (p.token === st.authToken) return;
      const ruolo = isRole(p.role) ? p.role : st.authRole ?? "Viewer";
      st.setAuth(p.token, p.username, ruolo, p.must_change_password ?? false, p.expires_at_ms ?? undefined);
    } else if (st.authToken) {
      st.clearAuth();
    }
  };
  window.addEventListener("storage", h);
  return () => window.removeEventListener("storage", h);
}

/** Every window follows the appearance chosen in another one: light/dark, and
 *  since 16-11-2026 the IDE style with its colours. The theme repaints the CSS
 *  variables by itself; the store has to follow too, because the icons are
 *  chosen in React from `ideStyle` (`<Icona>`: emoji or line icon) — without
 *  this a second tab, or the detached chat, took the sober colours and kept
 *  the emoji until reloaded — and because a stale `soberColors` here would be
 *  written back over the new colours at the next change made in this window.
 *  Returns the function that stops following. */
export function followAppearanceOfOtherWindows(): () => void {
  return initThemeStorageListener(
    (mode) => useAppStore.setState({ themeMode: mode }),
    (ideStyle, soberColors) => useAppStore.setState({ ideStyle, soberColors }),
  );
}
