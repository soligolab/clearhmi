import { PageNavigatorView } from "./PageNavigatorView";
import { htmlStabile } from "@/canvas/htmlStabile";
import { frazioneLivello } from "@/canvas/livello";
import { ImmagineSvg } from "@/canvas/ImmagineSvg";
import { defaultObjectSubtleColor, defaultObjectTextColor, isDarkPage, objectSecondaryTextColor } from "@/theme";
import { DarkPage } from "./pageTone";
import { energySurfaceIsLight, pieCenterText, pieLegendText } from "./chartInks";
import { clockTextColor, kpiTileInks, KPI_TILE_SURFACE, langButtonText, langSelectorText, PROGRESS_BAR_TRACK, progressBarValueText, setpointInks } from "./widgetInks";
import { ObjectStyleOverride } from "./objectStyleContext";
import { styleAndDefaults } from "@/predefinitiCampi";
import { objectStyleValue, surfaceTones } from "@/objectStyle";
import { coloreEffettivo, predefinito } from "@/coloriPredefiniti";
import { Fragment, memo, useCallback, useContext, useEffect, useImperativeHandle, useMemo, useRef, useState } from "react";
import { dalTag, descrizioniDeiTag, etichettaDelValore, PREDEFINITI_DAL_TAG, type DescrizioneTag } from "@/tag/forma";
import { useTranslation } from "react-i18next";
import { PALETTE, TrendCanvas } from "@/canvas/TrendCanvas";
import { BarChart } from "@/canvas/barChart/BarChart";
import { Gauge } from "@/canvas/gauge/Gauge";
import { TrendExpandedModal } from "@/canvas/TrendExpanded";
import { XyPlotCanvas, type XyPlotSeriesLive } from "@/canvas/XyPlotCanvas";
import { altezzaEtichetta, altezzaMinimaSetpoint, corpoAnnotazione, corpoSecondario, passoRiga } from "@/canvas/geometriaTesto";
import { dividiSegmento, aggiungiInCoda, percorsoDaSalvare, puntiMovimento, tracciatoVisibile } from "@/canvas/percorsoMovimento";
import { api } from "@/api/client";
import { avviso, chiedi, conferma } from "@/finestraAvviso/finestraAvviso";
import { useAlarmStream } from "@/ws/alarmStream";
import { AlarmBellPanel } from "@/components/AlarmBellPanel";
import { canShelveAlarms } from "@/auth/permissions";
import { NumericKeypad } from "@/components/NumericKeypad";
import { AlarmBanner } from "@/components/AlarmBanner";
import { AlarmHistory } from "@/components/AlarmHistory";
import { EnergyView } from "@/components/EnergyView";
import { RecipePanel } from "@/components/RecipePanel";
import { DataTable, type DataTableColumn } from "@/components/DataTable";
import { tableInk, tableInkOn } from "./tableInk";
import { SEV_COLOR } from "@/alarmSeverity";
import { genId } from "@/id";
import { ruoloCheServe } from "@/auth/permessoScrittura";
import { LucchettoRuolo } from "./LucchettoRuolo";
import { useAppStore } from "@/store";
import { effectiveProjectLang, localizeObject, resolveMsg } from "@/i18n/projectI18n";
import { useLinguaContenuti } from "@/i18n/linguaContenuti";
import { componentiDi, testoOrologio } from "./dataOra";
// Le parole che il motore scrive da sé, nella lingua dei CONTENUTI: la stessa
// tabella del pannello LVGL (tests/fixtures/testi-sistema.json).
import { testoSistema } from "@/i18n/testiSistema";
import { evalExpr } from "@/expr/engine";
import { applyStateColor, parseSvg, sanitizeSvg } from "@/symbols/customSvg";
import { tracesWithTagFormats, trendTraces } from "@/canvas/trendModel";
import { xySeriesOf } from "@/canvas/xyModel";
import { matchTextListEntry } from "@/canvas/textList";
import { statoSimbolo, veroSimbolo } from "@/symbols/statoSimbolo";
import { animazioniEffettive, CONTORNO_DISEGNO, useStileProgetto } from "@/symbols/stileProgetto";
import { dipendenzeOggetto } from "@/runtime-view/collectTagIds";
import { OggettoLib } from "@/symbols/lib/SimboloLib";
import { BAD_MARK, badMarkCentre, badMarkShown } from "./badMark";
import { qualityDotCentre, qualityDotTag } from "./qualityDot";
import { panelDateTimeString, panelTimeString } from "./panelTime";
import { faceplateQualityTags, worstTagState } from "./faceplateQuality";
import {
  PAGE_EDGE_RESIST_PX,
  isOffPage,
  objectBBox as objBBox,
  pageFillEnabled,
  riquadroTestoSemplice,
  softClampToPage,
  SFONDO_PREDEFINITO,
} from "@/pageLayout";
import { faceplateDefBBox, normalizeFaceplateParams } from "@/faceplate/definizione";
import { faceplateLayout, scaledDash } from "@/canvas/faceplateLayout";
import { effectiveFaceplateParams, figliDelFaceplate, substituteFaceplateParams } from "./parametriFaceplate";
import { bboxDelGruppo, espandiAlGruppo, gruppoIntero } from "@/editor/gruppiSelezione";
import { idsNelRiquadro } from "@/canvas/selezioneRiquadro";
import { maiRicevuto } from "@/canvas/maiRicevuto";
import type { AlarmSeverity, AlarmState, Cornice, CustomSymbol, FaceplateDef, GridCell, ObjectGroup, PageSizeMode, PipePoint, Sample, SynopticObject, SynopticObjectType, TableRow, TagDef, FunctionDef, TagState, TypeDef } from "@/types";
import { fattoreFondoRespiro, luminositaValida, parametriLuminosita } from "./luce";
import { puntiSvg, verticiPoligono } from "./forme";
import { withFaceplateChildren } from "./faceplateChildren";
import { bersaglioSuTubo, bersagli, calamita, frazioneLungo, diametriCapi, instrada, percorsoTubo, type Bersaglio } from "./tubazioni";
import { labelFromPoint, labelPlace, pipeLabelColor, pipeLabelsOf, pipeLabelText } from "./pipeLabels";
import {
  editablePipePath, editablePipePoints, insertMidpoint, moveSegment, removePipePoint, removePoint, samePoints, segmentGuide,
  slideBranchSegment,
  type EditablePath,
} from "./pathEditing";
import { ancoreInMoto, scostamentoMoto, useSegueIlMoto } from "./motoVivo";
import { aggiungiOggetto, registraCentroVista } from "@/editor/azioniEditor";
import { TRASCINA_FACEPLATE } from "@/faceplate/modello";
import { oggettiNelleFasce } from "@/cornici/fasce";
import { edgesTouched, freeArea } from "@/cornici/areaAnchor";
import { estremitaInnesto, larghezzaTubo, rientroInnesto, stileTubo, svgTubo } from "./stiliTubo";
import { partsWithTagDefaults, useManifestoLib } from "@/symbols/lib/libreria";
import { cssFamiglia, SYNOPTIC_INHERITED_FONT } from "@/font/famiglie";
import { SliderSvg, type EsitoScrittura } from "./slider/SliderSvg";
import { MiniTendenza } from "./MiniTendenza";
import { kpiMeanText } from "./kpiMean";
/** Il valore che un oggetto del viewer scrive in un tag. */
type ValoreScritto = string | number | boolean;
/** - `senzaConferma`: niente `require_confirm` (il momentaneo, la molla);
 *  - `diretta`: niente domande di nessun tipo — il ritorno a riposo di uno
 *    slider a molla, che è lo stato sicuro e non deve restare indietro;
 *  - `impulso`: dopo la scrittura, questo valore (il rilascio di un momentaneo
 *    critico). */
type OpzioniScrittura = { senzaConferma?: boolean; diretta?: boolean; impulso?: ValoreScritto };
/** Quanto dura l'impulso di un momentaneo critico: abbastanza perché un PLC lo veda. */
const DURATA_IMPULSO_MS = 500;
import { CampoNumero } from "@/components/CampoNumero";

/** La misura che ogni ramo di disegno usa quando l'oggetto non la scrive. Il
 *  contorno di pagina (bordo d'allarme, lampeggio) la prendeva fissa a 100×50,
 *  e uno slider senza `width` — largo 200 — aveva il bordo d'allarme a metà
 *  (revisione dello slider, fase 1, 30-10-2026). Deve restare uguale ai
 *  `obj.width ?? …` dei rami qui sotto. */
const MISURA_DI_RIPIEGO: Partial<Record<SynopticObjectType, [number, number]>> = {
  ellipse: [100, 60], polygon: [100, 100], clock: [180, 36], button: [120, 40],
  navbutton: [140, 36], page_navigator: [400, 48], lang_button: [80, 32], lang_selector: [120, 32],
  progress_bar: [200, 28], gauge: [160, 140], slider: [200, 50], checkbox: [180, 32],
  xy_plot: [200, 200], bar_chart: [240, 180], pie_chart: [200, 200], data_log: [380, 240],
  kpi_tile: [180, 100], sparkline: [120, 30], alarm_viewer: [360, 160], alarm_bell: [130, 34],
  alarm_banner: [600, 32], alarm_history: [420, 220], recipe_panel: [260, 160],
  energy_view: [760, 420],
};

// ── Canvas props ──────────────────────────────────────────────────────────────

/**
 * Imperative handle for driving zoom/pan from outside the canvas (the editor
 * toolbar). Zoom/pan deliberately stay in local refs here rather than in the
 * store: pan writes at mousemove rate, and a store write per mousemove would
 * re-run every subscriber's selector across the whole app. The toolbar only
 * needs the zoom *factor*, which never changes during a pan.
 *
 * Rule of thumb for this component: discrete toggles → store; continuous view
 * transform → local ref + this handle.
 */
export interface CanvasViewApi {
  /** Zoom to an absolute factor, anchored at the centre of the viewport. */
  setZoom(z: number): void;
  /** Back to 100% at the pan origin. */
  resetView(): void;
  /** Fit the whole page into the viewport. Falls back to fitObjects() when
   *  the page has no declared size (fluid mode). */
  fitPage(): void;
  /** Fit the bounding box of the objects on the page. */
  fitObjects(): void;
}

interface SvgCanvasProps {
  objects: SynopticObject[];
  tagValues?: Record<string, TagState>;
  background?: string;
  selectedId?: string | null;
  /** Full multi-selection set. Falls back to `selectedId` when not provided. */
  selectedIds?: string[];
  gridSize?: number;
  snapEnabled?: boolean;
  /** Grid dot/line color. Editor-only setting (see the grid's visibility gate). */
  gridColor?: string;
  /** Custom symbols defined in the project (persisted in project.yaml). */
  customSymbols?: CustomSymbol[];
  /** Faceplate definitions for rendering faceplate instances. */
  faceplates?: FaceplateDef[];
  /** Page design width in px. Shows a dashed boundary rect in edit mode. */
  pageWidth?: number;
  /** Page design height in px. Shows a dashed boundary rect in edit mode. */
  pageHeight?: number;
  /** Project-wide page sizing mode — only affects viewer (!onMove) rendering:
   *  "fixed" = 1:1 no scaling; "ratio" = scale-to-fit preserving AR (letterbox,
   *  today's behavior); "fluid" = 100%/100%, no viewBox. Default "fixed". */
  sizeMode?: PageSizeMode;
  /** Current page id — keys persisted ruler guides in localStorage. */
  pageId?: string;
  /** Currently selected grid cell in edit mode. */
  selectedCell?: { objectId: string; row: number; col: number } | null;
  /** Currently selected child object within a grid cell. */
  selectedCellChild?: { objectId: string; row: number; col: number } | null;
  /** Currently selected rectangular range of grid cells (for merge). */
  selectedCellRange?: { objectId: string; r1: number; c1: number; r2: number; c2: number } | null;
  /** Currently selected slot inside a split (`cell.sub`) cell. */
  selectedSubCell?: { objectId: string; row: number; col: number; path: ("a" | "b")[] } | null;
  /** Single-select (replace) when shift is false; toggle into the set when true. */
  onSelect?: (id: string | null, shift?: boolean) => void;
  /** Called with the full set of ids enclosed by a drag-selection rectangle.
   *  `aggiungi`: Shift premuto, si aggiunge alla selezione invece di sostituirla. */
  onSelectMany?: (ids: string[], aggiungi?: boolean) => void;
  /** Il gruppo aperto col doppio clic (piano 2026-11-11-selezione-e-gruppi):
   *  lì il riquadro e il trascinamento lavorano sul singolo oggetto. */
  gruppoAperto?: string | null;
  /** I gruppi della pagina, per il nome sul riquadro tratteggiato. */
  gruppi?: ObjectGroup[];
  /** Doppio clic su un membro di un gruppo: apre il gruppo e seleziona l'oggetto. */
  onApriGruppo?: (id: string) => void;
  onMove?: (id: string, patch: Partial<SynopticObject>) => void;
  onWriteTag?: (tagId: string, value: string | number | boolean) => void;
  /** View-mode dispatcher for on_press / on_release function bindings. */
  onScript?: (fn: string, args: Record<string, string | number | boolean>) => void;
  onNavigate?: (pageId: string) => void;
  /** View-mode dispatcher for built-in button_action (login / logout / navigate). */
  onButtonAction?: (action: import("@/types").ButtonAction) => void;
  onSelectCell?: (objectId: string, row: number, col: number) => void;
  onSelectCellChild?: (objectId: string, row: number, col: number) => void;
  /** Shift+click on a second cell of the same grid: form/extend a rect range. */
  onSelectCellRange?: (objectId: string, r1: number, c1: number, r2: number, c2: number) => void;
  /** Click on slot "a" or "b" inside a split cell. */
  onSelectSubCell?: (objectId: string, row: number, col: number, path: ("a" | "b")[]) => void;

  // ── Editor viewport control (edit mode only) ────────────────────────────
  /** Ref filled with the zoom/pan handle, for an external toolbar. */
  viewApi?: React.RefObject<CanvasViewApi | null>;
  /** Fired when the zoom factor changes — never during a pan. */
  onZoomChange?: (zoom: number) => void;
  /** Page size "Fit page" should target; null when undeterminable (fluid). */
  fitPageSize?: { width: number; height: number } | null;

  /** Viewer only, `sizeMode === "fixed"`: fattore di riduzione applicato alla
   *  pagina quando non entra nel contenitore. Lo calcola chi conosce lo spazio
   *  disponibile (RuntimeView), con cap a 1 — si rimpicciolisce, non si
   *  ingrandisce. Default 1 = comportamento 1:1 storico. */
  fitScale?: number;

  /** Editor: gli oggetti della cornice della pagina (15-10-2026), già composti
   *  (`cornici/modello.ts`). Si disegnano sotto, attenuati e non selezionabili. */
  sottofondo?: SynopticObject[];
  /** Editor, cornice aperta sul canvas: le altezze delle due fasce da segnare. */
  fasceCornice?: { testata: number; piede: number; sfondoTestata?: string; sfondoPiede?: string };
  /** Editor, pagina con cornice (10-11-2026): testata e piede sono riservati
   *  alla cornice. In modifica si segnano con un bordo tratteggiato e un velo,
   *  e un oggetto della pagina che ci entra si colora di arancio. Solo guida
   *  d'editor: senza `onMove` (viewer, miniature) non si disegna niente. */
  corniceDellaPagina?: Cornice;
  /** Editor: l'immagine di sfondo dell'area attiva (25-10-2026), già composta
   *  (`oggettoSfondoArea`). Piena, non attenuata come la cornice: è quella che
   *  si vedrà dal vivo. */
  sfondoArea?: SynopticObject;
  /** Editor: si può lasciare qui un faceplate trascinato dal suo ramo. */
  accettaFaceplate?: boolean;
  /** False on a faceplate definition: its objects are drawn as faceplate
   *  children, which keep the page tone (no `tone_from_surface`). */
  surfaceRule?: boolean;
  /** Viewer: i dati a schermo sono in ritardo (§5-bis del piano
   *  2026-11-09-viewer-leggero). Tutti gli oggetti prendono lo stile «non
   *  aggiornato» dello stale. In modifica non vale: è un segnale per
   *  l'operatore, non per chi progetta. */
  nonAggiornato?: boolean;
}

interface DragState {
  objId: string;
  offsetX: number;
  offsetY: number;
  dx2?: number;
  dy2?: number;
  /** For pipe objects: initial waypoints captured at drag start so all points shift uniformly. */
  startPoints?: PipePoint[];
  /** Anchor object's own x/y at drag start — lets group-drag compute a
   *  stable delta (newX/newY minus these) instead of a cumulative one. */
  startX: number;
  startY: number;
  /** When the dragged object is part of a multi-selection: starting geometry
   *  of every OTHER selected object, so the same rigid delta applied to the
   *  anchor (after snapping/clamping) can be applied to the whole group. */
  groupStart?: { id: string; x: number; y: number; x2?: number; y2?: number; points?: PipePoint[] }[];
  /** T-52 — la gabbia su cui si misura il limite morbido: il rettangolo di
   *  TUTTO ciò che si trascina (oggetto, linea, pipe, o l'unione della
   *  multi-selezione) espresso come scostamento dall'origine che usa la
   *  matematica del drag — `obj.x/obj.y`, ma `points[0]` per le pipe — più le
   *  sue dimensioni. Una gabbia sola per il gruppo: trattenere ogni seguace
   *  per conto suo lo deformerebbe. */
  cage: { offX: number; offY: number; w: number; h: number };
  /** T-52 — assi già sganciati in questo trascinamento. Sganciato resta
   *  sganciato fino al rilascio: rearmare a metà gesto farebbe comportare la
   *  seconda metà del trascinamento diversamente dalla prima. */
  freedX: boolean;
  freedY: boolean;
}

interface ResizeState {
  objId: string;
  /** Box handles: "tl"|"tc"|"tr"|"ml"|"mr"|"bl"|"bc"|"br"
   *  Line endpoint handles: "p1"|"p2" */
  handle: string;
  startX: number;
  startY: number;
  startObj: { x: number; y: number; width: number; height: number; x2?: number; y2?: number };
  /** Testo semplice preso per una maniglia: al primo movimento diventa un
   *  riquadro vero (`text_wrap`), perché senza wrap `width`/`height` non li
   *  legge nessuno e il ridimensionamento non farebbe niente. Si accende sul
   *  MOVIMENTO e non sulla pressione: un clic senza trascinare non deve
   *  cambiare il tipo di oggetto sotto le mani di chi voleva solo selezionarlo. */
  accendiWrap?: boolean;
  /** F8.4 — rotazione dell'oggetto in gradi al momento della presa: il
   *  movimento del mouse va proiettato sugli assi LOCALI dell'oggetto,
   *  altrimenti trascinare la maniglia destra di un oggetto ruotato di 90°
   *  ne cambia l'altezza. Prima il resize era semplicemente disabilitato
   *  sugli oggetti ruotati. */
  rotation?: number;
  /** Segment drag (`seg-<i>`, phase B2, 02-12-2026): the points at the start
   *  of the drag, the field they belong to and how the segment may move. */
  segment?: {
    startPoints: PipePoint[];
    field: "points" | "motion_path";
    orthogonal: boolean;
    closed: boolean;
    fixedEnds: [boolean, boolean];
    /** A routed pipe: the exit segments of its joined ends (`EditablePath`). */
    routed?: Pick<EditablePath, "exits" | "stubs">;
  };
}

/** F8.4 — trascinamento della maniglia di rotazione. */
interface RotateState {
  objId: string;
  /** Centro di rotazione in coordinate pagina. */
  cx: number;
  cy: number;
  /** Rotazione iniziale e angolo del mouse all'inizio, per ruotare in delta. */
  startRotation: number;
  startAngle: number;
}

/** Active drag on an interior border of a `grid` object (between two
 *  columns or two rows). The user gets a single bracketed history entry
 *  per drag thanks to openInteraction/closeInteraction in startDrag. */
interface GridBorderResizeState {
  objId: string;
  axis: "col" | "row";
  /** Index of the border: between column `index-1` and `index` (col-axis)
   *  or between row `index-1` and `index` (row-axis). Valid 1..count-1. */
  index: number;
  /** Mouse clientX (col axis) or clientY (row axis) at startMouse. */
  startMouse: number;
  /** Pixel sizes of the two adjacent tracks at the start of the drag. */
  startA: number;
  startB: number;
  /** Snapshot of all column widths or row heights at start. */
  startSizes: number[];
}

/** Active drag on the internal border of a split (`cell.sub`) cell or
 *  any nested sub-cell. `path` addresses the SubGrid being resized: empty
 *  = the cell-level `sub`, `["a"]` = the SubGrid living inside slot a's
 *  `entry.sub`, and so on. */
interface SubBorderResizeState {
  objId: string;
  row: number;
  col: number;
  path: ("a" | "b")[];
  /** Orientation cached so handleMouseMove picks the right mouse axis
   *  without re-traversing the grid. */
  orientation: "rows" | "cols";
  startMouse: number;
  startRatio: number;
  /** Length (px) of the parent cell along the split axis at start. */
  cellPxSize: number;
}

/** Coordinates of an in-progress drag-selection rectangle (SVG space). */
interface SelRect {
  startX: number;
  startY: number;
  curX: number;
  curY: number;
  /** Shift alla pressione: il riquadro aggiunge alla selezione. */
  aggiungi?: boolean;
}

// ── SVG geometry helpers ──────────────────────────────────────────────────────

/** Convert polar angle (degrees from North/12-o'clock, clockwise) to Cartesian. */
function polar(cx: number, cy: number, r: number, angleDeg: number) {
  const rad = ((angleDeg - 90) * Math.PI) / 180;
  return { x: cx + r * Math.cos(rad), y: cy + r * Math.sin(rad) };
}

function clamp(v: number, lo: number, hi: number) {
  return Math.max(lo, Math.min(hi, v));
}

// ── Pipe helpers ──────────────────────────────────────────────────────────────

function blendHex(hex: string, with2: string, t: number): string {
  try {
    const p = (h: string) => {
      const c = h.replace("#", "");
      return [parseInt(c.slice(0, 2), 16), parseInt(c.slice(2, 4), 16), parseInt(c.slice(4, 6), 16)];
    };
    const [r1, g1, b1] = p(hex); const [r2, g2, b2] = p(with2);
    const r = Math.round(r1 + (r2 - r1) * t);
    const g = Math.round(g1 + (g2 - g1) * t);
    const b = Math.round(b1 + (b2 - b1) * t);
    return `#${r.toString(16).padStart(2, "0")}${g.toString(16).padStart(2, "0")}${b.toString(16).padStart(2, "0")}`;
  } catch { return hex; }
}
const lightenHex = (h: string) => blendHex(h, "#ffffff", 0.45);
const darkenHex  = (h: string) => blendHex(h, "#000000", 0.40);

function buildBezierPath(pts: PipePoint[]): string {
  if (pts.length < 2) return "";
  if (pts.length === 2) {
    const mx = (pts[0].x + pts[1].x) / 2, my = (pts[0].y + pts[1].y) / 2;
    return `M ${pts[0].x} ${pts[0].y} Q ${mx} ${my} ${pts[1].x} ${pts[1].y}`;
  }
  let d = `M ${pts[0].x} ${pts[0].y}`;
  const t = 0.35;
  for (let i = 0; i < pts.length - 1; i++) {
    const p0 = pts[Math.max(0, i - 1)];
    const p1 = pts[i];
    const p2 = pts[i + 1];
    const p3 = pts[Math.min(pts.length - 1, i + 2)];
    const cp1x = p1.x + (p2.x - p0.x) * t;
    const cp1y = p1.y + (p2.y - p0.y) * t;
    const cp2x = p2.x - (p3.x - p1.x) * t;
    const cp2y = p2.y - (p3.y - p1.y) * t;
    d += ` C ${cp1x.toFixed(1)} ${cp1y.toFixed(1)} ${cp2x.toFixed(1)} ${cp2y.toFixed(1)} ${p2.x} ${p2.y}`;
  }
  return d;
}

function buildPipeD(pts: PipePoint[], routing: string): string {
  if (pts.length < 2) return "";
  if (routing === "bezier") return buildBezierPath(pts);
  return `M ${pts[0].x} ${pts[0].y} ` + pts.slice(1).map((p) => `L ${p.x} ${p.y}`).join(" ");
}

// ── Quality helpers ───────────────────────────────────────────────────────────

/**
 * Stable sort by z_index (default 0). Objects with the same z keep their
 * original array order (later in the array → drawn on top within the tier).
 * SVG paints in document order, so the returned array matches "back-to-front".
 */
function sortByZ(objects: SynopticObject[]): SynopticObject[] {
  return objects
    .map((o, i) => ({ o, i }))
    .sort((a, b) => {
      const za = a.o.z_index ?? 0;
      const zb = b.o.z_index ?? 0;
      if (za !== zb) return za - zb;
      return a.i - b.i;
    })
    .map((x) => x.o);
}

/** Il lucchetto di un oggetto della pagina, finché ruolo, tag e tipi del
 *  progetto sono gli stessi (rilievo della revisione del 09-11-2026).
 *  `ruoloCheServe` cerca le soglie fra i tag del progetto con `find`: nel
 *  ciclo della radice girava per ogni oggetto a ogni messaggio, oggetti × tag,
 *  senza che niente di suo fosse cambiato. */
const lucchetti = new WeakMap<SynopticObject, {
  ruolo: string | null | undefined;
  tags: TagDef[] | undefined;
  tipi: readonly TypeDef[] | undefined;
  funzioni: readonly FunctionDef[] | undefined;
  esito: ReturnType<typeof ruoloCheServe>;
}>();
function lucchettoDi(
  obj: SynopticObject,
  ruolo: string | null | undefined,
  tags: TagDef[] | undefined,
  tipi: readonly TypeDef[] | undefined,
  funzioni?: readonly FunctionDef[],
): ReturnType<typeof ruoloCheServe> {
  const m = lucchetti.get(obj);
  if (m && m.ruolo === ruolo && m.tags === tags && m.tipi === tipi && m.funzioni === funzioni) return m.esito;
  const esito = ruoloCheServe(obj, ruolo, tags, tipi, funzioni);
  lucchetti.set(obj, { ruolo, tags, tipi, funzioni, esito });
  return esito;
}

/**
 * Resolve runtime visibility for an object.
 * If `visible_tag` is bound and present in tagValues, its value drives the
 * decision (truthy → visible). Otherwise the static `visible` flag wins
 * (default true). Edit mode uses this only to dim hidden objects; runtime
 * mode skips them entirely.
 */
function isObjectVisible(obj: SynopticObject, tagValues: Record<string, TagState>): boolean {
  if (obj.visible_tag && tagValues[obj.visible_tag]) {
    const v = tagValues[obj.visible_tag].value;
    if (typeof v === "boolean") return v;
    if (typeof v === "number")  return v !== 0;
    if (typeof v === "string")  return v.trim().length > 0;
    return Boolean(v);
  }
  return obj.visible !== false;
}

function qualityColor(
  quality: TagState["quality"],
  goodColor?: string, badColor?: string, uncertainColor?: string,
): string {
  if (quality === "Good") return goodColor ?? "#22c55e";
  if (quality === "Bad")  return badColor  ?? "#ef4444";
  return uncertainColor ?? "#eab308";
}

/** Determine fill color based on value vs thresholds. Returns null to use default. */
function thresholdColor(
  value: number,
  alarmLow?: number, warnLow?: number, warnHigh?: number, alarmHigh?: number,
): string | null {
  if (alarmHigh !== undefined && value >= alarmHigh) return "#ef4444";
  if (alarmLow  !== undefined && value <= alarmLow)  return "#ef4444";
  if (warnHigh  !== undefined && value >= warnHigh)  return "#eab308";
  if (warnLow   !== undefined && value <= warnLow)   return "#eab308";
  return null;
}


// `formatValue` moved to `canvas/formatValue.ts` (02-12-2026, phase B3): the
// pipe labels use it outside the canvas. Exported again here for the callers.
export { formatValue } from "@/canvas/formatValue";
import { formatValue } from "@/canvas/formatValue";

/** The value to show for the tag `id`: its label (`value_labels`, an enum of
 *  a PLC: 2 → «BLUE») when it has one, otherwise the value itself. */
function conEtichetta(
  descrizioni: Map<string, DescrizioneTag> | undefined,
  id: string | undefined,
  value: number | string | boolean,
): number | string | boolean {
  return etichettaDelValore(descrizioni, id, value) ?? value;
}

/** Il testo che un oggetto `text` mostra davvero: valore del tag formattato se
 *  ce n'è uno, altrimenti il testo statico, altrimenti il segnaposto. Estratto
 *  perché lo usano sia il disegno sia il riquadro delle maniglie, e devono
 *  concordare. */
function contenutoTesto(
  obj: SynopticObject,
  tagValues: Record<string, TagState>,
  descrizioni?: Map<string, DescrizioneTag>,
): string {
  const tv = obj.tag ? tagValues[obj.tag] : undefined;
  return tv != null
    ? formatValue(conEtichetta(descrizioni, obj.tag, tv.value), obj.format ?? "{value}")
    : (obj.text ?? obj.tag ?? "Testo");
}

// ── Binding resolver ─────────────────────────────────────────────────────────

/**
 * Returns a CSS `transition` style for the four CSS-animatable visual props
 * (fill / stroke / opacity / transform) when the object has a positive
 * `transition_duration_ms`. Returns undefined otherwise — the spread becomes
 * a no-op. Easing is fixed to `ease-out` (good for snap-to-target feel).
 */
function transitionStyle(obj: SynopticObject): React.CSSProperties | undefined {
  const ms = obj.transition_duration_ms;
  if (!ms || ms <= 0) return undefined;
  return {
    transition: `fill ${ms}ms ease-out, stroke ${ms}ms ease-out, opacity ${ms}ms ease-out, transform ${ms}ms ease-out`,
  };
}

/**
 * Applies `obj.bindings` overrides: for each entry whose tag has a live value,
 * replaces the corresponding top-level prop with the live value.
 * Boolean-typed props (visible, flip_h, flip_v) are coerced via truthy logic.
 * Returns the same object reference when there is nothing to resolve.
 */
/** F1.2: il tag è la fonte di verità — unità, range e limiti definiti sul
 *  TagDef diventano i default del widget; i campi impostati sull'oggetto
 *  restano override locali. Un solo punto d'innesto: tutti i branch di
 *  rendering continuano a leggere obj.unit/min/max/soglie come prima. */
/** Il cerchio del LED dentro il suo riquadro (03-11-2026): diametro = lato
 *  minore, centrato. Prima il web disegnava un cerchio di diametro W (con W=200
 *  H=40 usciva dalla pagina) e il pannello un'ellisse W×H. Gemello di
 *  `geometria_led` in lvgl_render.rs. */
export function geometriaLed(obj: Pick<SynopticObject, "x" | "y" | "width" | "height">): { x: number; y: number; d: number } {
  const w = obj.width ?? 24;
  const h = obj.height ?? w;
  const d = Math.min(w, h);
  return { x: obj.x + (w - d) / 2, y: obj.y + (h - d) / 2, d };
}

function applyTagDefaults(obj: SynopticObject, def: DescrizioneTag | undefined): SynopticObject {
  if (!def) return obj;
  const merged = { ...obj } as Record<string, unknown>;
  for (const chiave of Object.keys(PREDEFINITI_DAL_TAG)) {
    const v = dalTag(def, chiave);
    if (merged[chiave] === undefined && v !== undefined) merged[chiave] = v;
  }
  return merged as unknown as SynopticObject;
}

/** F3.1 — ranking dei ruoli per il gating per-oggetto. Anonimo (null) sta
 *  sotto Viewer: in modalità no-auth whoami() restituisce un Admin sintetico,
 *  quindi null capita solo a un viewer anonimo con auth attiva. */
const ROLE_RANK: Record<string, number> = { Viewer: 0, Operator: 1, Supervisor: 2, Admin: 3 };
export function isRoleAllowed(minRole: string | undefined, role: string | null | undefined): boolean {
  if (!minRole) return true;
  const have = role ? (ROLE_RANK[role] ?? -1) : -1;
  return have >= (ROLE_RANK[minRole] ?? 0);
}

/** Lo stile «non aggiornato» (F4.3): dello stale, del Bad in grigio, del fuori
 *  pagina e, dal 09-11-2026, di tutta la pagina quando i dati sono in ritardo. */
const STILE_NON_AGGIORNATO = { filter: "grayscale(0.9)", opacity: 0.55 } as const;

/** Tipi che disegnano già da soli il QDot dentro il proprio branch (default
 *  attivo per retro-compatibilità). Sugli ALTRI tipi il QDot è opt-in
 *  esplicito (quality_dot: true) e lo disegna il wrapper universale (F4.3). */
export const QDOT_BUILTIN_TYPES = new Set<string>([
  "rect", "ellipse", "pipe", "text", "state_lamp", "progress_bar", "gauge", "text_list", "kpi_tile",
]);

function resolveObject(obj: SynopticObject, tagValues: Record<string, TagState>): SynopticObject {
  if (!obj.bindings) return obj;
  const entries = Object.entries(obj.bindings);
  if (entries.length === 0) return obj;
  const BOOL_PROPS = new Set(["visible", "flip_h", "flip_v"]);
  const patch: Partial<SynopticObject> = {};
  for (const [prop, spec] of entries) {
    // F2: tre forme — stringa (tag 1:1, storica), {tag,+scaling}, {expr}.
    let v: unknown;
    if (typeof spec === "string") {
      const tv = tagValues[spec];
      if (!tv) continue;
      v = tv.value;
    } else if (spec.expr) {
      const r = evalExpr(spec.expr, tagValues);
      if (r === null) continue; // espressione rotta o tag mancanti: tieni lo statico
      v = r;
    } else if (spec.tag) {
      const tv = tagValues[spec.tag];
      if (!tv) continue;
      v = tv.value;
      if (typeof v === "number" &&
          spec.in_min !== undefined && spec.in_max !== undefined &&
          spec.out_min !== undefined && spec.out_max !== undefined &&
          spec.in_max !== spec.in_min) {
        let scaled = spec.out_min + (v - spec.in_min) * (spec.out_max - spec.out_min) / (spec.in_max - spec.in_min);
        if (spec.clamp !== false) {
          const lo = Math.min(spec.out_min, spec.out_max);
          const hi = Math.max(spec.out_min, spec.out_max);
          scaled = Math.min(Math.max(scaled, lo), hi);
        }
        v = scaled;
      }
    } else {
      continue;
    }
    if (BOOL_PROPS.has(prop)) {
      const b = typeof v === "boolean" ? v : typeof v === "number" ? v !== 0 : String(v).trim().length > 0;
      (patch as Record<string, unknown>)[prop] = b;
    } else {
      (patch as Record<string, unknown>)[prop] = v;
    }
  }
  return Object.keys(patch).length > 0 ? { ...obj, ...patch } : obj;
}

/**
 * Wraps `content` in a `<g>` with rotation/flip/opacity transforms when any
 * are significant. Returns `content` unwrapped when nothing to apply.
 * Center of rotation = bounding-box centre (obj.x + w/2, obj.y + h/2).
 */
function applyTransform(obj: SynopticObject, w: number, h: number, content: React.ReactNode): React.ReactNode {
  const rot     = obj.rotation ?? 0;
  const sx      = obj.flip_h   ? -1 : 1;
  const sy      = obj.flip_v   ? -1 : 1;
  // L'opacità non sta più qui (26-09-2026): la applica `LuceOggetto` a ogni
  // tipo, non solo ai 14 che chiamano questa funzione.
  const hasRotFlip = rot !== 0 || sx !== 1 || sy !== 1;
  const txStyle    = transitionStyle(obj);
  // Wrap when there is geometry to apply OR when a transition is active —
  // the latter case ensures binding-driven rotation changes animate
  // smoothly even if the static values are defaults (rot=0).
  if (!hasRotFlip && !txStyle) return content;
  const cx = obj.x + w / 2;
  const cy = obj.y + h / 2;
  const transform = hasRotFlip
    ? `rotate(${rot} ${cx} ${cy}) translate(${cx} ${cy}) scale(${sx} ${sy}) translate(${-cx} ${-cy})`
    : undefined;
  return (
    <g transform={transform} style={txStyle}>
      {content}
    </g>
  );
}

// ── Quality dot overlay ───────────────────────────────────────────────────────

/** Dove sta il pallino di qualità di un testo a una riga, che non ha riquadro:
 *  `x` è il punto d'ancoraggio, non il bordo sinistro. Con `start` il testo
 *  parte da `x` e il pallino gli sta davanti; con `end` il testo **finisce** a
 *  `x`, e a `x - 10` il pallino cadeva sopra le ultime lettere («km/h», «°»:
 *  collaudo della rc.12, 11-11-2026), quindi va dopo. Con `middle` va dopo la
 *  fine stimata, con la stessa larghezza approssimata della selezione. */
export function xPallinoTesto(x: number, anchor: string, larghezzaStimata: number): number {
  if (anchor === "end") return x + 8;
  if (anchor === "middle") return x + larghezzaStimata / 2 + 8;
  return x - 10;
}

function QDot({ x, y, quality, goodColor, badColor, uncertainColor }: {
  x: number; y: number; quality: TagState["quality"];
  goodColor?: string; badColor?: string; uncertainColor?: string;
}) {
  return (
    <circle cx={x} cy={y} r={5}
      fill={qualityColor(quality, goodColor, badColor, uncertainColor)}
      style={{ pointerEvents: "none" }} />
  );
}

/** A Bad value in a table cell: the grey of the text and the "?" after it. */
const BAD_CELL_GREY = "var(--brand-text-muted, #94a3b8)";
const BAD_CELL_MARK: React.CSSProperties = {
  display: "inline-block", marginLeft: 4, width: BAD_MARK.r * 2, height: BAD_MARK.r * 2,
  lineHeight: `${BAD_MARK.r * 2 - 2}px`, borderRadius: BAD_MARK.r, boxSizing: "border-box",
  background: BAD_MARK.fill, border: `1px solid ${BAD_MARK.stroke}`, color: BAD_MARK.text,
  fontSize: BAD_MARK.fontSize - 1, fontWeight: 700, textAlign: "center", verticalAlign: "middle",
};

/** The "?" of a Bad value (`canvas/badMark.ts`): a dark disc with a light
 *  border, so it reads on a light and on a dark page. */
function BadMark({ x, y }: { x: number; y: number }) {
  return (
    <g style={{ pointerEvents: "none" }} data-bad-mark="1">
      <circle cx={x} cy={y} r={BAD_MARK.r} fill={BAD_MARK.fill} stroke={BAD_MARK.stroke} strokeWidth={1} />
      <text x={x} y={y} textAnchor="middle" dominantBaseline="central" fontSize={BAD_MARK.fontSize}
        fontWeight={700} fill={BAD_MARK.text} fontFamily="sans-serif">?</text>
    </g>
  );
}

// ── SvgCanvas root ────────────────────────────────────────────────────────────

/** Ogni quanto lo store riceve la posizione mentre si trascina: come
 *  `INTERVALLO_SELETTORE_MS` dei selettori colore (`editor/CampoColore.tsx`). */
const INTERVALLO_TRASCINAMENTO_MS = 100;

// I default delle prop, uno per modulo e non uno per disegno: `SvgObject` è
// memo e confronta per riferimento, e un `[]` nuovo a ogni giro lo farebbe
// ridisegnare sempre (piano «viewer leggero», passo 5b).
const NESSUN_VALORE: Record<string, TagState> = {};
const NESSUN_SIMBOLO: CustomSymbol[] = [];
const NESSUN_FACEPLATE: FaceplateDef[] = [];

export function SvgCanvas({
  objects: oggettiDelProgetto,
  tagValues = NESSUN_VALORE,
  // Il default resta (lo usano una quarantina di punti, `defaultObjectTextColor`
  // compreso), ma serve anche sapere se la prop **è stata data**: vedi
  // `pageFillOn` più sotto — la miniatura del LeftPanel monta questo componente
  // in ramo viewer `ratio` senza passarla, e dipingerle addosso il default
  // sarebbe un colore inventato.
  background: backgroundProp,
  selectedId,
  selectedIds,
  gridSize = 10,
  snapEnabled = true,
  gridColor = "#1e293b",
  customSymbols = NESSUN_SIMBOLO,
  faceplates = NESSUN_FACEPLATE,
  pageWidth,
  pageHeight,
  sizeMode = "fixed",
  pageId,
  selectedCell,
  selectedCellChild,
  selectedCellRange,
  selectedSubCell,
  onSelect,
  onSelectMany,
  gruppoAperto,
  gruppi,
  onApriGruppo,
  onMove,
  onWriteTag,
  onScript,
  onNavigate,
  onButtonAction,
  onSelectCell,
  onSelectCellChild,
  onSelectCellRange,
  onSelectSubCell,
  viewApi,
  onZoomChange,
  fitPageSize = null,
  fitScale = 1,
  sottofondo,
  fasceCornice,
  corniceDellaPagina,
  sfondoArea,
  accettaFaceplate = false,
  surfaceRule = true,
  nonAggiornato = false,
}: SvgCanvasProps) {
  const { t } = useTranslation();
  // **Il trascinamento fluido** (02-11-2026, lo stesso difetto dei selettori
  // colore del 31-10): ogni movimento del mouse scriveva il progetto nello
  // store, e su CasaDemo ridisegnare tutto l'editor a ogni pixel lasciava
  // il simbolo indietro rispetto al cursore. Ora il canvas disegna subito la
  // posizione nuova (`anteprima`), e lo store la riceve al massimo ogni
  // `INTERVALLO_TRASCINAMENTO_MS` — sempre l'ultima, e per intero al rilascio.
  const [anteprima, setAnteprima] = useState<Record<string, Partial<SynopticObject>> | null>(null);
  const objects = useMemo(
    () => (anteprima ? oggettiDelProgetto.map((o) => (anteprima[o.id] ? { ...o, ...anteprima[o.id] } : o)) : oggettiDelProgetto),
    [oggettiDelProgetto, anteprima],
  );
  // The page objects plus the children of the faceplate instances as anchors
  // of the pipe ends (phase B4 point 4): in edit every instance, for the
  // magnet; at run time only those a pipe joins.
  const editingAnchors = !!onMove;
  const anchors = useMemo(
    () => withFaceplateChildren(objects, faceplates, editingAnchors),
    [objects, faceplates, editingAnchors],
  );
  // L'ordine di disegno cambia solo con gli oggetti, non a ogni messaggio.
  const ordinati = useMemo(() => sortByZ(objects), [objects]);
  // Gli oggetti della pagina dentro testata o piede della cornice (10-11-2026),
  // con la geometria del validatore: in modifica si colorano di arancio, anche
  // mentre si trascinano (`objects` porta già l'anteprima del trascinamento).
  const corniceInModifica = onMove ? corniceDellaPagina : undefined;
  const inFascia = useMemo(
    () => (corniceInModifica
      ? new Set(oggettiNelleFasce(objects, corniceInModifica).map((i) => i.id))
      : null),
    [corniceInModifica, objects],
  );
  // The free area of the frame of the page in edit (16-12-2026): its edges
  // are candidates of the magnet, and a corner gives `area_anchor`.
  const areaInEdit = useMemo(() => (corniceInModifica ? freeArea(corniceInModifica) : null), [corniceInModifica]);
  const inSospeso =useRef<Record<string, Partial<SynopticObject>>>({});
  const timerScrittura = useRef<ReturnType<typeof setTimeout> | null>(null);
  const onMoveCorrente = useRef(onMove);
  onMoveCorrente.current = onMove;
  const scriviSospesi = () => {
    if (timerScrittura.current) clearTimeout(timerScrittura.current);
    timerScrittura.current = null;
    const p = inSospeso.current;
    inSospeso.current = {};
    for (const [id, patch] of Object.entries(p)) onMoveCorrente.current?.(id, patch);
  };
  const muovi = (id: string, patch: Partial<SynopticObject>) => {
    inSospeso.current[id] = { ...inSospeso.current[id], ...patch };
    setAnteprima((a) => ({ ...(a ?? {}), [id]: { ...(a?.[id] ?? {}), ...patch } }));
    if (!timerScrittura.current) timerScrittura.current = setTimeout(scriviSospesi, INTERVALLO_TRASCINAMENTO_MS);
  };
  useEffect(() => () => { if (timerScrittura.current) clearTimeout(timerScrittura.current); }, []);
  // Il default storico del componente, ripristinato subito: tutto il resto del
  // file lo usa come prima. L'unico posto che guarda `backgroundProp` grezzo è
  // `pageFillOn`.
  const background = backgroundProp ?? SFONDO_PREDEFINITO;
  // The tone of each clock from the surface under it (`tone_from_surface`),
  // on the page as the server composes it: area image, frame bands, frame
  // objects, page objects. Once per change of the objects, not per object.
  const styleOverride = useContext(ObjectStyleOverride);
  const projectStyleName = useAppStore((s) => s.project?.object_style?.name);
  const surfaceStyle = styleOverride ?? projectStyleName;
  const testata = fasceCornice?.testata ?? 0;
  const piede = fasceCornice?.piede ?? 0;
  const sfondoTestata = fasceCornice?.sfondoTestata;
  const sfondoPiede = fasceCornice?.sfondoPiede;
  const tonesOfSurface = useMemo(() => {
    if (!surfaceRule) return new Map<string, boolean>();
    // A frame open on the canvas: its bands, as `componi` adds them under a page.
    const bands: SynopticObject[] = [];
    if (pageWidth && pageHeight) {
      if (sfondoTestata && testata > 0) {
        bands.push({ id: "_testata", type: "rect", x: 0, y: 0, width: pageWidth, height: testata, fill: sfondoTestata } as SynopticObject);
      }
      if (sfondoPiede && piede > 0) {
        bands.push({ id: "_piede", type: "rect", x: 0, y: pageHeight - piede, width: pageWidth, height: piede, fill: sfondoPiede } as SynopticObject);
      }
    }
    return surfaceTones([...(sfondoArea ? [sfondoArea] : []), ...bands, ...(sottofondo ?? []), ...objects], surfaceStyle, isDarkPage(background));
  }, [surfaceRule, objects, sottofondo, sfondoArea, testata, piede, sfondoTestata, sfondoPiede, pageWidth, pageHeight, surfaceStyle, background]);
  // Resolved selection set: prefer the explicit array, fall back to the
  // legacy single-id prop, then to "nothing selected".
  const selIds = selectedIds ?? (selectedId ? [selectedId] : []);
  const selSet = new Set(selIds);

  // F3.1: ruolo dell'utente del viewer per il gating per-oggetto.
  const viewerRole = useAppStore((s) => s.authRole);
  // R7 (04-11-2026): le soglie delle variabili, per il lucchetto sui comandi.
  const tagsProgetto = useAppStore((s) => s.project?.tags);
  const tipiProgetto = useAppStore((s) => s.project?.types);
  const funzioniProgetto = useAppStore((s) => s.project?.functions);
  // The labels of the values (`value_labels`) for the texts measured here.
  const descrizioniProgetto = tagsProgetto ? descrizioniDeiTag(tagsProgetto, tipiProgetto) : undefined;
  // D (2026-08-23): cattura waypoint dal canvas (motion_path). Esc esce.
  const captureTarget = useAppStore((s) => s.capturePathTarget);
  // Polilinea a clic (26-09-2026): come la cattura, i clic non selezionano ma
  // posano punti. Doppio clic o Invio finiscono, Esc annulla.
  const polilineaInDisegno = useAppStore((s) => s.polilineaInDisegno);
  // Solo nel canvas che si modifica (02-11-2026): le miniature delle pagine
  // nell'albero sono SvgCanvas anche loro, e ognuna mostrava l'aiuto.
  const inDisegno = polilineaInDisegno !== null && !!onMove;
  const [puntoMouse, setPuntoMouse] = useState<{ x: number; y: number; dritto?: boolean } | null>(null);
  const finisciPolilinea = (annulla: boolean) => {
    const st = useAppStore.getState();
    const id = st.polilineaInDisegno;
    st.setPolilineaInDisegno(null);
    setPuntoMouse(null);
    if (!id || id === "nuova") return;
    const o = objects.find((x) => x.id === id);
    // Meno di due punti non è una polilinea: si toglie anche senza Esc.
    if (annulla || puntiMovimento(o?.points).length < 2) {
      st.selectObject(id);
      st.deleteSelection();
      return;
    }
    // Il capo d'arrivo si aggancia **solo se è vicino** a una bocca o al
    // riquadro di un oggetto (scelta del maintainer, 20-10-2026): un tubo che
    // finisce nel vuoto deve restare possibile. Stesso raggio e stessa calamita
    // del trascinamento dei capi.
    if (o?.type === "pipe") {
      const punti = puntiMovimento(o.points);
      const b = calamita(bersagli(anchors, o.id), punti[punti.length - 1], 12 / viewT.zoom);
      if (b) {
        st.updateObject(o.id, {
          points: punti.map((q, i) => (i === punti.length - 1 ? { ...q, x: b.x, y: b.y } : q)),
          to_obj_id: b.objId,
          to_port: b.porta,
        });
      }
    }
  };
  useEffect(() => {
    if (!inDisegno) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") { e.preventDefault(); finisciPolilinea(true); }
      if (e.key === "Enter") { e.preventDefault(); finisciPolilinea(false); }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });
  // Toggle "Anteprima effetti": blink/motion/bordi/stale anche in edit.
  const previewEffects = useAppStore((s) => s.previewEffects);
  // Crocino del waypoint attivo (focus/modifica di una cella della tabella).
  const motionMarker = useAppStore((s) => s.motionMarker);
  // T-53 — il tracciato del percorso di movimento, modificabile qui sopra.
  const mostraTracciato   = useAppStore((s) => s.mostraTracciato);
  const waypointScelto    = useAppStore((s) => s.waypointScelto);
  const segmentoScelto    = useAppStore((s) => s.segmentoScelto);
  const setWaypointScelto = useAppStore((s) => s.setWaypointScelto);
  const setSegmentoScelto = useAppStore((s) => s.setSegmentoScelto);
  /** The point whose right-click menu is open (phase B2, 02-12-2026). */
  const [pointMenu, setPointMenu] = useState<{ objectId: string; index: number } | null>(null);
  // The menu belongs to the selected path: another selection closes it.
  useEffect(() => { setPointMenu(null); }, [selIds.join(",")]);
  useEffect(() => {
    if (!captureTarget) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") useAppStore.getState().setCapturePathTarget(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [captureTarget]);
  // F4.2: indice tag→allarme attivo (severità, ack) dagli allarmi live.
  // Preferisce l'allarme non riconosciuto quando lo stesso tag ne ha più d'uno.
  const alarmsMapAll = useAppStore((s) => s.alarms);
  const alarmByTag = useMemo(() => {
    const m = new Map<string, { severity?: AlarmSeverity; acked: boolean }>();
    for (const a of Object.values(alarmsMapAll)) {
      if (!a.active || !a.def.tag) continue;
      const prev = m.get(a.def.tag);
      if (!prev || (prev.acked && !a.acknowledged)) {
        m.set(a.def.tag, { severity: a.def.severity, acked: a.acknowledged });
      }
    }
    return m;
  }, [alarmsMapAll]);
  // F4.3: orologio a 1 s SOLO se qualche oggetto dichiara stale_after_s —
  // un tag stale smette di aggiornarsi, quindi senza tick non ri-renderizza
  // mai e lo stale non verrebbe mai rilevato.
  const needsStaleTick = objects.some((o) => o.stale_after_s !== undefined);
  const [nowMs, setNowMs] = useState(() => Date.now());
  useEffect(() => {
    if (!needsStaleTick) return;
    const id = setInterval(() => setNowMs(Date.now()), 1000);
    return () => clearInterval(id);
  }, [needsStaleTick]);
  // Bracketed-interaction helpers — coalesce drag/resize into a single
  // history entry per gesture rather than per pixel.
  const beginInteraction = useAppStore((s) => s.beginInteraction);
  const endInteraction = useAppStore((s) => s.endInteraction);
  const resizeSubBorderAction = useAppStore((s) => s.resizeSubBorder);
  // Tracks whether we actually opened an interaction this gesture, so
  // endDrag only closes one when one was opened.
  const interactionOpen = useRef(false);
  const openInteraction = (label: string, labelArgs?: Record<string, string | number>) => {
    if (interactionOpen.current) return;
    beginInteraction(label, labelArgs);
    interactionOpen.current = true;
  };
  const closeInteraction = () => {
    if (!interactionOpen.current) return;
    endInteraction();
    interactionOpen.current = false;
  };

  // Object drag state
  const dragRef = useRef<DragState | null>(null);
  // Resize handle drag state
  const resizeRef = useRef<ResizeState | null>(null);
  const rotateRef = useRef<RotateState | null>(null);
  // Grid interior-border resize state (drag between columns or between rows).
  const gridBorderRef = useRef<GridBorderResizeState | null>(null);
  // Sub-grid (split cell) interior border resize state.
  const subBorderRef = useRef<SubBorderResizeState | null>(null);

  // Selection-rectangle drag state. `selDragRef` tracks the active drag for
  // event handlers (always up-to-date); `selRect` drives the visual overlay.
  const selDragRef     = useRef<SelRect | null>(null);
  const [selRect, setSelRect] = useState<SelRect | null>(null);
  // La calamita dei tubi (15-10-2026): mentre si trascina un capo, il tubo e il
  // bersaglio su cui si aggancerebbe (null = capo libero).
  const [capoInPresa, setCapoInPresa] = useState<{ pipeId: string; bersaglio: Bersaglio | null } | null>(null);
  const [expandedTrendObj, setExpandedTrendObj] = useState<SynopticObject | null>(null);
  // Le tracce del trend espanso, fatte una volta per apertura: la radice si
  // ridisegna a ogni messaggio, e array nuovi rifanno tutto il disegno del
  // `TrendCanvas` (piano «viewer leggero», passo 5e).
  const serieEspanse = useMemo(() => {
    const tracce = expandedTrendObj ? trendTraces(expandedTrendObj).filter((tr) => tr.tag) : [];
    return {
      tags: tracce.map((tr) => tr.tag),
      etichette: tracce.map((tr) => tr.label ?? tr.tag),
      stili: tracce,
      unita: tracce.map((tr) => tr.unit),
      decimali: tracce.map((tr) => tr.decimals),
    };
  }, [expandedTrendObj]);
  // The live quality of each trace of the expanded trend too: over 15
  // minutes the buckets carry no quality, and a Bad tag was again a flat line
  // with its number (review of the rc.30, 23-11-2026). Same reference until a
  // quality changes, like the trend in the page.
  const expandedQualityKey = expandedTrendObj ? serieEspanse.tags.map((tag) => tagValues[tag]?.quality ?? "").join("|") : "";
  const expandedLiveQualities = useMemo(
    () => (expandedQualityKey ? expandedQualityKey.split("|").map((q) => (q || undefined) as TagState["quality"] | undefined) : undefined),
    [expandedQualityKey],
  );
  // F6.3: popup faceplate aperto da un'azione open_faceplate (uno alla volta).
  const [popupFaceplate, setPopupFaceplate] = useState<{ id: string; params: Record<string, string> } | null>(null);
  // Set to true when a rect-selection just completed so the SVG onClick
  // (which fires on every mouseup) does not deselect the result.
  const suppressClick  = useRef(false);
  const etichettaScelta = useAppStore((s) => s.selectedPipeLabel);

  // Zoom + pan (edit mode only). Use refs for event handler closures +
  // state for render. panDragRef: middle-click panning.
  const svgRef   = useRef<SVGSVGElement>(null);
  const zoomRef  = useRef(1);
  const panRef   = useRef({ x: 0, y: 0 });
  const [viewT, setViewT] = useState({ zoom: 1, panX: 0, panY: 0 });
  const panDragRef = useRef<{ startCX: number; startCY: number; startPX: number; startPY: number } | null>(null);
  const [mousePos, setMousePos] = useState<{ x: number; y: number } | null>(null);
  const [snapLines, setSnapLines] = useState<{ x: number | null; y: number | null }>({ x: null, y: null });

  // ── Rulers + guides ──
  // Guides are page-local px coordinates (SVG user space). Persisted in
  // localStorage keyed by pageId — not in project.yaml (deliberate: guides
  // are an editor convenience, not part of the published synoptic).
  // RULER_PX is the strip thickness (top + left). Stored as a constant so
  // hit-testing, render, and snap-delete zone all agree.
  const RULER_PX = 20;
  type Guide = { id: string; axis: "h" | "v"; pos: number };
  // In the store, not local state: the toolbar toggles the same flag as the
  // corner square below, and a discrete toggle is cheap to keep global.
  const showRulers   = useAppStore((s) => s.showRulers);
  const toggleRulers = useAppStore((s) => s.toggleRulers);
  const [guides, setGuides] = useState<Guide[]>([]);
  // Track which guide (if any) is being dragged. `pendingAxis` is set during
  // a brand-new drag from a ruler (no id yet); the guide is committed on
  // mouse-up.
  const guideDragRef = useRef<{ id: string | null; axis: "h" | "v"; startPos: number } | null>(null);
  const [draggingGuide, setDraggingGuide] = useState<{ axis: "h" | "v"; pos: number; deleting: boolean } | null>(null);

  // Load guides whenever the active page changes
  useEffect(() => {
    if (!pageId) { setGuides([]); return; }
    try {
      const raw = localStorage.getItem(`hmi.canvas.guides.${pageId}`);
      setGuides(raw ? JSON.parse(raw) : []);
    } catch { setGuides([]); }
  }, [pageId]);

  // Persist on every change (debounce not needed — guides change at most
  // a few times per second during a drag, and localStorage writes are sync).
  const persistGuides = (next: Guide[]) => {
    setGuides(next);
    if (!pageId) return;
    try { localStorage.setItem(`hmi.canvas.guides.${pageId}`, JSON.stringify(next)); }
    catch { /* quota — ignore */ }
  };

  // Single point where zoom/pan change. Reports the zoom factor upward only
  // when it actually changed, so a pan (which reuses the current z) never
  // re-renders the parent.
  const lastReportedZoom = useRef(1);
  const applyView = (z: number, px: number, py: number) => {
    zoomRef.current = z;
    panRef.current = { x: px, y: py };
    setViewT({ zoom: z, panX: px, panY: py });
    if (z !== lastReportedZoom.current) {
      lastReportedZoom.current = z;
      onZoomChange?.(z);
    }
  };

  /** Zoom to `newZ` keeping the point under (cx, cy) — element-relative screen
   *  px — fixed. Shared by the wheel gesture and the toolbar. */
  const zoomAt = (newZ: number, cx: number, cy: number) => {
    const oldZ = zoomRef.current;
    const z = Math.max(0.1, Math.min(8, newZ));
    const svgX = (cx - panRef.current.x) / oldZ;
    const svgY = (cy - panRef.current.y) / oldZ;
    applyView(z, cx - svgX * z, cy - svgY * z);
  };

  /** Toolbar/slider entry point: zoom about the centre of the drawing area. */
  const setZoomCentered = (z: number) => {
    const el = svgRef.current;
    if (!el) return;
    const rOff = showRulers ? RULER_PX : 0;
    zoomAt(z, (el.clientWidth + rOff) / 2, (el.clientHeight + rOff) / 2);
  };

  const fitObjects = () => {
    const el = svgRef.current;
    if (!el || objects.length === 0) { applyView(1, 0, 0); return; }
    let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
    for (const o of objects) {
      const bb = objBBox(o);
      minX = Math.min(minX, bb.x1); minY = Math.min(minY, bb.y1);
      maxX = Math.max(maxX, bb.x2); maxY = Math.max(maxY, bb.y2);
    }
    const W = maxX - minX; const H = maxY - minY;
    const cw = el.clientWidth; const ch = el.clientHeight;
    const z = Math.max(0.1, Math.min(4, Math.min(cw / (W + 80), ch / (H + 80))));
    applyView(z, (cw - W * z) / 2 - minX * z, (ch - H * z) / 2 - minY * z);
  };

  /** Fit the whole page — the "get me back to the whole drawing" affordance.
   *  Without a declared page size (fluid mode) there is nothing to fit, so
   *  fall back to the object bounding box. */
  const fitPage = () => {
    const el = svgRef.current;
    if (!el || !fitPageSize) { fitObjects(); return; }
    const { width: W, height: H } = fitPageSize;
    const rOff = showRulers ? RULER_PX : 0;
    const MARGIN = 24;                       // breathing room, screen px per side
    const cw = el.clientWidth, ch = el.clientHeight;
    const availW = Math.max(50, cw - rOff - 2 * MARGIN);
    const availH = Math.max(50, ch - rOff - 2 * MARGIN);
    const z = Math.max(0.1, Math.min(4, Math.min(availW / W, availH / H)));
    applyView(z, rOff + (cw - rOff - W * z) / 2, rOff + (ch - rOff - H * z) / 2);
  };

  // Ctrl+Shift+0 must fit the CURRENT page: the keydown handler below is
  // registered once, so it reaches fitPage through a ref instead of its
  // captured closure.
  const fitPageRef = useRef(fitPage);
  fitPageRef.current = fitPage;

  // A page opens fitted to the editor area, so the whole page is visible at
  // once (maintainer, 09-12-2026). Only in edit mode, once per page: zoom and
  // pan after that stay with the user. When the canvas has no size yet (first
  // layout), wait for the first size that is not zero.
  const editMode = !!onMove;
  useEffect(() => {
    if (!editMode || !pageId) return;
    const el = svgRef.current;
    if (!el) return;
    if (el.clientWidth > 0 && el.clientHeight > 0) { fitPageRef.current(); return; }
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(() => {
      if (el.clientWidth > 0 && el.clientHeight > 0) { ro.disconnect(); fitPageRef.current(); }
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, [pageId, editMode]);

  // No dependency array on purpose: fitPage must always see the current
  // `fitPageSize`, otherwise it keeps fitting the previous page after a
  // page switch.
  useImperativeHandle(viewApi, () => ({
    setZoom: setZoomCentered,
    resetView: () => applyView(1, 0, 0),
    fitPage,
    fitObjects,
  }));

  // Non-passive wheel listener for zoom + pan via scroll.
  // The handler closes over the first `zoomAt`/`fitPage`; that is fine (and
  // deliberate) because they only touch refs and the stable setViewT — don't
  // "fix" this by adding dependencies, it would re-register on every render.
  useEffect(() => {
    if (!onMove) return; // only in edit mode
    const el = svgRef.current;
    if (!el) return;
    const handler = (e: WheelEvent) => {
      e.preventDefault();
      const rect = el.getBoundingClientRect();
      const cx = e.clientX - rect.left;
      const cy = e.clientY - rect.top;
      if (e.ctrlKey) {
        // Zoom centred on cursor
        const factor = e.deltaY > 0 ? 1 / 1.1 : 1.1;
        zoomAt(zoomRef.current * factor, cx, cy);
      } else {
        // Pan
        const dx = e.shiftKey ? -e.deltaY : -e.deltaX;
        const dy = e.shiftKey ?  0        : -e.deltaY;
        applyView(zoomRef.current, panRef.current.x + dx, panRef.current.y + dy);
      }
    };
    const resetHandler = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key === "0") { e.preventDefault(); fitPageRef.current(); }
      else if ((e.ctrlKey || e.metaKey) && e.key === "0") { e.preventDefault(); applyView(1, 0, 0); }
    };
    el.addEventListener("wheel", handler, { passive: false });
    window.addEventListener("keydown", resetHandler);
    return () => { el.removeEventListener("wheel", handler); window.removeEventListener("keydown", resetHandler); };
  }, [onMove]);

  /** Convert screen coordinates (relative to SVG element) to SVG user-space. */
  const toSvg = (screenX: number, screenY: number) => ({
    x: (screenX - panRef.current.x) / zoomRef.current,
    y: (screenY - panRef.current.y) / zoomRef.current,
  });

  const snap = (v: number) =>
    snapEnabled && gridSize > 0 ? Math.round(v / gridSize) * gridSize : v;

  // Il centro di ciò che si vede, per chi aggiunge un oggetto dalla palette
  // (20-10-2026). Si registra invece di passare per lo store: cambia a ogni
  // scatto di rotellina, e nello store farebbe ridisegnare tutta la shell.
  // L'effetto non ha dipendenze apposta — si riregistra a ogni disegno, così
  // la chiusura legge sempre pan e zoom di adesso.
  useEffect(() => {
    registraCentroVista(() => {
      const r = svgRef.current?.getBoundingClientRect();
      if (!r || r.width === 0) return null;
      return toSvg(r.width / 2, r.height / 2);
    });
  });
  useEffect(() => () => registraCentroVista(null), []);

  // T-52 — `objBBox` era una closure qui e non catturava niente: ora vive in
  // `pageLayout.ts` accanto a `isOffPage`, che la usa. Le sei chiamate qui
  // dentro non sono cambiate, solo la provenienza del nome.

  const handleSvgMouseDown = (e: React.MouseEvent<SVGSVGElement>) => {
    if (!onMove) return;
    const svgRect = e.currentTarget.getBoundingClientRect();
    if (e.button === 1) {
      // Middle-click → start pan drag
      e.preventDefault();
      panDragRef.current = {
        startCX: e.clientX, startCY: e.clientY,
        startPX: panRef.current.x, startPY: panRef.current.y,
      };
      return;
    }
    if (e.button !== 0) return;
    if (inDisegno) {
      const p0 = toSvg(e.clientX - svgRect.left, e.clientY - svgRect.top);
      const punto = { x: snap(p0.x), y: snap(p0.y) };
      e.preventDefault();
      // Il doppio clic arriva come due mousedown: il primo ha già posato il
      // punto, il secondo (`detail` 2) chiude invece di posarne un doppione.
      if (e.detail >= 2) { finisciPolilinea(false); return; }
      const st = useAppStore.getState();
      // Shift mentre si posa il punto: il tratto che ci arriva va dritto invece
      // che a gomito (20-10-2026). Sul primo punto non vuol dire niente.
      const tappa = e.shiftKey ? { ...punto, dritto: true } : punto;
      if (st.polilineaInDisegno === "nuova") {
        // Anche il capo di partenza si aggancia solo se è vicino a qualcosa.
        const b = st.tipoInDisegno === "pipe"
          ? calamita(bersagli(anchors, ""), punto, 12 / viewT.zoom)
          : null;
        const p0 = b ? { x: b.x, y: b.y } : punto;
        const nuovo = st.tipoInDisegno === "pipe"
          ? { type: "pipe" as const, x: p0.x, y: p0.y, points: [p0],
              routing: "orthogonal" as const,
              // S3: born `metallo`, unless the project object style gives the
              // `pipe_style`: a value written here would hide the style.
              ...(objectStyleValue(st.project?.object_style?.name, "pipe", "pipe_style", true) === undefined
                ? { pipe_style: "metallo" as const } : {}),
              ...(b ? { from_obj_id: b.objId, from_port: b.porta } : {}) }
          : { type: "polyline" as const, x: punto.x, y: punto.y, stroke_width: 2, points: [punto] };
        st.addObject(nuovo);
        st.setPolilineaInDisegno(useAppStore.getState().selectedObjectId);
      } else {
        const o = objects.find((x) => x.id === st.polilineaInDisegno);
        if (o) st.updateObject(o.id, { points: [...puntiMovimento(o.points), tappa] });
      }
      return;
    }
    // D (2026-08-23): modalità cattura waypoint — il click NON seleziona,
    // appende il punto (in coordinate pagina, con snap se attivo) al
    // motion_path dell'oggetto in cattura.
    if (captureTarget) {
      const pt0 = toSvg(e.clientX - svgRect.left, e.clientY - svgRect.top);
      const st = useAppStore.getState();
      const target = objects.find((o) => o.id === captureTarget);
      if (target) {
        st.updateObject(captureTarget, {
          motion_path: [...(target.motion_path ?? []), { x: snap(pt0.x), y: snap(pt0.y) }],
        });
      }
      e.preventDefault();
      return;
    }
    // If an object drag is already active, ignore (startDrag sets dragRef first
    // because child handlers fire before parent handlers in React).
    if (dragRef.current) return;
    const pt = toSvg(e.clientX - svgRect.left, e.clientY - svgRect.top);
    selDragRef.current = { startX: pt.x, startY: pt.y, curX: pt.x, curY: pt.y, aggiungi: e.shiftKey };
  };

  const handleMouseMove = (e: React.MouseEvent<SVGSVGElement>) => {
    const svgRect = e.currentTarget.getBoundingClientRect();
    const screenX = e.clientX - svgRect.left;
    const screenY = e.clientY - svgRect.top;
    if (inDisegno) {
      const p = toSvg(screenX, screenY);
      setPuntoMouse({ x: snap(p.x), y: snap(p.y), dritto: e.shiftKey });
    }
    const pt = toSvg(screenX, screenY);
    // The pointer in page pixels, for the status bar (phase 2c). Edit only.
    if (onMove) useAppStore.getState().setPuntatoreFoglio({ x: Math.round(pt.x), y: Math.round(pt.y) });

    if (panDragRef.current) {
      // Middle-click pan
      const pd = panDragRef.current;
      applyView(zoomRef.current,
        pd.startPX + (e.clientX - pd.startCX),
        pd.startPY + (e.clientY - pd.startCY));
      return;
    }

    // Guide drag — updates the visual immediately; commit on mouseup.
    // Dragging the cursor back over the originating ruler arms a delete:
    // the line turns red and is removed on release.
    if (guideDragRef.current && onMove) {
      const ref = guideDragRef.current;
      const pos = ref.axis === "v" ? pt.x : pt.y;
      const overRuler = ref.axis === "v" ? screenY < RULER_PX : screenX < RULER_PX;
      setDraggingGuide({ axis: ref.axis, pos, deleting: overRuler });
      return;
    }

    // Update mouse position display
    if (onMove) setMousePos(pt);

    const z = zoomRef.current;

    // Grid interior-border drag — adjust two adjacent track sizes while
    // keeping the sum constant. Snap to the other border positions in the
    // same grid so the user can easily re-align columns.
    if (gridBorderRef.current && onMove) {
      const ref = gridBorderRef.current;
      const grid = objects.find((o) => o.id === ref.objId);
      if (grid) {
        const deltaScreen = ref.axis === "col" ? (e.clientX - ref.startMouse) : (e.clientY - ref.startMouse);
        let delta = deltaScreen / z;
        let newA = ref.startA + delta;
        let newB = ref.startB - delta;
        const MIN = 8;
        if (newA < MIN) { delta = MIN - ref.startA; newA = MIN; newB = ref.startB - delta; }
        if (newB < MIN) { delta = ref.startB - MIN; newA = ref.startA + delta; newB = MIN; }

        // Snap candidates: cumulative positions of every other interior
        // border on the same axis. The moving border's reference position
        // is the sum of sizes[0..ref.index-1] (before this drag) plus the
        // new value of sizes[ref.index-1].
        const sizes = ref.startSizes.slice();
        let baseBefore = 0; // sum sizes[0..ref.index-1] before mutation
        for (let i = 0; i < ref.index - 1; i++) baseBefore += sizes[i];
        const draggedPos = baseBefore + newA;
        const otherBorders: number[] = [];
        let acc = 0;
        for (let i = 0; i < sizes.length - 1; i++) {
          acc += sizes[i];
          if (i + 1 !== ref.index) otherBorders.push(acc);
        }
        const threshold = 8 / z;
        let snapHit: number | null = null;
        for (const cand of otherBorders) {
          if (Math.abs(draggedPos - cand) < threshold) { snapHit = cand; break; }
        }
        if (snapHit !== null) {
          // Recompute newA so the dragged border lands exactly on the snap.
          const snappedA = snapHit - baseBefore;
          if (snappedA >= MIN && (ref.startA + ref.startB - snappedA) >= MIN) {
            newA = snappedA;
            newB = ref.startA + ref.startB - snappedA;
          }
        }

        sizes[ref.index - 1] = newA;
        sizes[ref.index] = newB;
        const patch: Partial<SynopticObject> = ref.axis === "col"
          ? { col_widths: sizes }
          : { row_heights: sizes };
        muovi(ref.objId, patch);

        // Snap line is in canvas coordinates: position relative to grid origin.
        if (snapHit !== null) {
          if (ref.axis === "col") setSnapLines({ x: (grid.x ?? 0) + snapHit, y: null });
          else                    setSnapLines({ x: null, y: (grid.y ?? 0) + snapHit });
        } else {
          setSnapLines({ x: null, y: null });
        }
      }
      return;
    }

    // Sub-grid (split cell) interior border drag — updates the ratio of
    // the SubGrid at `ref.path` inside the cell. Orientation was captured
    // at drag start, so we don't need to re-traverse here.
    if (subBorderRef.current) {
      const ref = subBorderRef.current;
      const screenDelta = ref.orientation === "rows"
        ? (e.clientY - ref.startMouse)
        : (e.clientX - ref.startMouse);
      const deltaFrac = (screenDelta / z) / ref.cellPxSize;
      const minFrac = 8 / ref.cellPxSize;
      const newRatio = clamp(ref.startRatio + deltaFrac, minFrac, 1 - minFrac);
      const pageId = useAppStore.getState().currentPageId;
      resizeSubBorderAction(pageId, ref.objId, ref.row, ref.col, ref.path, newRatio);
      return;
    }

    // F8.4 — rotazione interattiva: l'angolo segue il mouse attorno al centro
    // dell'oggetto; Shift aggancia a passi di 15°.
    if (rotateRef.current && onMove) {
      const { objId, cx, cy, startRotation, startAngle } = rotateRef.current;
      const now = Math.atan2(pt.y - cy, pt.x - cx) * 180 / Math.PI;
      let deg = startRotation + (now - startAngle);
      if (e.shiftKey) deg = Math.round(deg / 15) * 15;
      // Normalizzato in [0,360): un angolo di -730° salvato sul file è
      // corretto ma illeggibile nel pannello.
      deg = ((deg % 360) + 360) % 360;
      muovi(objId, { rotation: Math.round(deg * 10) / 10 });
      return;
    }

    if (resizeRef.current && onMove) {
      // Resize / endpoint handle drag. dx/dy in screen pixels → divide by zoom.
      const { handle, startX, startY, startObj, objId } = resizeRef.current;
      let dx = (e.clientX - startX) / z;
      let dy = (e.clientY - startY) / z;
      // F8.4 — su un oggetto ruotato le maniglie sono ruotate con lui: il
      // movimento va riportato negli assi locali, altrimenti trascinare la
      // maniglia destra di un oggetto girato di 90° ne cambierebbe l'altezza.
      const rot = resizeRef.current.rotation ?? 0;
      if (rot !== 0) {
        const a = -rot * Math.PI / 180;
        const rx = dx * Math.cos(a) - dy * Math.sin(a);
        const ry = dx * Math.sin(a) + dy * Math.cos(a);
        dx = rx; dy = ry;
      }
      if (handle === "p1") {
        muovi(objId, { x: snap(startObj.x + dx), y: snap(startObj.y + dy) });
      } else if (handle === "p2") {
        muovi(objId, { x2: snap((startObj.x2 ?? startObj.x + 100) + dx), y2: snap((startObj.y2 ?? startObj.y) + dy) });
      } else if (handle.startsWith("seg-") && resizeRef.current.segment) {
        // Phase B2: a segment moves with both its points. The snap follows
        // the first point that moves, so the segment lands on the grid.
        const seg = resizeRef.current.segment;
        const idx = parseInt(handle.slice(4));
        const a = seg.startPoints[idx];
        const sdx = a ? snap(a.x + dx) - a.x : dx;
        const sdy = a ? snap(a.y + dy) - a.y : dy;
        const last = seg.startPoints.length - 1;
        // The end segment of a branch: the joint slides along its host pipe.
        const tuboObj = seg.field === "points" ? objects.find((o) => o.id === objId && o.type === "pipe") : undefined;
        const scivola = tuboObj ? slideBranchSegment(tuboObj, anchors, seg.startPoints, idx, dx, dy) : null;
        if (scivola) {
          if (Math.abs(dx) + Math.abs(dy) > 0) setSegmentoScelto(null);
          muovi(objId, { points: scivola.points, ...scivola.patch });
        } else {
          const nuovi = moveSegment(seg.startPoints, idx, sdx, sdy, {
            orthogonal: seg.orthogonal,
            closed: seg.closed,
            fixed: (k) => (k === 0 && seg.fixedEnds[0]) || (k === last && seg.fixedEnds[1]),
            routed: !!seg.routed,
            exits: seg.routed?.exits,
            stubs: seg.routed?.stubs,
          });
          if (Math.abs(dx) + Math.abs(dy) > 0) setSegmentoScelto(null);
          muovi(objId, { [seg.field]: nuovi });
        }
      } else if (handle.startsWith("lbl-")) {
        // Phase B3: a label moves along the pipe (`position`) and to the side
        // (`offset`), from where the mouse is.
        const idx = parseInt(handle.slice(4));
        const pipeObj = objects.find((o) => o.id === objId);
        const labels = pipeObj?.pipe_labels;
        if (pipeObj && labels && labels[idx]) {
          const where = labelFromPoint(percorsoTubo(pipeObj, anchors), { x: startObj.x + dx, y: startObj.y + dy });
          muovi(objId, { pipe_labels: labels.map((l, i) => (i === idx ? { ...l, ...where } : l)) });
        }
      } else if (handle.startsWith("mwp-")) {
        // T-53 — waypoint del percorso di MOVIMENTO. Gemello del ramo `wp-`
        // qui sotto (i waypoint delle pipe): stesso schema, altro campo. I
        // punti si rileggono normalizzati, perché un progetto vecchio può
        // averli in forma `[[x,y]]` e un `.map` su quelli scriverebbe NaN.
        const idx = parseInt(handle.slice(4));
        const mObj = objects.find((o) => o.id === objId);
        const punti = puntiMovimento(mObj?.motion_path);
        if (punti.length > idx) {
          const nuovi = punti.map((p, i) =>
            i === idx ? { x: snap(startObj.x + dx), y: snap(startObj.y + dy) } : p
          );
          muovi(objId, { motion_path: nuovi });
        }
      } else if (handle.startsWith("plp-")) {
        // I punti di una polilinea (26-09-2026): stesso schema del percorso
        // di movimento qui sopra, sul campo `points`.
        const idx = parseInt(handle.slice(4));
        const pObj = objects.find((o) => o.id === objId);
        const punti = puntiMovimento(pObj?.points);
        if (punti.length > idx) {
          muovi(objId, { points: punti.map((p, i) => (i === idx ? { x: snap(startObj.x + dx), y: snap(startObj.y + dy) } : p)) });
        }
      } else if (handle.startsWith("wp-")) {
        const wpIdx = parseInt(handle.slice(3));
        const pipeObj = objects.find((o) => o.id === objId);
        if (pipeObj?.points) {
          const ultimo = pipeObj.points.length - 1;
          let punto = { x: snap(startObj.x + dx), y: snap(startObj.y + dy) };
          let aggancio: Partial<SynopticObject> = {};
          // La calamita (15-10-2026): un capo vicino a una bocca, o a un punto
          // del riquadro di un oggetto, ci si aggancia; lontano si sgancia.
          if (wpIdx === 0 || wpIdx === ultimo) {
            const libero = { x: startObj.x + dx, y: startObj.y + dy };
            // Phase B4: away from ports and boxes, the end can join another
            // pipe, at the nearest point of its path.
            const b = calamita(bersagli(anchors, objId), libero, 12 / z) ?? bersaglioSuTubo(anchors, objId, libero, 8 / z);
            if (b) punto = { x: b.x, y: b.y };
            aggancio = wpIdx === 0
              ? { from_obj_id: b?.objId, from_port: b?.porta }
              : { to_obj_id: b?.objId, to_port: b?.porta };
            setCapoInPresa({ pipeId: objId, bersaglio: b });
          }
          const newPoints = pipeObj.points.map((p, i) => (i === wpIdx ? punto : p));
          muovi(objId, { points: newPoints, ...aggancio });
        }
      } else {
        let { x, y, width, height } = startObj;
        const isCorner = (handle === "tl" || handle === "tr" || handle === "bl" || handle === "br");
        // Shift + corner drag → preserve aspect ratio. We pick whichever axis
        // moved more (in width-equivalent units) as the driver and derive the
        // other axis from it. Mid-edge handles ignore Shift since only one
        // dimension is meaningful.
        if (e.shiftKey && isCorner && startObj.width > 0 && startObj.height > 0) {
          const aspect = startObj.width / startObj.height;
          const dxSigned = handle.includes("l") ? -dx : dx;   // outward = grow
          const dySigned = handle.includes("t") ? -dy : dy;
          // Convert dy to width-equivalent units so we can compare magnitudes.
          const dyAsW = dySigned * aspect;
          const dw = Math.abs(dxSigned) >= Math.abs(dyAsW) ? dxSigned : dyAsW;
          let newW = snap(startObj.width + dw);
          if (newW < 4) newW = 4;
          let newH = snap(newW / aspect);
          if (newH < 4) { newH = 4; newW = snap(newH * aspect); }
          width = newW;
          height = newH;
          // Anchor the opposite corner: "l" handles move x right by the width
          // delta; "t" handles move y down by the height delta.
          if (handle.includes("l")) x = startObj.x + (startObj.width - newW);
          if (handle.includes("t")) y = startObj.y + (startObj.height - newH);
        } else {
          // F8.1 — il bordo trascinato si aggancia ai bordi/centri degli altri
          // oggetti, ai bordi pagina e alle guide del righello, come già fa il
          // trascinamento dell'oggetto intero. Prima il resize conosceva solo
          // la griglia, quindi allineare un bordo a un oggetto vicino era a
          // occhio anche con lo snap attivo.
          const tol = 8 / z;
          const edgesX: number[] = [];
          const edgesY: number[] = [];
          for (const other of objects) {
            if (other.id === objId) continue;
            const bb = objBBox(other);
            edgesX.push(bb.x1, (bb.x1 + bb.x2) / 2, bb.x2);
            edgesY.push(bb.y1, (bb.y1 + bb.y2) / 2, bb.y2);
          }
          if (pageWidth && pageWidth > 0) edgesX.push(0, pageWidth / 2, pageWidth);
          // The edges of the free area of the frame (16-12-2026).
          if (areaInEdit) edgesY.push(areaInEdit.y, areaInEdit.y + areaInEdit.h);
          if (pageHeight && pageHeight > 0) edgesY.push(0, pageHeight / 2, pageHeight);
          for (const g of guides) (g.axis === "v" ? edgesX : edgesY).push(g.pos);
          /** Aggancia un bordo a un candidato entro la tolleranza. */
          const pull = (v: number, cands: number[]): number | null => {
            let best: number | null = null; let bestD = tol;
            for (const c of cands) {
              const d = Math.abs(v - c);
              if (d < bestD) { bestD = d; best = c; }
            }
            return best;
          };
          let sX: number | null = null; let sY: number | null = null;
          if (handle.includes("l")) {
            const left = startObj.x + dx;
            const hit = pull(left, edgesX);
            const nl = hit ?? snap(left);
            if (hit !== null) sX = hit;
            x = nl; width = startObj.x + startObj.width - nl;
          }
          if (handle.includes("r")) {
            const right = startObj.x + startObj.width + dx;
            const hit = pull(right, edgesX);
            const nr = hit ?? snap(right);
            if (hit !== null) sX = hit;
            width = nr - startObj.x;
          }
          if (handle.includes("t")) {
            const top = startObj.y + dy;
            const hit = pull(top, edgesY);
            const nt = hit ?? snap(top);
            if (hit !== null) sY = hit;
            y = nt; height = startObj.y + startObj.height - nt;
          }
          if (handle.includes("b")) {
            const bottom = startObj.y + startObj.height + dy;
            const hit = pull(bottom, edgesY);
            const nb = hit ?? snap(bottom);
            if (hit !== null) sY = hit;
            height = nb - startObj.y;
          }
          setSnapLines({ x: sX, y: sY });
        }
        if (width >= 4 && height >= 4) {
          // Il testo preso per una maniglia diventa qui un riquadro vero: senza
          // `text_wrap` il disegno ignora `width`/`height` e il trascinamento
          // non avrebbe alcun effetto visibile — che è esattamente il difetto
          // segnalato. Va nella stessa patch delle misure, così l'annulla lo
          // riporta indietro in un colpo solo.
          const patchWrap = resizeRef.current?.accendiWrap ? { text_wrap: true } : {};
          // T-52 — niente clamp qui. Il magnete a `0`/`pageW/2`/`pageW` di
          // poco sopra è già il trattenimento morbido di un bordo, mentre il
          // clamp che c'era prima era un difetto: spostava **x** per far stare
          // dentro `x + width`, quindi trascinando la maniglia destra oltre il
          // bordo il lato **sinistro** dell'oggetto scivolava a sinistra
          // (x=1000 w=200 su pagina 1280, w→400 ⇒ x=880).
          muovi(objId, { x, y, width, height, ...patchWrap });
        }
      }
    } else if (dragRef.current && onMove) {
      // Object drag — coords in SVG space with edge snapping
      const rawX = pt.x - dragRef.current.offsetX;
      const rawY = pt.y - dragRef.current.offsetY;
      const draggedObj = objects.find((o) => o.id === dragRef.current!.objId);
      const dw = draggedObj?.width ?? 0;
      const dh = draggedObj?.height ?? 0;

      const threshold = 8 / z;
      let newX = rawX; let newY = rawY;
      let snapX: number | null = null; let snapY: number | null = null;

      // Helper: test a list of candidate edges against the three drag
      // anchor points (left/centre/right or top/middle/bottom).
      const trySnapX = (exs: number[]): { snap: number; out: number } | null => {
        for (const ex of exs) {
          if (Math.abs(rawX - ex) < threshold)           return { snap: ex, out: ex };
          if (Math.abs(rawX + dw / 2 - ex) < threshold) return { snap: ex, out: ex - dw / 2 };
          if (Math.abs(rawX + dw - ex) < threshold)     return { snap: ex, out: ex - dw };
        }
        return null;
      };
      const trySnapY = (eys: number[]): { snap: number; out: number } | null => {
        for (const ey of eys) {
          if (Math.abs(rawY - ey) < threshold)           return { snap: ey, out: ey };
          if (Math.abs(rawY + dh / 2 - ey) < threshold) return { snap: ey, out: ey - dh / 2 };
          if (Math.abs(rawY + dh - ey) < threshold)     return { snap: ey, out: ey - dh };
        }
        return null;
      };

      for (const other of objects) {
        if (other.id === dragRef.current.objId) continue;
        const bb = objBBox(other);
        if (snapX === null) {
          const hit = trySnapX([bb.x1, (bb.x1 + bb.x2) / 2, bb.x2]);
          if (hit) { snapX = hit.snap; newX = hit.out; }
        }
        if (snapY === null) {
          const hit = trySnapY([bb.y1, (bb.y1 + bb.y2) / 2, bb.y2]);
          if (hit) { snapY = hit.snap; newY = hit.out; }
        }
        if (snapX !== null && snapY !== null) break;
      }

      // The edges of the free area of the frame (16-12-2026): the header and
      // the footer are of the frame, the page starts and ends on these lines.
      if (areaInEdit && snapY === null) {
        const hit = trySnapY([areaInEdit.y, areaInEdit.y + areaInEdit.h]);
        if (hit) { snapY = hit.snap; newY = hit.out; }
      }

      // Page-border snapping — fall back to the page's left/centre/right and
      // top/middle/bottom edges if no nearby object edge already caught
      // the drag. Same threshold; same anchor logic.
      if (pageWidth && pageWidth > 0 && snapX === null) {
        const hit = trySnapX([0, pageWidth / 2, pageWidth]);
        if (hit) { snapX = hit.snap; newX = hit.out; }
      }
      if (pageHeight && pageHeight > 0 && snapY === null) {
        const hit = trySnapY([0, pageHeight / 2, pageHeight]);
        if (hit) { snapY = hit.snap; newY = hit.out; }
      }
      // Ruler-guide snapping — pulls the drag onto any vertical guide (x) or
      // horizontal guide (y) within the same threshold band.
      if (snapX === null) {
        const xGuides = guides.filter((g) => g.axis === "v").map((g) => g.pos);
        if (xGuides.length > 0) {
          const hit = trySnapX(xGuides);
          if (hit) { snapX = hit.snap; newX = hit.out; }
        }
      }
      if (snapY === null) {
        const yGuides = guides.filter((g) => g.axis === "h").map((g) => g.pos);
        if (yGuides.length > 0) {
          const hit = trySnapY(yGuides);
          if (hit) { snapY = hit.snap; newY = hit.out; }
        }
      }

      if (snapX === null) newX = snap(rawX);
      if (snapY === null) newY = snap(rawY);
      setSnapLines({ x: snapX, y: snapY });

      // T-52 — il limite morbido: lo snap propone, il bordo pagina dispone.
      // Va **dopo** tutta la cascata di snap e dopo `setSnapLines`, o si
      // disegnerebbe una guida su una posizione che poi non viene usata.
      //
      // Non c'è più il caso speciale per `line` e `pipe`: la gabbia è una bbox
      // (calcolata in `startDrag`), non `width`/`height`, quindi anche loro
      // vengono trattenute — prima il vecchio `clampToPage` le saltava del
      // tutto e uscivano dalla pagina senza alcuna resistenza.
      {
        const c = dragRef.current.cage;
        const soft = softClampToPage(
          { x: newX + c.offX, y: newY + c.offY },
          { x: rawX + c.offX, y: rawY + c.offY },
          c.w, c.h, pageWidth, pageHeight, PAGE_EDGE_RESIST_PX / z,
          { x: dragRef.current.freedX, y: dragRef.current.freedY },
        );
        newX = soft.x - c.offX;
        newY = soft.y - c.offY;
        dragRef.current.freedX = soft.freed.x;
        dragRef.current.freedY = soft.freed.y;
      }

      const patch: Partial<SynopticObject> = { x: newX, y: newY };
      if (dragRef.current.dx2 !== undefined) {
        patch.x2 = newX + dragRef.current.dx2!;
        patch.y2 = newY + dragRef.current.dy2!;
      }
      if (dragRef.current.startPoints) {
        const sp = dragRef.current.startPoints;
        const dx = newX - sp[0].x;
        const dy = newY - sp[0].y;
        patch.points = sp.map((p) => ({ x: snap(p.x + dx), y: snap(p.y + dy) }));
        patch.x = patch.points[0].x;
        patch.y = patch.points[0].y;
      }
      muovi(dragRef.current.objId, patch);

      // Group drag: shift every other selected object by the same rigid
      // delta the anchor just moved by (post snapping/clamping), so the
      // whole selection moves together instead of only the object under
      // the cursor.
      if (dragRef.current.groupStart && dragRef.current.groupStart.length > 0) {
        const dx = newX - dragRef.current.startX;
        const dy = newY - dragRef.current.startY;
        for (const g of dragRef.current.groupStart) {
          const followerPatch: Partial<SynopticObject> = { x: g.x + dx, y: g.y + dy };
          if (g.x2 !== undefined) {
            followerPatch.x2 = g.x2 + dx;
            followerPatch.y2 = (g.y2 ?? 0) + dy;
          }
          if (g.points) {
            followerPatch.points = g.points.map((pp) => ({ x: pp.x + dx, y: pp.y + dy }));
          }
          muovi(g.id, followerPatch);
        }
      }
    } else if (selDragRef.current) {
      // Selection rect update — coords in SVG space
      const updated: SelRect = { ...selDragRef.current, curX: pt.x, curY: pt.y };
      selDragRef.current = updated;
      setSelRect(updated);
    }
  };

  const endDrag = () => {
    // Un trascinamento appena finito **non deve deselezionare**. Rilasciando
    // lontano dall'elemento che si trascinava, il `mouseup` cade sullo sfondo
    // e il `click` risale all'`<svg>`, dove `onClick` chiama `onSelect(null)`:
    // l'oggetto si deseleziona da solo e il pannello salta alle proprietà di
    // pagina. Fino a qui `suppressClick` si alzava solo per la selezione a
    // rettangolo; vale per i waypoint del percorso, per quelli delle pipe e
    // per le maniglie di ridimensionamento — cioè era un difetto più vecchio
    // di T-53, che l'ha solo reso facile da incontrare.
    if (dragRef.current || resizeRef.current || rotateRef.current
        || gridBorderRef.current || subBorderRef.current) {
      suppressClick.current = true;
    }
    // An object dropped on a corner of the free area gets the anchor to those
    // two edges (16-12-2026), in the same history entry of the move. An object
    // that has an anchor keeps it: the properties panel changes it. The top
    // left corner is the default and is not written.
    if (dragRef.current && areaInEdit) {
      const id = dragRef.current.objId;
      const pending = inSospeso.current[id];
      const o = objects.find((x) => x.id === id);
      if (o && pending && !o.area_anchor && o.width != null && o.height != null) {
        const touched = edgesTouched({ x: pending.x ?? o.x, y: pending.y ?? o.y, width: o.width, height: o.height }, areaInEdit);
        const corner = touched.length === 2 && (touched.includes("top") || touched.includes("bottom"))
          && (touched.includes("left") || touched.includes("right"));
        if (corner && !(touched.includes("top") && touched.includes("left"))) {
          inSospeso.current[id] = { ...pending, area_anchor: touched };
        }
      }
    }
    // L'ultima posizione allo store **prima** di chiudere l'interazione, così
    // entra nella stessa voce di cronologia; poi l'anteprima non serve più.
    scriviSospesi();
    setAnteprima(null);
    closeInteraction();
    setCapoInPresa(null);
    dragRef.current = null;
    resizeRef.current = null;
    rotateRef.current = null;
    gridBorderRef.current = null;
    subBorderRef.current = null;
    panDragRef.current = null;
    setSnapLines({ x: null, y: null });

    // Commit guide drag: delete if the user released over the originating
    // ruler ("deleting" flag), otherwise persist the new position. Creating
    // a brand-new guide (no id yet) on top of the ruler simply discards it.
    if (guideDragRef.current && draggingGuide) {
      const ref = guideDragRef.current;
      if (draggingGuide.deleting) {
        if (ref.id) persistGuides(guides.filter((g) => g.id !== ref.id));
      } else if (ref.id) {
        persistGuides(guides.map((g) => g.id === ref.id ? { ...g, pos: Math.round(draggingGuide.pos) } : g));
      } else {
        const newGuide: Guide = {
          id: genId("g"),
          axis: ref.axis,
          pos: Math.round(draggingGuide.pos),
        };
        persistGuides([...guides, newGuide]);
      }
    }
    guideDragRef.current = null;
    setDraggingGuide(null);

    const rect = selDragRef.current;
    selDragRef.current = null;
    setSelRect(null);

    if (!rect || !onSelectMany) return;
    const dx = Math.abs(rect.curX - rect.startX);
    const dy = Math.abs(rect.curY - rect.startY);
    if (dx < 5 && dy < 5) return; // treat as click, let onClick handle it

    const x1 = Math.min(rect.startX, rect.curX);
    const y1 = Math.min(rect.startY, rect.curY);
    const x2 = Math.max(rect.startX, rect.curX);
    const y2 = Math.max(rect.startY, rect.curY);

    // Dentro per intero, bloccati esclusi, gruppi interi (`idsNelRiquadro`).
    const ids = idsNelRiquadro(objects, { x1, y1, x2, y2 }, objBBox, gruppoAperto ?? null);

    if (ids.length > 0) {
      suppressClick.current = true;
      onSelectMany(ids, rect.aggiungi);
    }
  };

  /** `apriGruppo`: doppio clic su un membro di un gruppo. Il gruppo si apre e
   *  si trascina il solo oggetto: la selezione nelle prop è ancora quella del
   *  primo clic (il gruppo intero), e non va seguita. */
  const startDrag = (e: React.MouseEvent<SVGElement>, obj: SynopticObject, apriGruppo = false) => {
    if (apriGruppo) onApriGruppo?.(obj.id);
    // Chi si muove insieme: la selezione se l'oggetto ne fa parte, altrimenti
    // lui solo; in tutti e due i casi col suo gruppo, se non è quello aperto.
    // Le prop sono di prima del clic: un clic su un membro non ancora
    // selezionato ha appena chiesto il gruppo intero, che qui non c'è ancora.
    const insieme = apriGruppo ? new Set([obj.id])
      : new Set(espandiAlGruppo(selSet.has(obj.id) ? selIds : [obj.id], objects, gruppoAperto ?? null));
    // Object drag wins: cancel any pending selection rect / pan.
    selDragRef.current = null;
    panDragRef.current = null;
    setSelRect(null);

    const svgEl = (e.currentTarget as SVGElement).ownerSVGElement!;
    const rect = svgEl.getBoundingClientRect();
    // Convert cursor to SVG space then compute offset from object origin.
    const pt = toSvg(e.clientX - rect.left, e.clientY - rect.top);
    const ds: DragState = {
      objId:   obj.id,
      offsetX: pt.x - (obj.x ?? 0),
      offsetY: pt.y - (obj.y ?? 0),
      startX:  obj.x ?? 0,
      startY:  obj.y ?? 0,
      // Riempita in fondo, quando si sa se il gesto muove uno o tutti.
      cage:    { offX: 0, offY: 0, w: 0, h: 0 },
      freedX:  false,
      freedY:  false,
    };
    if (obj.type === "line") {
      ds.dx2 = (obj.x2 ?? obj.x + 100) - (obj.x ?? 0);
      ds.dy2 = (obj.y2 ?? obj.y ?? 0)  - (obj.y ?? 0);
    }
    if ((obj.type === "pipe" || obj.type === "polyline") && obj.points && obj.points.length >= 1) {
      ds.offsetX = pt.x - obj.points[0].x;
      ds.offsetY = pt.y - obj.points[0].y;
      ds.startPoints = obj.points.map((p) => ({ ...p }));
    }
    // Group drag: when the clicked object is part of a multi-selection,
    // capture every OTHER selected object's starting geometry so the same
    // rigid delta (computed from the anchor's snapped/clamped position each
    // tick) can be applied to the whole group, not just the object under
    // the cursor.
    if (insieme.size > 1) {
      ds.groupStart = objects
        .filter((o) => o.id !== obj.id && insieme.has(o.id))
        .map((o) => ({
          id: o.id,
          x: o.x ?? 0,
          y: o.y ?? 0,
          x2: o.type === "line" ? (o.x2 ?? o.x + 100) : undefined,
          y2: o.type === "line" ? (o.y2 ?? o.y ?? 0)  : undefined,
          points: o.type === "pipe" || o.type === "polyline" ? o.points?.map((pp) => ({ ...pp })) : undefined,
        }));
    }
    // T-52 — la gabbia del limite morbido. Si misura **qui** e non a ogni
    // mousemove per due ragioni: le dimensioni non cambiano durante un
    // trascinamento, e l'unione della multi-selezione va congelata alla presa,
    // o un seguace che entra in vista cambierebbe la gabbia a metà gesto.
    //
    // L'origine è quella che usa la matematica del drag (`newX`/`newY` in
    // `handleMouseMove`): `obj.x/obj.y` in generale, `points[0]` per le pipe —
    // cioè esattamente ciò da cui è stato tolto `offsetX/offsetY` qui sopra.
    {
      const originX = ds.startPoints ? ds.startPoints[0].x : (obj.x ?? 0);
      const originY = ds.startPoints ? ds.startPoints[0].y : (obj.y ?? 0);
      let bb = objBBox(obj);
      if (ds.groupStart) {
        for (const g of ds.groupStart) {
          const other = objects.find((o) => o.id === g.id);
          if (!other) continue;
          const ob = objBBox(other);
          bb = { x1: Math.min(bb.x1, ob.x1), y1: Math.min(bb.y1, ob.y1),
                 x2: Math.max(bb.x2, ob.x2), y2: Math.max(bb.y2, ob.y2) };
        }
      }
      ds.cage = { offX: bb.x1 - originX, offY: bb.y1 - originY,
                  w: bb.x2 - bb.x1, h: bb.y2 - bb.y1 };
      // Chi era già fuori nasce sganciato: la gabbia trattiene ciò che era
      // dentro, e risucchiare un oggetto parcheggiato al primo movimento del
      // mouse sarebbe il contrario di quel che serve.
      const maxX = Math.max(0, (pageWidth ?? 0) - ds.cage.w);
      const maxY = Math.max(0, (pageHeight ?? 0) - ds.cage.h);
      ds.freedX = !!pageWidth  && (bb.x1 < 0 || bb.x1 > maxX);
      ds.freedY = !!pageHeight && (bb.y1 < 0 || bb.y1 > maxY);
    }
    openInteraction("history.moveObject");
    dragRef.current = ds;
  };

  // ── Le callback degli oggetti, stabili (piano «viewer leggero», passo 5b) ──
  //
  // `SvgObject` è memo e confronta le prop per riferimento. Chi monta il canvas
  // le scrive in linea (l'editor ne passa cinque), quindi sono nuove a ogni
  // disegno, e il memo non salterebbe mai niente. Gli oggetti ricevono funzioni
  // fatte una volta sola, che chiamano sempre le ultime. Se la callback non c'è
  // si passa `undefined`, come prima: il codice controlla `onScript ?` e simili.
  const ultime = useRef({ onSelect, onWriteTag, onScript, onNavigate, onSelectCell, onSelectCellChild, onSelectCellRange, onSelectSubCell, startDrag });
  ultime.current = { onSelect, onWriteTag, onScript, onNavigate, onSelectCell, onSelectCellChild, onSelectCellRange, onSelectSubCell, startDrag };
  const [stabili] = useState(() => ({
    startDrag: (e: React.MouseEvent<SVGElement>, obj: SynopticObject, apriGruppo?: boolean) =>
      ultime.current.startDrag(e, obj, apriGruppo),
    chiudiPopup: () => setPopupFaceplate(null),
    onSelect: (id: string | null, shift?: boolean) => ultime.current.onSelect?.(id, shift),
    onWriteTag: (tagId: string, value: ValoreScritto) => ultime.current.onWriteTag?.(tagId, value),
    onScript: (fn: string, args: Record<string, ValoreScritto>) => ultime.current.onScript?.(fn, args),
    onNavigate: (pageId: string) => ultime.current.onNavigate?.(pageId),
    onSelectCell: (objectId: string, row: number, col: number) => ultime.current.onSelectCell?.(objectId, row, col),
    onSelectCellChild: (objectId: string, row: number, col: number) => ultime.current.onSelectCellChild?.(objectId, row, col),
    onSelectCellRange: (objectId: string, r1: number, c1: number, r2: number, c2: number) =>
      ultime.current.onSelectCellRange?.(objectId, r1, c1, r2, c2),
    onSelectSubCell: (objectId: string, row: number, col: number, path: ("a" | "b")[]) =>
      ultime.current.onSelectSubCell?.(objectId, row, col, path),
  }));

  // ── T-52: il colore della pagina si ferma al bordo della pagina ───────────
  //
  // Prima il colore stava come `background` CSS sul nodo `<svg>`, che in editor
  // è 100%×100% del viewport: il foglio non aveva un confine visibile, e il
  // rettangolo tratteggiato galleggiava dentro una distesa dello stesso colore.
  // Ora il colore è un `<rect>` **dentro** il `<g>` trasformato — spazio
  // pagina, quindi pan e zoom lo muovono col resto — e sull'`<svg>` resta un
  // fondo neutro.
  //
  // *Quando* dipingerlo lo decide `pageFillEnabled`, che sta in `pageLayout.ts`
  // con la sua tabella di verità: le ragioni dei quattro fattori sono
  // documentate là e non qui, o le due copie deriveranno. Si passa la prop
  // **grezza** apposta — vedi il commento della funzione.
  const pageFillOn = pageFillEnabled(backgroundProp, pageWidth, pageHeight, !!onMove, sizeMode);

  return (
    <>
    {popupFaceplate && (
      <FaceplatePopup
        faceplateId={popupFaceplate.id}
        params={popupFaceplate.params}
        faceplates={faceplates}
        objects={objects}
        tagValues={tagValues}
        customSymbols={customSymbols}
        onWriteTag={onWriteTag && stabili.onWriteTag}
        onScript={onScript && stabili.onScript}
        onNavigate={onNavigate && stabili.onNavigate}
        onClose={stabili.chiudiPopup}
        nonAggiornato={nonAggiornato}
      />
    )}
    {expandedTrendObj && (
      <TrendExpandedModal
        tags={serieEspanse.tags}
        seriesLabels={serieEspanse.etichette}
        seriesUnits={serieEspanse.unita}
        seriesDecimals={serieEspanse.decimali}
        windowS={expandedTrendObj.window_s ?? 60}
        corpo={expandedTrendObj.font_size ?? 10}
        lineColor={expandedTrendObj.line_color}
        yMin={expandedTrendObj.y_min}
        yMax={expandedTrendObj.y_max}
        opcuaBackfill={expandedTrendObj.opcua_backfill}
        seriesStyles={serieEspanse.stili}
        dtDateOrder={expandedTrendObj.trend_dt_date_order}
        dtSeparator={expandedTrendObj.trend_dt_separator}
        dtTimeFormat={expandedTrendObj.trend_dt_time_format}
        dtShowSeconds={expandedTrendObj.trend_dt_show_seconds}
        dtShowYear={expandedTrendObj.trend_dt_show_year}
        dtTwoLines={expandedTrendObj.trend_dt_two_lines}
        dtAlwaysShowDate={expandedTrendObj.trend_dt_always_show_date}
        showThresholds={expandedTrendObj.trend_show_thresholds}
        warnLow={expandedTrendObj.warn_low}
        warnHigh={expandedTrendObj.warn_high}
        alarmLow={expandedTrendObj.alarm_low}
        alarmHigh={expandedTrendObj.alarm_high}
        showAlarmMarkers={expandedTrendObj.trend_show_alarm_markers}
        logScale={expandedTrendObj.trend_log_scale}
        yUnit={expandedTrendObj.unit}
        bgColor={expandedTrendObj.bg_color}
        bgImage={expandedTrendObj.bg_image}
        axisColor={expandedTrendObj.axis_color}
        gridColor={expandedTrendObj.grid_color}
        gridStyle={expandedTrendObj.grid_style}
        gridLineWidth={expandedTrendObj.grid_line_width}
        gridMajorEvery={expandedTrendObj.grid_major_every}
        zeroLine={expandedTrendObj.zero_line}
        buttonPct={expandedTrendObj.trend_button_pct}
        maxMarkers={expandedTrendObj.trend_max_markers}
        liveQualities={expandedLiveQualities}
        onClose={() => setExpandedTrendObj(null)}
      />
    )}
    {inDisegno && (
      <div data-testid="aiuto-polilinea" style={{
        position: "absolute", top: 8, left: "50%", transform: "translateX(-50%)", zIndex: 5,
        background: "rgba(15,23,42,0.9)", color: "#e0f2fe", border: "1px solid #38bdf8", borderRadius: 6,
        padding: "4px 10px", fontSize: 12, pointerEvents: "none", whiteSpace: "nowrap",
      }}>{t("editor.polilineaAiuto")}</div>
    )}
    <DarkPage.Provider value={isDarkPage(background)}>
    <svg
      ref={svgRef}
      // The expanded trend covers the page: the animations under it stop
      // (plan 2026-12-12). Nobody sees them, and each frame repainted the page.
      data-sws-paused={expandedTrendObj ? "1" : undefined}
      {...(() => {
        // Viewer-only (!onMove) sizing per project sizeMode. In the editor
        // (onMove present) this never applies — the editor's own zoom/pan
        // (viewT.zoom/panX/panY on the inner <g>) is independent of sizeMode.
        if (onMove || !pageWidth || !pageHeight) {
          return { width: "100%", height: "100%" };
        }
        if (sizeMode === "fixed") {
          // Pixel reali quando la pagina entra (fitScale === 1): è la promessa
          // della modalità "fisso" su un dispositivo noto. Quando non entra si
          // rimpicciolisce mantenendo le proporzioni (il viewBox regge lo
          // scaling) invece di mostrare scrollbar — sul pannello WP620 le barre
          // rubavano 70px di chrome più una ventina per sé stesse.
          if (fitScale === 1) return { width: pageWidth, height: pageHeight };
          return {
            width: Math.round(pageWidth * fitScale),
            height: Math.round(pageHeight * fitScale),
            viewBox: `0 0 ${pageWidth} ${pageHeight}`,
            preserveAspectRatio: "xMidYMid meet",
          };
        }
        // "ratio" — scale-to-fit preserving aspect ratio (letterbox), today's
        // long-standing behavior against the standard reference resolution.
        return { width: "100%", height: "100%", viewBox: `0 0 ${pageWidth} ${pageHeight}`, preserveAspectRatio: "xMidYMid meet" };
      })()}
      style={{ background: pageFillOn
                 // Il tavolo dell'editor: un'affordance di lavoro, distinta
                 // dalla chrome dell'app e dal foglio.
                 ? (onMove ? "var(--brand-canvas-desk, #0a0f1a)"
                 // Le bande del letterbox nel viewer: `--brand-bg`, non il
                 // tavolo. Il tavolo dice «qui puoi lavorare», e nel viewer non
                 // c'è niente da lavorare: le bande devono sparire nella chrome
                 // dell'app invece di sembrare un secondo foglio.
                           : "var(--brand-bg, #0f172a)")
                 : background,
               display: "block", userSelect: "none",
               // Q18 — il colore predefinito del testo degli oggetti si ricava
               // dallo SFONDO DELLA PAGINA, non dal tema dell'app: un sinottico
               // è un disegno, e i suoi colori devono seguire il foglio su cui
               // è disegnato. Con tema chiaro e pagina scura il default di
               // prima dava testo scuro su scuro, invisibile.
               //
               // Passa da una custom property invece che da una prop perché
               // così vale anche per i renderer annidati (faceplate, celle di
               // griglia) senza doverla infilare in ogni firma — ed è a cosa
               // servono le custom property.
               ["--synoptic-text" as string]: defaultObjectTextColor(background),
               // Il tono sottile (tubazioni senza colore), stessa regola.
               ["--synoptic-subtle" as string]: defaultObjectSubtleColor(background),
               // The font a text without `font_family` inherits (10-12-2026):
               // the one of the viewer page, not the IDE typeface around the
               // editor. Same drawing in the editor and on the panel (WYSIWYG).
               fontFamily: SYNOPTIC_INHERITED_FONT,
               // Senza questo, l'overflow:hidden implicito di <svg> taglia
               // l'ultimo pixel (bordo compreso) di qualunque oggetto
               // posizionato a filo con pageWidth/pageHeight.
               overflow: "visible",
               cursor: captureTarget || inDisegno ? "crosshair" : panDragRef.current ? "grabbing" : undefined }}
      onMouseDown={handleSvgMouseDown}
      // Un faceplate trascinato dal suo ramo (29-10-2026): l'istanza nasce
      // dove lo si lascia, già con la sua definizione.
      onDragOver={onMove && accettaFaceplate ? (e) => {
        // A faceplate from its branch, or image files from the desktop (19-11-2026).
        if (!e.dataTransfer.types.includes(TRASCINA_FACEPLATE) && !e.dataTransfer.types.includes("Files")) return;
        e.preventDefault();
        e.dataTransfer.dropEffect = "copy";
      } : undefined}
      onDrop={onMove && accettaFaceplate ? (e) => {
        const r = svgRef.current?.getBoundingClientRect();
        if (!r) return;
        const p = toSvg(e.clientX - r.left, e.clientY - r.top);
        const punto = { x: Math.round(snap(p.x)), y: Math.round(snap(p.y)) };
        const files = [...e.dataTransfer.files].filter((f) => /^image\/(png|jpeg|gif|svg\+xml|webp)$/.test(f.type));
        if (files.length) {
          e.preventDefault();
          aggiungiOggetto("image", { files, punto });
          return;
        }
        const id = e.dataTransfer.getData(TRASCINA_FACEPLATE);
        if (!id) return;
        e.preventDefault();
        aggiungiOggetto("faceplate", { faceplate_id: id, punto });
      } : undefined}
      onClick={() => {
        if (suppressClick.current) { suppressClick.current = false; return; }
        // In cattura waypoint la selezione resta sull'oggetto in cattura:
        // deselezionare chiuderebbe il pannello da cui si sta catturando.
        if (captureTarget) return;
        onSelect?.(null);
      }}
      onMouseMove={handleMouseMove}
      onMouseUp={endDrag}
      onMouseLeave={() => { endDrag(); if (onMove) useAppStore.getState().setPuntatoreFoglio(null); }}
    >
      {/* Pattern def is in global SVG space so it tiles correctly after pan.
          Editor-only (onMove absent in the viewer) and snap-linked: the grid
          is a positioning aid, showing it when snap is off or in the viewer
          would be a visual artifact with no purpose. */}
      {onMove && snapEnabled && gridSize > 0 && (
        <defs>
          <pattern id="sws-grid" width={gridSize} height={gridSize} patternUnits="userSpaceOnUse">
            <path
              d={`M ${gridSize} 0 L 0 0 0 ${gridSize}`}
              fill="none" stroke={gridColor} strokeWidth="0.5"
            />
          </pattern>
        </defs>
      )}
      {/* F4.1: keyframes del lampeggio universale. prefers-reduced-motion
          spegne ogni blink (accessibilità) — l'attributo data-blink marca gli
          elementi animati inline. */}
      <style>{`@keyframes hmi-obj-blink { 50% { opacity: 0.15 } }
        @keyframes hmi-obj-fade { 50% { filter: brightness(var(--hmi-fondo-respiro, 0.4)) } }
        @keyframes hmi-spin { to { transform: rotate(360deg) } }
        @keyframes hmi-flow { to { stroke-dashoffset: calc(-20px * var(--flow-px, 1)) } }
        @keyframes hmi-flow-rev { to { stroke-dashoffset: calc(20px * var(--flow-px, 1)) } }
        [data-sws-paused] [data-anim], [data-sws-paused] [data-blink] { animation-play-state: paused !important }
        @media (prefers-reduced-motion: reduce) { [data-blink], [data-anim] { animation: none !important } }`}</style>
      {/* All zoomed+panned content is inside this group */}
      <g transform={`translate(${viewT.panX}, ${viewT.panY}) scale(${viewT.zoom})`}>
      {/* T-52: il foglio. Sta **prima** del rect della griglia e non dopo:
          dipinto sopra, coprirebbe la griglia dentro la pagina — cioè proprio
          dove serve per allineare. La griglia resta su -50000..50000 di
          proposito: il tavolo è area di lavoro, non fuori-scena. */}
      {pageFillOn && (
        <rect x={0} y={0} width={pageWidth} height={pageHeight}
              fill={background} pointerEvents="none" />
      )}
      {sfondoArea && (
        <g style={{ pointerEvents: "none" }} data-testid="sfondo-area">
          <SvgObject obj={sfondoArea} objects={[sfondoArea]} tagValues={tagValues}
            selected={false} selectedCount={0} isEditMode={!!onMove}
            customSymbols={customSymbols} faceplates={faceplates} />
        </g>
      )}
      {onMove && snapEnabled && gridSize > 0 && <rect x={-50000} y={-50000} width={100000} height={100000} fill="url(#sws-grid)" />}

      {/* Page boundary indicator — edit mode only, when dimensions are defined */}
      {onMove && pageWidth && pageHeight && (
        <rect
          x={0} y={0} width={pageWidth} height={pageHeight}
          fill="none" stroke="#3b82f6" strokeWidth={1} strokeDasharray="6 3"
          pointerEvents="none"
        />
      )}

      {/* In cattura waypoint il layer oggetti è trasparente al mouse:
          il crosshair resta e ogni click cattura un punto, anche sopra
          gli oggetti (Esc per uscire). */}
      {/* Le fasce della cornice aperta: la parte che le pagine vedranno sotto
          di sé. Quello che sta fuori dalle fasce il validatore lo segnala. */}
      {onMove && fasceCornice && pageWidth && pageHeight && (
        <g style={{ pointerEvents: "none" }} data-testid="fasce-cornice">
          {fasceCornice.testata > 0 && (
            <>
              {fasceCornice.sfondoTestata && <rect x={0} y={0} width={pageWidth} height={fasceCornice.testata} fill={fasceCornice.sfondoTestata} />}
              <rect x={0} y={0} width={pageWidth} height={fasceCornice.testata} fill="#3b82f6" opacity={0.08} />
              <line x1={0} x2={pageWidth} y1={fasceCornice.testata} y2={fasceCornice.testata} stroke="#3b82f6" strokeDasharray="8 4" />
            </>
          )}
          {fasceCornice.piede > 0 && (
            <>
              {fasceCornice.sfondoPiede && <rect x={0} y={pageHeight - fasceCornice.piede} width={pageWidth} height={fasceCornice.piede} fill={fasceCornice.sfondoPiede} />}
              <rect x={0} y={pageHeight - fasceCornice.piede} width={pageWidth} height={fasceCornice.piede} fill="#3b82f6" opacity={0.08} />
              <line x1={0} x2={pageWidth} y1={pageHeight - fasceCornice.piede} y2={pageHeight - fasceCornice.piede} stroke="#3b82f6" strokeDasharray="8 4" />
            </>
          )}
        </g>
      )}

      <g style={captureTarget || inDisegno ? { pointerEvents: "none" } : undefined}>
      {/* La cornice della pagina, sotto e attenuata: si vede ma non si tocca. */}
      {sottofondo && sottofondo.length > 0 && (
        <g opacity={0.45} style={{ pointerEvents: "none" }} data-testid="sottofondo-cornice">
          {sottofondo.map((obj) => (
            <SvgObject key={obj.id} obj={obj} objects={sottofondo} tagValues={tagValues}
              surfaceDark={tonesOfSurface.get(obj.id)}
              selected={false} selectedCount={0} isEditMode={!!onMove}
              customSymbols={customSymbols} faceplates={faceplates} />
          ))}
        </g>
      )}
      {/* Le fasce della cornice sulla pagina (10-11-2026): sono della cornice,
          la pagina sta fra le due. Una guida d'editor come la griglia: un velo
          leggero e il bordo tratteggiato, sopra la cornice attenuata e sotto
          gli oggetti; il viewer e la foto della pagina non la vedono. */}
      {corniceInModifica && (() => {
        const w = corniceInModifica.larghezza;
        const h = corniceInModifica.altezza;
        const t = Math.max(0, corniceInModifica.testata.altezza);
        const p = Math.max(0, corniceInModifica.piede.altezza);
        const z = viewT.zoom;
        const fascia = (quale: string, y: number, alta: number) => (
          <rect data-testid={`fascia-${quale}`} x={0} y={y} width={w} height={alta}
            fill="var(--brand-text-muted, #94a3b8)" fillOpacity={0.08}
            stroke="var(--brand-text-muted, #94a3b8)" strokeOpacity={0.7}
            strokeWidth={1 / z} strokeDasharray={`${6 / z} ${4 / z}`} />
        );
        return (
          <g style={{ pointerEvents: "none" }} data-testid="fasce-pagina">
            {t > 0 && fascia("testata", 0, t)}
            {p > 0 && fascia("piede", h - p, p)}
          </g>
        );
      })()}
      {ordinati.map((obj) => {
        // Visibility: in view mode, skip non-visible objects entirely.
        // In edit mode, always render so the designer can still select them
        // (rendered at reduced opacity to signal "hidden at runtime").
        const visible = isObjectVisible(obj, tagValues);
        const inEdit = !!onMove;
        if (!visible && !inEdit) return null;
        // T-52 — il parcheggio: un oggetto portato interamente fuori dal foglio
        // resta nel file ma non si disegna a runtime. In editor si disegna
        // sempre, in grigio (sotto), o non lo si potrebbe più riportare dentro.
        //
        // Il controllo sta qui, nel ciclo di **pagina**, e non dentro
        // `SvgObject`: i figli di un faceplate e le celle di una griglia hanno
        // coordinate **locali**, e misurarle contro il rettangolo pagina le
        // dichiarerebbe fuori a caso. È l'errore da non fare.
        //
        // Si misura sulle coordinate **scritte**, non su quelle risolte dai
        // binding: parcheggiare è un gesto di progetto, non uno stato del vivo.
        // Qui viene gratis perché i binding si risolvono più in basso, dentro
        // `SvgObject`; nel motore LVGL il controllo va anticipato a mano.
        const offPage = isOffPage(obj, pageWidth, pageHeight);
        if (!inEdit && offPage) return null;
        // F3.1 — gating per ruolo: sotto il min_role l'oggetto sparisce
        // ("hide") o resta visibile ma inerte ("disable": pointer-events
        // none blocca click, drag e input HTML nei foreignObject).
        const roleOk = isRoleAllowed(obj.min_role, viewerRole);
        if (!inEdit && !roleOk && obj.min_role_effect === "hide") return null;
        // Il lucchetto col ruolo che manca (R7, 04-11-2026): solo a runtime,
        // come l'attenuazione qui sotto.
        const lucchetto = !inEdit ? lucchettoDi(obj, viewerRole, tagsProgetto, tipiProgetto, funzioniProgetto) : null;
        // F4 — lampeggio, stato allarme, stale e Bad-gray (tutti opt-in,
        // tutti calcolati qui una volta per ogni tipo di oggetto).
        const [ripiegoW, ripiegoH] = MISURA_DI_RIPIEGO[obj.type] ?? [100, 50];
        const objW = obj.width ?? ripiegoW;
        const objH = obj.height ?? ripiegoH;
        // A faceplate with no status tag shows the worst quality of the tags it
        // reads (collaudo of the dev.7, 28-11-2026, `faceplateQuality.ts`).
        const faceplateTv = !obj.tag && obj.type === "faceplate"
          ? worstTagState(faceplateQualityTags(obj, faceplates.find((f) => f.id === obj.faceplate_id)), tagValues)
          : undefined;
        const tvMain = obj.tag ? tagValues[obj.tag] : faceplateTv;
        // fxOn: effetti runtime attivi (sempre a runtime; in edit solo col
        // toggle "Anteprima effetti" — decisione maintainer 2026-08-23).
        const fxOn = !inEdit || previewEffects;
        const alarmInfo = fxOn && obj.tag ? alarmByTag.get(obj.tag) : undefined;
        let blinkOn = false;
        if (fxOn) {
          if (obj.blink_mode === "always") blinkOn = true;
          else if (obj.blink_mode === "tag" && obj.blink_tag) {
            const bv = tagValues[obj.blink_tag]?.value;
            blinkOn = typeof bv === "boolean" ? bv : typeof bv === "number" ? bv !== 0 : !!bv;
          } else if (obj.blink_mode === "alarm") {
            blinkOn = !!alarmInfo && !alarmInfo.acked;
          }
        }
        const isStale = fxOn && !!obj.stale_after_s && !!tvMain
          && nowMs - tvMain.timestamp_ms > obj.stale_after_s * 1000;
        // The Bad mark is on by default (part C, 24-11-2026): grey here, the
        // "?" below, out of the grey group.
        const isBadGray = fxOn && badMarkShown(obj, tvMain);
        // The quality dot, drawn below out of the grey group. On the nine
        // types that had it built in it shows by default, in edit too (as
        // before); on the others only with `quality_dot: true` and the effects.
        const dotTagId = qualityDotTag(obj);
        const dotTvRaw = dotTagId ? tagValues[dotTagId] : undefined;
        const dotTv = faceplateTv
          // A faceplate: the dot when something is not Good, by default;
          // always with `quality_dot: true`, never with `false`.
          ? (fxOn && obj.quality_dot !== false && (obj.quality_dot === true || faceplateTv.quality !== "Good") ? faceplateTv : undefined)
          : !dotTvRaw ? undefined
          : QDOT_BUILTIN_TYPES.has(obj.type)
            ? (obj.quality_dot !== false && !(obj.type === "text_list" && maiRicevuto(dotTvRaw)) ? dotTvRaw : undefined)
            : (fxOn && obj.quality_dot === true ? dotTvRaw : undefined);
        // I dati in ritardo (§5-bis) valgono per tutta la pagina, ma solo a runtime.
        const grayed = isStale || isBadGray || (!inEdit && nonAggiornato);
        const gStyle: React.CSSProperties | undefined = (() => {
          const st: React.CSSProperties = {};
          if (!visible && inEdit) st.opacity = 0.35;
          // F11 — l'attenuazione per ruolo esiste **solo** a runtime: in editor
          // si progetta, non si esercita un ruolo, e il progettista deve vedere
          // quello che sta disegnando. Il grigio del fuori pagina qui sotto fa
          // il contrario di proposito — si vede sempre, editor compreso —
          // perché non è un effetto di runtime ma un fatto strutturale: dice
          // «questo oggetto non verrà disegnato», ed è l'unico segnale che lo
          // dice prima di aprire il viewer. Le due scelte convivono nello
          // stesso blocco e non sono in contraddizione.
          if (!inEdit && !roleOk) { st.opacity = 0.45; st.pointerEvents = "none"; }
          // Il fuori pagina riusa il trattamento di stale/Bad invece di
          // inventarne un terzo. Sta **dopo** il ramo `!visible && inEdit` così
          // vince sull'opacità 0.35, e **non** passa da `fxOn`/`previewEffects`.
          if (grayed || offPage) Object.assign(st, STILE_NON_AGGIORNATO);
          // Lampeggio sfumato (26-09-2026): la luminosità respira fino al fondo
          // scelto, morbida, con la stessa velocità e le stesse condizioni.
          if (blinkOn && obj.blink_style === "fade") {
            st.animation = `hmi-obj-fade ${obj.blink_rate_ms ?? 800}ms ease-in-out infinite`;
            (st as Record<string, unknown>)["--hmi-fondo-respiro"] = fattoreFondoRespiro(obj.blink_fade_depth);
          } else if (blinkOn) st.animation = `hmi-obj-blink ${obj.blink_rate_ms ?? 800}ms step-start infinite`;
          return Object.keys(st).length > 0 ? st : undefined;
        })();
        // Press/release dispatch (view mode only). Each handler resolves the
        // referenced function and forwards the per-binding parameter
        // overrides. Doesn't interfere with the per-type click handlers
        // inside SvgObject — both can fire.
        const onPress = !inEdit ? (() => {
          // button_action takes precedence for login/logout; for navigate it fires after on_press_fn.
          if (obj.button_action) {
            if (obj.button_action.type === "login" || obj.button_action.type === "logout") {
              onButtonAction?.(obj.button_action);
              return;
            }
            if (obj.button_action.type === "navigate") {
              if (obj.on_press_fn && onScript) onScript(obj.on_press_fn, obj.on_press_args ?? {});
              onButtonAction?.(obj.button_action);
              return;
            }
            // P1 (17-10-2026): la finestra la apre chi conosce le pagine (il viewer).
            if (obj.button_action.type === "open_popup" || obj.button_action.type === "close_popup"
              || obj.button_action.type === "open_control_panel") {
              if (obj.on_press_fn && onScript) onScript(obj.on_press_fn, obj.on_press_args ?? {});
              onButtonAction?.(obj.button_action);
              return;
            }
            if (obj.button_action.type === "open_faceplate") {
              if (obj.on_press_fn && onScript) onScript(obj.on_press_fn, obj.on_press_args ?? {});
              setPopupFaceplate({ id: obj.button_action.faceplate_id, params: obj.button_action.params ?? {} });
              return;
            }
          }
          if (obj.on_press_fn && onScript) onScript(obj.on_press_fn, obj.on_press_args ?? {});
        }) : undefined;
        const onRelease = !inEdit && obj.on_release_fn && onScript
          ? () => onScript(obj.on_release_fn!, obj.on_release_args ?? {})
          : undefined;
        // F6.10: movimento su percorso — il valore di motion_tag (mappato
        // min..max → 0..1) posiziona l'oggetto lungo la polilinea; la
        // transizione CSS del wrapper rende il moto fluido tra i campioni.
        // Il moto usa offset-path/offset-distance: la transizione CSS segue
        // la POLILINEA (curve/angoli inclusi). Con il vecchio translate +
        // transition:transform il browser interpolava in linea retta tra le
        // due posizioni — con 3+ punti l'oggetto tagliava l'angolo e
        // sembrava muoversi solo sul primo segmento.
        let motionStyle: React.CSSProperties | undefined;
        if (fxOn && obj.motion_tag && obj.motion_path && obj.motion_path.length >= 2) {
          const mv = Number(tagValues[obj.motion_tag]?.value);
          if (Number.isFinite(mv)) {
            const lo = obj.motion_min ?? 0;
            const hi = obj.motion_max ?? 100;
            const t01 = hi === lo ? 0 : Math.min(1, Math.max(0, (mv - lo) / (hi - lo)));
            const pts = obj.motion_path;
            // Ancora: il percorso guida il CENTRO dell'oggetto (default) o
            // l'angolo alto-sinistra. offset-path muove l'origine del <g>,
            // quindi il path va traslato dell'ancora scelta.
            const ax = obj.motion_anchor === "top_left" ? obj.x : obj.x + objW / 2;
            const ay = obj.motion_anchor === "top_left" ? obj.y : obj.y + objH / 2;
            const d = "M " + pts.map((p) => `${p.x - ax} ${p.y - ay}`).join(" L ");
            motionStyle = {
              offsetPath: `path("${d}")`,
              offsetDistance: `${(t01 * 100).toFixed(2)}%`,
              offsetRotate: "0deg", // l'oggetto trasla senza ruotare col percorso
              transition: `offset-distance ${obj.transition_duration_ms ?? 300}ms linear`,
            };
          }
        }
        return (
          <Fragment key={obj.id}>
          <g style={{ ...gStyle, ...motionStyle }} data-moto={motionStyle ? obj.id : undefined} data-blink={blinkOn ? "1" : undefined} onMouseDown={obj.type !== "grid" ? onPress : undefined} onMouseUp={obj.type !== "grid" ? onRelease : undefined}>
            <SvgObject
              obj={obj}
              qualityDotOutside
              objects={objects}
              surfaceDark={tonesOfSurface.get(obj.id)}
              tagValues={tagValues}
              selected={selSet.has(obj.id)}
              selectedCount={selIds.length}
              isEditMode={inEdit}
              customSymbols={customSymbols}
              faceplates={faceplates}
              selectedCell={selectedCell}
              selectedCellChild={selectedCellChild}
              selectedCellRange={selectedCellRange}
              selectedSubCell={selectedSubCell}
              onSelect={onSelect && stabili.onSelect}
              onStartDrag={onMove ? stabili.startDrag : undefined}
              onWriteTag={onWriteTag && stabili.onWriteTag}
              onScript={onScript && stabili.onScript}
              onNavigate={onNavigate && stabili.onNavigate}
              onSelectCell={onSelectCell && stabili.onSelectCell}
              onSelectCellChild={onSelectCellChild && stabili.onSelectCellChild}
              onSelectCellRange={onSelectCellRange && stabili.onSelectCellRange}
              onSelectSubCell={onSelectSubCell && stabili.onSelectSubCell}
              onExpandTrend={!inEdit ? setExpandedTrendObj : undefined}
            />
            {/* F4.2: bordo di allarme opt-in — colorato per severità,
                lampeggia finché non riconosciuto. Bounding box stimato con i
                default per-tipo (per line/pipe è approssimativo). */}
            {fxOn && obj.show_alarm_state && alarmInfo && (
              <rect x={obj.x - 3} y={obj.y - 3} width={objW + 6} height={objH + 6}
                fill="none" stroke={SEV_COLOR[alarmInfo.severity ?? "Warning"]} strokeWidth={2} rx={4}
                data-blink={!alarmInfo.acked ? "1" : undefined}
                style={{ pointerEvents: "none",
                         ...(alarmInfo.acked ? {} : { animation: "hmi-obj-blink 800ms step-start infinite" }) }} />
            )}
            {/* F4.3: badge stale (l'attenuazione è già in gStyle) */}
            {isStale && (
              <text x={obj.x} y={obj.y - 5} fontSize={11} fill="#94a3b8"
                style={{ pointerEvents: "none" }}>⌛</text>
            )}
            {inEdit && (() => {
              const bb = objBBox(obj);
              // In una fascia della cornice (10-11-2026) il contorno d'editor
              // diventa arancio e pieno: il validatore lo segnalerebbe.
              const fuoriPosto = inFascia?.has(obj.id) ?? false;
              // Selected, the yellow outline sits on the same edge: one
              // perimeter, not two 3 px apart (maintainer, 20-11-2026: a clock
              // 2 px off the page went unnoticed between the two).
              if (selSet.has(obj.id) && !fuoriPosto) return null;
              return (
                <rect
                  x={bb.x1} y={bb.y1}
                  width={bb.x2 - bb.x1} height={bb.y2 - bb.y1}
                  fill={fuoriPosto ? "var(--brand-warning, #f59e0b)" : "none"}
                  fillOpacity={fuoriPosto ? 0.12 : undefined}
                  stroke={fuoriPosto ? "var(--brand-warning, #f59e0b)" : "#475569"}
                  strokeWidth={fuoriPosto ? 2 : 1}
                  strokeDasharray={fuoriPosto ? undefined : "4 3"}
                  opacity={fuoriPosto ? 1 : 0.5}
                  className={fuoriPosto ? "sws-in-fascia" : undefined}
                  data-in-fascia={fuoriPosto ? obj.id : undefined}
                  style={{ pointerEvents: "none" }}
                />
              );
            })()}
          </g>
          {/* Fuori dal gruppo attenuato: il lucchetto si legge pieno. */}
          {lucchetto && <LucchettoRuolo destra={obj.x + objW} alto={obj.y} ruolo={lucchetto.ruolo} />}
          {/* Out of the grey group too (28-11-2026, «pallino rosso ovunque»):
              the quality dot and the "?" of a Bad value, in full colour. They
              follow the motion of the object, and its dimming in edit and by
              role, but not the grey. */}
          {(dotTv || isBadGray) && (() => {
            const ro = resolveObject(obj, tagValues);
            const content = obj.type === "text" ? contenutoTesto(ro, tagValues, descrizioniProgetto) : "";
            const dot = !dotTv ? null : QDOT_BUILTIN_TYPES.has(obj.type)
              ? qualityDotCentre(ro, content, obj.type === "pipe"
                ? percorsoTubo(ro, anchors, (o) => resolveObject(o, tagValues)) : undefined)
              : { x: ro.x + objW - 8, y: ro.y + 8 };
            const dim = !visible && inEdit ? 0.35 : !inEdit && !roleOk ? 0.45 : undefined;
            return (
              <g style={{ ...motionStyle, opacity: dim, pointerEvents: "none" }}>
                {dot && dotTv && <QDot x={dot.x} y={dot.y} quality={dotTv.quality}
                  goodColor={obj.quality_dot_good_color} badColor={obj.quality_dot_bad_color}
                  uncertainColor={obj.quality_dot_uncertain_color} />}
                {isBadGray && <BadMark {...badMarkCentre(ro, content)} />}
              </g>
            );
          })()}
          </Fragment>
        );
      })}
      </g>

      {/* crocino del waypoint in focus nella tabella MOVIMENTO */}
      {motionMarker && (
        <g style={{ pointerEvents: "none" }}>
          <line x1={motionMarker.x - 10 / viewT.zoom} y1={motionMarker.y} x2={motionMarker.x + 10 / viewT.zoom} y2={motionMarker.y}
            stroke="#f59e0b" strokeWidth={1.5 / viewT.zoom} />
          <line x1={motionMarker.x} y1={motionMarker.y - 10 / viewT.zoom} x2={motionMarker.x} y2={motionMarker.y + 10 / viewT.zoom}
            stroke="#f59e0b" strokeWidth={1.5 / viewT.zoom} />
          <circle cx={motionMarker.x} cy={motionMarker.y} r={4 / viewT.zoom} fill="none" stroke="#f59e0b" strokeWidth={1.5 / viewT.zoom} />
        </g>
      )}

      {/* Polilinea a clic: i punti posati e il segmento che segue il mouse,
          tratteggiato, più una riga che dice come si finisce. */}
      {inDisegno && (() => {
        const o = polilineaInDisegno && polilineaInDisegno !== "nuova"
          ? objects.find((x) => x.id === polilineaInDisegno) : undefined;
        const punti = puntiMovimento(o?.points);
        const ultimo = punti[punti.length - 1];
        const z = viewT.zoom;
        return (
          <g style={{ pointerEvents: "none" }}>
            {punti.map((p, i) => <circle key={i} cx={p.x} cy={p.y} r={3 / z} fill="#38bdf8" />)}
            {ultimo && puntoMouse && (() => {
              // Per un tubo l'anteprima segue l'instradamento vero: disegnare a
              // 90° guardando una diagonale tratteggiata vuol dire indovinare
              // dove finirà il gomito (20-10-2026).
              const tubo = o?.type === "pipe" && (o.routing ?? "straight") !== "straight";
              const tratto = tubo
                ? instrada({ punto: ultimo }, { punto: puntoMouse, dritto: puntoMouse.dritto }, [],
                    o!.routing === "diagonal")
                : [ultimo, puntoMouse];
              return (
                <polyline points={tratto.map((q) => `${q.x},${q.y}`).join(" ")} fill="none"
                  stroke="#38bdf8" strokeWidth={1.5 / z} strokeDasharray={`${6 / z} ${4 / z}`} />
              );
            })()}
          </g>
        );
      })()}

      {/* I gruppi (piano 2026-11-11-selezione-e-gruppi): un riquadro
          tratteggiato attorno al gruppo selezionato intero, col suo nome; uno
          più tenue attorno al gruppo aperto, dove si lavora sul singolo. Come
          il percorso qui sotto, sta fuori dal gruppo degli oggetti. */}
      {onMove && (() => {
        const intero = gruppoIntero(selIds, objects);
        const riquadri: { id: string; aperto: boolean }[] = [];
        if (intero) riquadri.push({ id: intero, aperto: false });
        if (gruppoAperto && gruppoAperto !== intero) riquadri.push({ id: gruppoAperto, aperto: true });
        return riquadri.map(({ id, aperto }) => {
          const bb = bboxDelGruppo(id, objects);
          if (!bb) return null;
          const nome = gruppi?.find((g) => g.id === id)?.name ?? "";
          return (
            <g key={`gruppo-${id}`} style={{ pointerEvents: "none" }} data-testid={aperto ? "gruppo-aperto" : "gruppo-selezionato"}>
              <rect x={bb.x1 - 6} y={bb.y1 - 6} width={bb.x2 - bb.x1 + 12} height={bb.y2 - bb.y1 + 12}
                    fill="none" stroke="#38bdf8" strokeWidth={aperto ? 1 : 1.5}
                    strokeDasharray={aperto ? "2 4" : "6 3"} opacity={aperto ? 0.6 : 1} />
              {nome && (
                <text x={bb.x1 - 6} y={bb.y1 - 10} fontSize={11} fill="#38bdf8" opacity={aperto ? 0.7 : 1}>
                  {nome}
                </text>
              )}
            </g>
          );
        });
      })()}

      {/* ── T-53 · il percorso di MOVIMENTO, modificabile qui ─────────────────
          Prima si vedeva solo il crocino della riga in modifica nella tabella:
          disegnare un percorso voleva dire immaginarlo e batterlo a macchina.

          Sta **fuori** dal gruppo degli oggetti (chiuso poco sopra) e dentro
          quello di zoom+pan, quindi lavora in coordinate pagina come il
          tracciato stesso. Non è legato ad «Anteprima effetti»: quello accende
          il movimento, e un percorso si modifica guardandolo fermo, non mentre
          l'oggetto ci scorre sopra. */}
      {onMove && selIds.length === 1 && (() => {
        const obj = objects.find((o) => o.id === selIds[0]);
        // Lo stesso editor di punti vale per la polilinea (26-09-2026): i suoi
        // `points` al posto del `motion_path`, con maniglie azzurre per non
        // confonderli con un percorso di movimento.
        // Lo stesso editor di punti vale per il tubo (20-10-2026): anche i suoi
        // `points` si spostano, si dividono e si cancellano con le maniglie.
        const polilinea = obj?.type === "polyline" || obj?.type === "pipe";
        if (!polilinea && !tracciatoVisibile(obj, mostraTracciato)) return null;
        const tubo = obj?.type === "pipe";
        // Un tubo agganciato ha i capi dove sono le bocche, non dove dice il file
        // (02-11-2026: il punto scritto, vecchio, compariva come un pallino
        // azzurro che non si muoveva). Gli stessi capi delle maniglie gialle.
        // Phase B2: a routed pipe shows its handles on the corners one sees
        // (`editablePipePoints`); they become written points at the first edit.
        const percorso = tubo ? editablePipePath(obj!, anchors) : undefined;
        const punti = percorso ? percorso.points : puntiMovimento(polilinea ? obj!.points : obj!.motion_path);
        const campo: "points" | "motion_path" = polilinea ? "points" : "motion_path";
        const ortogonale = tubo && obj!.routing === "orthogonal";
        // Defects 7-10 of sws-validator: a routed pipe keeps its exit segments.
        const instradato = tubo && (obj!.routing === "orthogonal" || obj!.routing === "diagonal");
        const stubs = instradato ? percorso!.stubs : undefined;
        const ultimoPunto = punti.length - 1;
        const capiFissi: [boolean, boolean] = tubo
          ? [!!obj!.from_obj_id && objects.some((x) => x.id === obj!.from_obj_id),
             !!obj!.to_obj_id && objects.some((x) => x.id === obj!.to_obj_id)]
          : [false, false];
        /** Writes the points of the path: `points`, or `motion_path` saved
         *  with the rule of the table (an empty path is no field). */
        const scriviPercorso = (nuovi: PipePoint[]) =>
          onMove(obj!.id, campo === "points" ? { points: nuovi } : { motion_path: percorsoDaSalvare(nuovi) });
        // The least points a path keeps: two for a pipe or a polyline (and a
        // pipe keeps its ends), none for a motion path (as the table's «−»).
        const puoTogliere = (i: number) => tubo
          ? i > 0 && i < ultimoPunto && removePoint(punti, i, 2) !== null
          : removePoint(punti, i, polilinea ? 2 : 0) !== null;
        const tinta = polilinea ? "#38bdf8" : "#f59e0b";
        const chiusa = polilinea && !!obj!.closed;
        // Chiusa: c'è anche il segmento che torna dall'ultimo al primo punto.
        // Next to an exit corner left out, the grab line starts at the corner.
        const segmenti = (chiusa ? punti : punti.slice(0, -1)).map((_, i) => segmentGuide(punti, i, stubs, chiusa));
        const z = viewT.zoom;
        const r = 5 / z, sw = 1.5 / z;
        const sceltoQui = (i: number) =>
          waypointScelto?.objectId === obj!.id && waypointScelto.index === i;
        const segmentoQui = (i: number) =>
          segmentoScelto?.objectId === obj!.id && segmentoScelto.index === i;
        return (
          // In cattura ＋ il tracciato **si vede** ma non risponde al mouse:
          // ogni clic deve posare un punto, e maniglie cliccabili glieli
          // ruberebbero. Stesso trattamento del layer degli oggetti poco
          // sopra. Prima l'overlay non si disegnava affatto, quindi si posavano
          // punti alla cieca — segnalato dal maintainer al primo uso.
          <g style={captureTarget || inDisegno ? { pointerEvents: "none" } : undefined}>
            {/* la polilinea, tratteggiata e inerte: il bersaglio dei click è
                la linea spessa e trasparente qui sotto, così la linea visibile
                può restare sottile senza diventare impossibile da prendere */}
            {punti.length > 1 && !polilinea && (
              <polyline
                points={punti.map((p) => `${p.x},${p.y}`).join(" ")}
                fill="none" stroke={tinta} strokeWidth={sw} strokeDasharray={`${6 / z} ${4 / z}`}
                opacity={0.8} style={{ pointerEvents: "none" }}
              />
            )}
            {segmenti.map(([p, q], i) => {
              return (
                <line key={`seg-${i}`}
                  x1={p.x} y1={p.y} x2={q.x} y2={q.y}
                  stroke={segmentoQui(i) ? tinta : "transparent"}
                  strokeWidth={segmentoQui(i) ? 3 / z : 10 / z}
                  style={{ cursor: "pointer" }}
                  onMouseDown={(e) => {
                    e.stopPropagation();
                    const rect = e.currentTarget.ownerSVGElement!.getBoundingClientRect();
                    const pt = toSvg(e.clientX - rect.left, e.clientY - rect.top);
                    setSegmentoScelto({ objectId: obj!.id, index: i, punto: { x: snap(pt.x), y: snap(pt.y) } });
                    setPointMenu(null);
                    // Phase B2: pressing a segment also takes it. A click
                    // without movement keeps the bar above; a drag moves the
                    // two points together and closes the bar.
                    dragRef.current = null;
                    selDragRef.current = null;
                    setSelRect(null);
                    openInteraction("history.moveSegment", { n: i + 1 });
                    resizeRef.current = {
                      objId: obj!.id, handle: `seg-${i}`,
                      startX: e.clientX, startY: e.clientY,
                      startObj: { x: p.x, y: p.y, width: 0, height: 0 },
                      segment: {
                        startPoints: punti, field: campo, orthogonal: ortogonale, closed: chiusa, fixedEnds: capiFissi,
                        routed: instradato ? { exits: percorso!.exits, stubs: percorso!.stubs } : undefined,
                      },
                    };
                  }}
                />
              );
            })}
            {/* Phase B2: a «+» in the middle of each segment inserts a point there. */}
            {segmenti.map(([p, q], i) => {
              const m = { x: (p.x + q.x) / 2, y: (p.y + q.y) / 2 };
              return (
                <g key={`ins-${i}`} data-testid={`path-insert-${i}`} style={{ cursor: "copy" }}
                  onMouseDown={(e) => {
                    e.stopPropagation();
                    setSegmentoScelto(null);
                    setPointMenu(null);
                    // The «+» goes away with this redraw, so the `click` of
                    // the same press lands on the `<svg>`, whose `onClick`
                    // clears the selection: the pipe lost its handles and
                    // had to be selected again (maintainer, 04-12-2026).
                    suppressClick.current = true;
                    scriviPercorso(insertMidpoint(punti, i, chiusa, m));
                  }}>
                  <title>{t("props.pathInsertPoint")}</title>
                  <circle cx={m.x} cy={m.y} r={4 / z} fill="var(--brand-surface, #1e293b)" stroke={tinta}
                    strokeWidth={sw} opacity={0.85} />
                  <line x1={m.x - 2.5 / z} y1={m.y} x2={m.x + 2.5 / z} y2={m.y} stroke={tinta} strokeWidth={sw} />
                  <line x1={m.x} y1={m.y - 2.5 / z} x2={m.x} y2={m.y + 2.5 / z} stroke={tinta} strokeWidth={sw} />
                </g>
              );
            })}
            {/* Sul tubo i punti hanno già le maniglie gialle, con la calamita:
                qui restano solo i segmenti, per dividerli. Due maniglie sullo
                stesso punto si contendevano il clic. */}
            {!tubo && punti.map((p, i) => (
              <g key={`wp-${i}`}>
                <line x1={p.x - 8 / z} y1={p.y} x2={p.x + 8 / z} y2={p.y}
                  stroke={tinta} strokeWidth={sw} style={{ pointerEvents: "none" }} />
                <line x1={p.x} y1={p.y - 8 / z} x2={p.x} y2={p.y + 8 / z}
                  stroke={tinta} strokeWidth={sw} style={{ pointerEvents: "none" }} />
                <circle
                  cx={p.x} cy={p.y} r={r}
                  fill={sceltoQui(i) ? tinta : "white"}
                  stroke={tinta} strokeWidth={sw}
                  style={{ cursor: "crosshair" }}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    setSegmentoScelto(null);
                    setPointMenu(puoTogliere(i) ? { objectId: obj!.id, index: i } : null);
                  }}
                  onMouseDown={(e) => {
                    if (e.button !== 0) return;
                    e.stopPropagation();
                    setPointMenu(null);
                    dragRef.current = null;
                    selDragRef.current = null;
                    setSelRect(null);
                    setWaypointScelto({ objectId: obj!.id, index: i });
                    // Il bracket della history: `updateObject` pusha una voce a
                    // ogni chiamata, e senza questo un trascinamento
                    // riempirebbe la cronologia di un passo per pixel.
                    openInteraction(polilinea ? "history.movePolylinePoint" : "history.moveRouteWaypoint", { n: i + 1 });
                    resizeRef.current = {
                      objId: obj!.id, handle: `${polilinea ? "plp" : "mwp"}-${i}`,
                      startX: e.clientX, startY: e.clientY,
                      startObj: { x: p.x, y: p.y, width: 0, height: 0 },
                    };
                  }}
                />
              </g>
            ))}
            {segmentoScelto?.objectId === obj!.id && (() => {
              const i = segmentoScelto.index;
              if (i >= segmenti.length) return null;
              const [a, b] = segmenti[i];
              const cx = (a.x + b.x) / 2, cy = (a.y + b.y) / 2;
              // Barretta in SVG puro e non in `foreignObject`: stesso idioma
              // delle maniglie (tutto diviso per lo zoom), e niente scala
              // annidata da tenere d'accordo.
              const w = 104 / z, h = 22 / z, fs = 11 / z;
              const bottone = (dx: number, testo: string, onClick: () => void) => (
                <g style={{ cursor: "pointer" }} onMouseDown={(e) => { e.stopPropagation(); onClick(); }}>
                  <rect x={cx - w / 2 + dx} y={cy - h - 8 / z} width={w} height={h} rx={4 / z}
                    fill="var(--brand-surface, #1e293b)" stroke={tinta} strokeWidth={sw} />
                  <text x={cx + dx} y={cy - h / 2 - 8 / z} fill="var(--brand-text, #e2e8f0)"
                    fontSize={fs} textAnchor="middle" dominantBaseline="middle"
                    style={{ userSelect: "none" }}>{testo}</text>
                </g>
              );
              const scrivi = (nuovi: { x: number; y: number }[]) => {
                onMove(obj!.id, polilinea ? { points: nuovi } : { motion_path: percorsoDaSalvare(nuovi) });
                setSegmentoScelto(null);
              };
              // Il segmento di chiusura (dall'ultimo al primo) si divide
              // aggiungendo in fondo: è lì che sta, nell'ordine dei punti.
              const dividi = () => i === punti.length - 1
                ? [...punti, segmentoScelto.punto]
                : dividiSegmento(punti, i, segmentoScelto.punto);
              return (
                <>
                  {bottone(-w / 2 - 2 / z, t("props.motionSplitHere"), () => scrivi(dividi()))}
                  {bottone(w / 2 + 2 / z, t("props.motionAppend"),
                    () => scrivi(aggiungiInCoda(punti, { x: obj!.x, y: obj!.y })))}
                </>
              );
            })()}
            {/* Phase B2: the right-click menu of a point, with one entry. */}
            {pointMenu?.objectId === obj!.id && pointMenu.index < punti.length && (() => {
              const p = punti[pointMenu.index];
              const w = 120 / z, h = 22 / z;
              const x = p.x + 8 / z, y = p.y + 8 / z;
              return (
                <g data-testid="path-point-menu" style={{ cursor: "pointer" }}
                  onMouseDown={(e) => {
                    e.stopPropagation();
                    // A pipe (05-12-2026): also an end, and a corner the
                    // router would put back; a freed end joins nothing.
                    const edit = tubo ? removePipePoint(obj!, anchors, pointMenu.index) : null;
                    const nuovi = tubo ? null : removePoint(punti, pointMenu.index, 0);
                    setPointMenu(null);
                    setWaypointScelto(null);
                    if (edit) onMove(obj!.id, { points: edit.points, ...edit.patch });
                    if (nuovi) scriviPercorso(nuovi);
                  }}>
                  <rect x={x} y={y} width={w} height={h} rx={4 / z}
                    fill="var(--brand-surface, #1e293b)" stroke={tinta} strokeWidth={sw} />
                  <text x={x + w / 2} y={y + h / 2} fill="var(--brand-text, #e2e8f0)"
                    fontSize={11 / z} textAnchor="middle" dominantBaseline="middle"
                    style={{ userSelect: "none" }}>{t("props.pathRemovePoint")}</text>
                </g>
              );
            })()}
          </g>
        );
      })()}

      {selRect && (() => {
        const rx = Math.min(selRect.startX, selRect.curX);
        const ry = Math.min(selRect.startY, selRect.curY);
        const rw = Math.abs(selRect.curX - selRect.startX);
        const rh = Math.abs(selRect.curY - selRect.startY);
        const sw = 1 / viewT.zoom;
        return (
          <rect
            x={rx} y={ry} width={rw} height={rh}
            fill="rgba(59,130,246,0.1)" stroke="#3b82f6"
            strokeWidth={sw} strokeDasharray={`${4 * sw} ${2 * sw}`}
            pointerEvents="none"
          />
        );
      })()}

      {/* Line endpoint handles — single selected line in edit mode */}
      {onMove && selIds.length === 1 && (() => {
        const obj = objects.find((o) => o.id === selIds[0]);
        if (!obj || obj.type !== "line") return null;
        const x2 = obj.x2 ?? obj.x + 100;
        const y2 = obj.y2 ?? obj.y;
        const r = 5 / viewT.zoom;
        const sw = 1.5 / viewT.zoom;
        const makeEndpoint = (handle: "p1" | "p2", cx: number, cy: number) => (
          <circle
            key={handle}
            cx={cx} cy={cy} r={r}
            fill="white" stroke="#facc15" strokeWidth={sw}
            style={{ cursor: "crosshair" }}
            onMouseDown={(e) => {
              e.stopPropagation();
              dragRef.current = null;
              selDragRef.current = null;
              setSelRect(null);
              openInteraction("history.moveLineEnd");
              resizeRef.current = {
                objId: obj.id, handle,
                startX: e.clientX, startY: e.clientY,
                startObj: { x: obj.x ?? 0, y: obj.y ?? 0, width: 0, height: 0, x2, y2 },
              };
            }}
          />
        );
        return <>{makeEndpoint("p1", obj.x ?? 0, obj.y ?? 0)}{makeEndpoint("p2", x2, y2)}</>;
      })()}

      {/* Pipe waypoint handles — single selected pipe in edit mode */}
      {onMove && selIds.length === 1 && (() => {
        const obj = objects.find((o) => o.id === selIds[0]);
        if (!obj || obj.type !== "pipe") return null;
        // I capi agganciati si mostrano dove sono davvero, non dove dice il
        // file: un tubo agganciato può avere i punti scritti a zero.
        // Un tubo con i due capi agganciati può non avere punti scritti: le
        // maniglie stanno comunque sui capi, e al primo trascinamento i punti
        // si scrivono nel tubo (sotto, nel mousedown).
        // Phase B2: with `orthogonal` or `diagonal` the handles sit on the
        // corners one sees, not only on the written points.
        const scritti = obj.points ?? [];
        const pts = editablePipePoints(obj, anchors);
        const r = 5 / viewT.zoom;
        const sw = 1.5 / viewT.zoom;
        const presa = capoInPresa?.pipeId === obj.id ? capoInPresa : null;
        return (
          <>
            {/* Mentre si trascina un capo: le bocche della pagina, e l'anello
                sul bersaglio dove il capo si aggancerebbe. */}
            {presa && bersagli(anchors, obj.id).filter((b) => b.bocca).map((b) => (
              <circle key={`b-${b.objId}-${b.porta}`} data-testid={`bocca-${b.objId}-${b.porta}`}
                cx={b.x} cy={b.y} r={3.5 / viewT.zoom} fill="#22d3ee" stroke="#0e7490" strokeWidth={sw}
                style={{ pointerEvents: "none" }} />
            ))}
            {presa?.bersaglio && (
              <circle cx={presa.bersaglio.x} cy={presa.bersaglio.y} r={9 / viewT.zoom}
                fill="none" stroke="#22d3ee" strokeWidth={2 / viewT.zoom} style={{ pointerEvents: "none" }} />
            )}
            {/* Phase B3: each label of the list has a handle where it sits. */}
            {(obj.pipe_labels ?? []).map((l, i) => {
              const place = labelPlace(percorsoTubo(obj, anchors), l.position, l.offset);
              // The label in hand: larger, with a yellow edge, as its card
              // in the properties panel (maintainer, 04-12-2026).
              const scelta = etichettaScelta?.objectId === obj.id && etichettaScelta.index === i;
              const side = (scelta ? 10 : 7) / viewT.zoom;
              return (
                <rect key={`lbl-${i}`} data-testid={`pipe-label-handle-${i}`} data-selected={scelta || undefined}
                  x={place.x - side / 2} y={place.y - side / 2} width={side} height={side}
                  fill="#22d3ee" stroke={scelta ? "#facc15" : "#0e7490"} strokeWidth={scelta ? 2 * sw : sw} style={{ cursor: "move" }}
                  onMouseDown={(e) => {
                    if (e.button !== 0) return;
                    e.stopPropagation();
                    useAppStore.getState().setSelectedPipeLabel({ objectId: obj.id, index: i });
                    dragRef.current = null;
                    selDragRef.current = null;
                    setSelRect(null);
                    openInteraction("history.movePipeLabel", { n: i + 1 });
                    resizeRef.current = {
                      objId: obj.id, handle: `lbl-${i}`,
                      startX: e.clientX, startY: e.clientY,
                      startObj: { x: place.x, y: place.y, width: 0, height: 0 },
                    };
                  }}>
                  <title>{t("props.pipeLabelDrag")}</title>
                </rect>
              );
            })}
            {pts.map((pt, i) => (
              <circle key={i} data-testid={`pipe-point-${i}`}
                cx={pt.x} cy={pt.y} r={r}
                fill={waypointScelto?.objectId === obj.id && waypointScelto.index === i ? "#facc15" : "white"}
                stroke="#facc15" strokeWidth={sw}
                style={{ cursor: "crosshair" }}
                onContextMenu={(e) => {
                  // Phase B2: «Remove the point». Since 05-12-2026 also on an
                  // end: the point before it becomes the end.
                  e.preventDefault();
                  e.stopPropagation();
                  setSegmentoScelto(null);
                  setPointMenu(pts.length > 2 ? { objectId: obj.id, index: i } : null);
                }}
                onMouseDown={(e) => {
                  if (e.button !== 0) return;
                  e.stopPropagation();
                  setPointMenu(null);
                  dragRef.current = null;
                  selDragRef.current = null;
                  setSelRect(null);
                  // The point in hand is the one Delete removes (05-12-2026).
                  setWaypointScelto({ objectId: obj.id, index: i });
                  openInteraction("history.moveWaypoint", { n: i });
                  // The visible points become written points at the first
                  // touch, also when the pipe had none.
                  if (!samePoints(scritti, pts)) onMove(obj.id, { points: pts });
                  resizeRef.current = {
                    objId: obj.id, handle: `wp-${i}`,
                    startX: e.clientX, startY: e.clientY,
                    startObj: { x: pt.x, y: pt.y, width: 0, height: 0 },
                  };
                }}
              />
            ))}
          </>
        );
      })()}

      {/* Resize handles — single selection, edit mode, not line/grid/pipe.
          F8.4: gli oggetti RUOTATI non sono più esclusi — le maniglie girano
          col box (stesso transform dell'oggetto) e il movimento del mouse
          viene proiettato sugli assi locali in handleMouseMove. In più c'è la
          maniglia di rotazione sopra il bordo alto. */}
      {onMove && selIds.length === 1 && (() => {
        const obj = objects.find((o) => o.id === selIds[0]);
        if (!obj || obj.type === "line" || obj.type === "grid" || obj.type === "pipe" || obj.type === "polyline") return null;
        // Un testo senza wrap non ha `width`/`height` e la sua `y` è la linea di
        // base: `objBBox` darebbe un rettangolo che parte SOTTO le lettere (e di
        // area zero su un testo appena creato, con le otto maniglie sovrapposte
        // in un punto). Qui si usa il riquadro che il testo occupa davvero.
        const testoSemplice = obj.type === "text" && !obj.text_wrap;
        const rt = testoSemplice ? riquadroTestoSemplice(obj, contenutoTesto(obj, tagValues, descrizioniProgetto)) : null;
        const bb = rt
          ? { x1: rt.x, y1: rt.y, x2: rt.x + rt.w, y2: rt.y + rt.h }
          : objBBox(obj);
        const cx = (bb.x1 + bb.x2) / 2;
        const cy = (bb.y1 + bb.y2) / 2;
        const hs = 4 / viewT.zoom;
        const sw = 1.5 / viewT.zoom;
        const rot = obj.rotation ?? 0;
        // Stesso centro di rotazione di applyTransform: il centro del box.
        const groupTf = rot !== 0 ? `rotate(${rot} ${cx} ${cy})` : undefined;
        const handles: { id: string; x: number; y: number; cursor: string }[] = [
          { id: "tl", x: bb.x1, y: bb.y1, cursor: "nw-resize" },
          { id: "tc", x: cx,    y: bb.y1, cursor: "n-resize"  },
          { id: "tr", x: bb.x2, y: bb.y1, cursor: "ne-resize" },
          { id: "ml", x: bb.x1, y: cy,    cursor: "w-resize"  },
          { id: "mr", x: bb.x2, y: cy,    cursor: "e-resize"  },
          { id: "bl", x: bb.x1, y: bb.y2, cursor: "sw-resize" },
          { id: "bc", x: cx,    y: bb.y2, cursor: "s-resize"  },
          { id: "br", x: bb.x2, y: bb.y2, cursor: "se-resize" },
        ];
        const rotHandleY = bb.y1 - 18 / viewT.zoom;
        return (
          <g transform={groupTf}>
            {/* Contorno del box ruotato: senza di esso, su un oggetto girato le
                maniglie sembrano galleggiare senza riferimento. */}
            {rot !== 0 && (
              <rect x={bb.x1} y={bb.y1} width={bb.x2 - bb.x1} height={bb.y2 - bb.y1}
                fill="none" stroke="#facc15" strokeWidth={sw} strokeDasharray={`${3 / viewT.zoom} ${2 / viewT.zoom}`}
                style={{ pointerEvents: "none" }} />
            )}
            {handles.map(({ id, x, y, cursor }) => (
              <rect
                key={id}
                x={x - hs} y={y - hs} width={hs * 2} height={hs * 2}
                fill="white" stroke="#facc15" strokeWidth={sw}
                style={{ cursor }}
                onMouseDown={(e) => {
                  e.stopPropagation();
                  dragRef.current = null;
                  selDragRef.current = null;
                  setSelRect(null);
                  openInteraction("history.resizeObject");
                  resizeRef.current = {
                    objId: obj.id,
                    handle: id,
                    startX: e.clientX,
                    startY: e.clientY,
                    // Sul testo semplice si parte dal riquadro delle lettere, non
                    // da `x`/`y`/`width`/`height`: la `y` è la linea di base e le
                    // misure non esistono. Così il box nasce esattamente dove il
                    // testo è già, e il primo trascinamento lo allarga invece di
                    // farlo saltare.
                    startObj: rt
                      ? { x: rt.x, y: rt.y, width: rt.w, height: rt.h }
                      : { x: obj.x ?? 0, y: obj.y ?? 0,
                          width: obj.width ?? 0, height: obj.height ?? 0 },
                    accendiWrap: testoSemplice,
                    rotation: rot,
                  };
                }}
              />
            ))}
            {/* F8.4 — maniglia di rotazione: prima l'angolo si poteva cambiare
                solo digitandolo nel pannello. */}
            <line x1={cx} y1={bb.y1} x2={cx} y2={rotHandleY}
              stroke="#facc15" strokeWidth={sw} style={{ pointerEvents: "none" }} />
            <circle
              cx={cx} cy={rotHandleY} r={5 / viewT.zoom}
              fill="#facc15" stroke="#0f172a" strokeWidth={sw}
              style={{ cursor: "grab" }}
              onMouseDown={(e) => {
                e.stopPropagation();
                dragRef.current = null;
                selDragRef.current = null;
                setSelRect(null);
                openInteraction("history.rotateObject");
                // toSvg vuole coordinate RELATIVE al riquadro dell'svg (come
                // ogni altro punto di conversione qui): passandogli clientX/Y
                // grezzi l'angolo iniziale era sbagliato e la rotazione partiva
                // da un delta casuale.
                const svgEl = (e.currentTarget as SVGElement).ownerSVGElement!;
                const rect = svgEl.getBoundingClientRect();
                const pt0 = toSvg(e.clientX - rect.left, e.clientY - rect.top);
                rotateRef.current = {
                  objId: obj.id,
                  cx, cy,
                  startRotation: rot,
                  startAngle: Math.atan2(pt0.y - cy, pt0.x - cx) * 180 / Math.PI,
                };
              }}
            />
          </g>
        );
      })()}

      {/* Grid interior border handles — single grid selected, edit mode.
          6 px corridor centred on each interior column/row border. Rendered
          AFTER cells (and AFTER the 8 corner handles) so they win the
          pointer hit-test inside the corridor. */}
      {onMove && selIds.length === 1 && (() => {
        const obj = objects.find((o) => o.id === selIds[0]);
        if (!obj || obj.type !== "grid") return null;
        const w = obj.width ?? 400;
        const h = obj.height ?? 300;
        const nRows = obj.grid_rows ?? 2;
        const nCols = obj.grid_cols ?? 2;
        const colWidthsDef = (obj.col_widths as number[] | undefined) ?? [];
        const colW: number[] = [];
        for (let c = 0; c < nCols; c++) {
          colW.push(c < colWidthsDef.length ? colWidthsDef[c] : w / nCols);
        }
        const rowHeightsDef = (obj.row_heights as number[] | undefined) ?? [];
        const rowH: number[] = [];
        for (let r = 0; r < nRows; r++) {
          rowH.push(r < rowHeightsDef.length ? rowHeightsDef[r] : h / nRows);
        }
        const colX: number[] = [];
        let cx0 = obj.x; for (let c = 0; c < nCols; c++) { colX.push(cx0); cx0 += colW[c]; }
        const rowY: number[] = [];
        let ry0 = obj.y; for (let r = 0; r < nRows; r++) { rowY.push(ry0); ry0 += rowH[r]; }
        const hitWidth = 6 / viewT.zoom;
        return (
          <>
            {Array.from({ length: Math.max(0, nCols - 1) }, (_, i) => (
              <rect
                key={`gbv-${i}`}
                x={colX[i + 1] - hitWidth / 2} y={obj.y}
                width={hitWidth} height={h}
                fill="transparent"
                style={{ cursor: "col-resize" }}
                onMouseDown={(e) => {
                  e.stopPropagation();
                  dragRef.current = null;
                  resizeRef.current = null;
                  selDragRef.current = null;
                  setSelRect(null);
                  openInteraction("history.resizeColumn", { n: i + 1 });
                  gridBorderRef.current = {
                    objId: obj.id, axis: "col", index: i + 1,
                    startMouse: e.clientX,
                    startA: colW[i], startB: colW[i + 1],
                    startSizes: colW.slice(),
                  };
                }}
                onClick={(e) => e.stopPropagation()}
              />
            ))}
            {Array.from({ length: Math.max(0, nRows - 1) }, (_, i) => (
              <rect
                key={`gbh-${i}`}
                x={obj.x} y={rowY[i + 1] - hitWidth / 2}
                width={w} height={hitWidth}
                fill="transparent"
                style={{ cursor: "row-resize" }}
                onMouseDown={(e) => {
                  e.stopPropagation();
                  dragRef.current = null;
                  resizeRef.current = null;
                  selDragRef.current = null;
                  setSelRect(null);
                  openInteraction("history.resizeRow", { n: i + 1 });
                  gridBorderRef.current = {
                    objId: obj.id, axis: "row", index: i + 1,
                    startMouse: e.clientY,
                    startA: rowH[i], startB: rowH[i + 1],
                    startSizes: rowH.slice(),
                  };
                }}
                onClick={(e) => e.stopPropagation()}
              />
            ))}
          </>
        );
      })()}

      {/* Sub-grid border handles — for every split cell (and every nested
          sub-cell that's also split) of the selected grid, render a 6 px
          transparent corridor over the divider. Walks `cell.sub` recursively
          so multi-level splits are all draggable. */}
      {onMove && selIds.length === 1 && (() => {
        const obj = objects.find((o) => o.id === selIds[0]);
        if (!obj || obj.type !== "grid") return null;
        const w = obj.width ?? 400;
        const h = obj.height ?? 300;
        const nRows = obj.grid_rows ?? 2;
        const nCols = obj.grid_cols ?? 2;
        const colWidthsDef = (obj.col_widths as number[] | undefined) ?? [];
        const colW: number[] = [];
        for (let c = 0; c < nCols; c++) colW.push(c < colWidthsDef.length ? colWidthsDef[c] : w / nCols);
        const rowHeightsDef = (obj.row_heights as number[] | undefined) ?? [];
        const rowH: number[] = [];
        for (let r = 0; r < nRows; r++) rowH.push(r < rowHeightsDef.length ? rowHeightsDef[r] : h / nRows);
        const colX: number[] = [];
        let cx0 = obj.x; for (let c = 0; c < nCols; c++) { colX.push(cx0); cx0 += colW[c]; }
        const rowY: number[] = [];
        let ry0 = obj.y; for (let r = 0; r < nRows; r++) { rowY.push(ry0); ry0 += rowH[r]; }
        const hitWidth = 6 / viewT.zoom;
        const cells = (obj.grid_cells as GridCell[] | undefined) ?? [];

        // Recursive helper: yields one handle per SubGrid along the tree.
        const handles: React.ReactNode[] = [];
        const walk = (
          sg: import("@/types").SubGrid,
          cellRow: number, cellCol: number,
          x: number, y: number, w: number, h: number,
          path: ("a" | "b")[],
        ) => {
          const ratio = Math.max(0.05, Math.min(0.95, sg.ratio ?? 0.5));
          // Emit one handle for THIS SubGrid (the divider between a and b).
          if (sg.orientation === "rows") {
            const borderY = y + h * ratio;
            handles.push(
              <rect
                key={`sbh-${cellRow}-${cellCol}-${path.join("")}`}
                x={x} y={borderY - hitWidth / 2}
                width={w} height={hitWidth}
                fill="transparent"
                style={{ cursor: "row-resize" }}
                onMouseDown={(e) => {
                  e.stopPropagation();
                  dragRef.current = null;
                  resizeRef.current = null;
                  selDragRef.current = null;
                  setSelRect(null);
                  openInteraction("history.resizeSubCell");
                  subBorderRef.current = {
                    objId: obj.id, row: cellRow, col: cellCol, path,
                    orientation: "rows",
                    startMouse: e.clientY,
                    startRatio: ratio,
                    cellPxSize: h,
                  };
                }}
                onClick={(e) => e.stopPropagation()}
              />,
            );
          } else {
            const borderX = x + w * ratio;
            handles.push(
              <rect
                key={`sbv-${cellRow}-${cellCol}-${path.join("")}`}
                x={borderX - hitWidth / 2} y={y}
                width={hitWidth} height={h}
                fill="transparent"
                style={{ cursor: "col-resize" }}
                onMouseDown={(e) => {
                  e.stopPropagation();
                  dragRef.current = null;
                  resizeRef.current = null;
                  selDragRef.current = null;
                  setSelRect(null);
                  openInteraction("history.resizeSubCell");
                  subBorderRef.current = {
                    objId: obj.id, row: cellRow, col: cellCol, path,
                    orientation: "cols",
                    startMouse: e.clientX,
                    startRatio: ratio,
                    cellPxSize: w,
                  };
                }}
                onClick={(e) => e.stopPropagation()}
              />,
            );
          }
          // Recurse into each slot if it has its own sub.
          let aX = x, aY = y, aW = w, aH = h, bX = x, bY = y, bW = w, bH = h;
          if (sg.orientation === "rows") {
            aH = h * ratio; bY = y + aH; bH = h - aH;
          } else {
            aW = w * ratio; bX = x + aW; bW = w - aW;
          }
          if (sg.a?.sub) walk(sg.a.sub, cellRow, cellCol, aX, aY, aW, aH, [...path, "a"]);
          if (sg.b?.sub) walk(sg.b.sub, cellRow, cellCol, bX, bY, bW, bH, [...path, "b"]);
        };

        for (const cd of cells) {
          if (!cd.sub) continue;
          const rs = cd.rowspan ?? 1;
          const cs = cd.colspan ?? 1;
          let cellW = 0;
          for (let cc = cd.col; cc < Math.min(cd.col + cs, nCols); cc++) cellW += colW[cc];
          let cellH = 0;
          for (let rr = cd.row; rr < Math.min(cd.row + rs, nRows); rr++) cellH += rowH[rr];
          walk(cd.sub, cd.row, cd.col, colX[cd.col], rowY[cd.row], cellW, cellH, []);
        }
        return <>{handles}</>;
      })()}

      {/* Snap guide lines — inside the transform so coords match SVG space */}
      {snapLines.x !== null && (
        <line x1={snapLines.x} y1={-50000} x2={snapLines.x} y2={50000}
          stroke="#06b6d4" strokeWidth={1 / viewT.zoom}
          style={{ pointerEvents: "none" }} />
      )}
      {snapLines.y !== null && (
        <line x1={-50000} y1={snapLines.y} x2={50000} y2={snapLines.y}
          stroke="#06b6d4" strokeWidth={1 / viewT.zoom}
          style={{ pointerEvents: "none" }} />
      )}

      {/* Ruler guides — page-local persisted lines, draggable in edit mode.
          Stroke width is scaled inverse to zoom so the line stays at ~1.5 px
          on screen regardless of zoom level. */}
      {onMove && showRulers && guides.map((g) => {
        const isDragging = guideDragRef.current?.id === g.id;
        const renderPos = isDragging && draggingGuide ? draggingGuide.pos : g.pos;
        const deleting = isDragging && draggingGuide?.deleting;
        const sw = 1.5 / viewT.zoom;
        const stroke = deleting ? "#ef4444" : "#f59e0b";
        return g.axis === "v" ? (
          <line key={g.id}
            x1={renderPos} y1={-50000} x2={renderPos} y2={50000}
            stroke={stroke} strokeWidth={sw} strokeDasharray={`${4 * sw} ${3 * sw}`}
            style={{ cursor: "ew-resize", opacity: deleting ? 0.5 : 1 }}
            onMouseDown={(e) => {
              if (e.button !== 0) return;
              e.stopPropagation();
              guideDragRef.current = { id: g.id, axis: "v", startPos: g.pos };
              setDraggingGuide({ axis: "v", pos: g.pos, deleting: false });
            }}
          />
        ) : (
          <line key={g.id}
            x1={-50000} y1={renderPos} x2={50000} y2={renderPos}
            stroke={stroke} strokeWidth={sw} strokeDasharray={`${4 * sw} ${3 * sw}`}
            style={{ cursor: "ns-resize", opacity: deleting ? 0.5 : 1 }}
            onMouseDown={(e) => {
              if (e.button !== 0) return;
              e.stopPropagation();
              guideDragRef.current = { id: g.id, axis: "h", startPos: g.pos };
              setDraggingGuide({ axis: "h", pos: g.pos, deleting: false });
            }}
          />
        );
      })}

      {/* Preview while creating a brand-new guide (no id committed yet). */}
      {onMove && showRulers && draggingGuide && !guideDragRef.current?.id && (
        draggingGuide.axis === "v" ? (
          <line x1={draggingGuide.pos} y1={-50000} x2={draggingGuide.pos} y2={50000}
            stroke="#f59e0b" strokeWidth={1.5 / viewT.zoom}
            strokeDasharray={`${4 * 1.5 / viewT.zoom} ${3 * 1.5 / viewT.zoom}`}
            style={{ pointerEvents: "none", opacity: draggingGuide.deleting ? 0 : 1 }}
          />
        ) : (
          <line x1={-50000} y1={draggingGuide.pos} x2={50000} y2={draggingGuide.pos}
            stroke="#f59e0b" strokeWidth={1.5 / viewT.zoom}
            strokeDasharray={`${4 * 1.5 / viewT.zoom} ${3 * 1.5 / viewT.zoom}`}
            style={{ pointerEvents: "none", opacity: draggingGuide.deleting ? 0 : 1 }}
          />
        )
      )}
      </g>{/* end zoom+pan group */}

      {/* Rulers — screen-space strips along top and left edges (edit mode).
          Tick spacing adapts to zoom level so labels never collide. Click+drag
          on a ruler spawns a fresh guide on the orthogonal axis. */}
      {onMove && showRulers && (() => {
        const z = viewT.zoom;
        // Pick a tick step that keeps adjacent labels ≥ 50 screen-px apart.
        // Steps follow a 1/2/5 progression across decades so the numbers
        // remain "round" at every zoom (e.g. 10, 20, 50, 100, 200, 500, 1000).
        const targetPx = 50;
        const rawStep = targetPx / z;
        const pow = Math.pow(10, Math.floor(Math.log10(rawStep)));
        const norm = rawStep / pow;
        const niceStep = (norm < 2 ? 1 : norm < 5 ? 2 : 5) * pow;
        // Visible range in SVG space — derive from element rect at render
        // time. We use a safe wide range as fallback (rendering offscreen
        // ticks is cheap).
        const el = svgRef.current;
        const wScreen = el?.clientWidth ?? 2000;
        const hScreen = el?.clientHeight ?? 1000;
        const minX = (-viewT.panX) / z;
        const maxX = (wScreen - viewT.panX) / z;
        const minY = (-viewT.panY) / z;
        const maxY = (hScreen - viewT.panY) / z;
        const firstTickX = Math.ceil(minX / niceStep) * niceStep;
        const firstTickY = Math.ceil(minY / niceStep) * niceStep;
        const ticksX: number[] = [];
        for (let v = firstTickX; v <= maxX; v += niceStep) ticksX.push(v);
        const ticksY: number[] = [];
        for (let v = firstTickY; v <= maxY; v += niceStep) ticksY.push(v);

        const rulerStyle: React.CSSProperties = {
          fill: "var(--brand-bg, #0f172a)", stroke: "var(--brand-surface-2, #334155)", strokeWidth: 1,
          cursor: "crosshair",
        };

        return (
          <g>
            {/* Top strip */}
            <rect x={0} y={0} width="100%" height={RULER_PX}
              style={rulerStyle}
              onMouseDown={(e) => {
                if (e.button !== 0 || !onMove) return;
                e.stopPropagation();
                const rect = (e.currentTarget.ownerSVGElement!).getBoundingClientRect();
                const pt = toSvg(e.clientX - rect.left, e.clientY - rect.top);
                guideDragRef.current = { id: null, axis: "v", startPos: pt.x };
                setDraggingGuide({ axis: "v", pos: pt.x, deleting: false });
              }}
            />
            {ticksX.map((v) => {
              const sx = v * z + viewT.panX;
              if (sx < RULER_PX) return null;
              return (
                <g key={`tx-${v}`} style={{ pointerEvents: "none" }}>
                  <line x1={sx} y1={RULER_PX - 5} x2={sx} y2={RULER_PX} strokeWidth={1}
                    style={{ stroke: "var(--brand-text-muted, #64748b)" }} />
                  <text x={sx + 2} y={11}
                    style={{ fontSize: 9, fill: "var(--brand-text-muted, #64748b)", fontFamily: "monospace" }}>
                    {v}
                  </text>
                </g>
              );
            })}
            {/* Left strip */}
            <rect x={0} y={0} width={RULER_PX} height="100%"
              style={rulerStyle}
              onMouseDown={(e) => {
                if (e.button !== 0 || !onMove) return;
                e.stopPropagation();
                const rect = (e.currentTarget.ownerSVGElement!).getBoundingClientRect();
                const pt = toSvg(e.clientX - rect.left, e.clientY - rect.top);
                guideDragRef.current = { id: null, axis: "h", startPos: pt.y };
                setDraggingGuide({ axis: "h", pos: pt.y, deleting: false });
              }}
            />
            {ticksY.map((v) => {
              const sy = v * z + viewT.panY;
              if (sy < RULER_PX) return null;
              return (
                <g key={`ty-${v}`} style={{ pointerEvents: "none" }}>
                  <line x1={RULER_PX - 5} y1={sy} x2={RULER_PX} y2={sy} strokeWidth={1}
                    style={{ stroke: "var(--brand-text-muted, #64748b)" }} />
                  <text x={2} y={sy + 8} transform={`rotate(-90 ${10} ${sy})`}
                    style={{ fontSize: 9, fill: "var(--brand-text-muted, #64748b)", fontFamily: "monospace" }}>
                    {v}
                  </text>
                </g>
              );
            })}
            {/* Corner square */}
            <rect x={0} y={0} width={RULER_PX} height={RULER_PX}
              strokeWidth={1}
              style={{ fill: "var(--brand-surface, #1e293b)", stroke: "var(--brand-surface-2, #334155)", cursor: "pointer" }}
              onClick={(e) => { e.stopPropagation(); toggleRulers(); }}
            >
              <title>{t("canvas.rulersHide")}</title>
            </rect>
            <text x={RULER_PX / 2} y={RULER_PX / 2 + 3} textAnchor="middle"
              style={{ fontSize: 10, fill: "var(--brand-text-muted, #64748b)", pointerEvents: "none", fontFamily: "monospace" }}>
              ⟂
            </text>
          </g>
        );
      })()}

      {/* Ruler toggle button when rulers are hidden — small icon top-left. */}
      {onMove && !showRulers && (
        <g style={{ cursor: "pointer" }} onClick={(e) => { e.stopPropagation(); toggleRulers(); }}>
          <rect x={2} y={2} width={20} height={20}
            style={{ fill: "var(--brand-surface, #1e293b)", stroke: "var(--brand-surface-2, #334155)" }} />
          <text x={12} y={16} textAnchor="middle"
            style={{ fontSize: 11, fill: "var(--brand-text-muted, #64748b)", fontFamily: "monospace", pointerEvents: "none" }}>⟂</text>
          <title>{t("canvas.rulersShow")}</title>
        </g>
      )}

      {/* The zoom readout and the fit button used to live here, in the canvas
          corner. They are now in the editor toolbar (EditorToolbar), which
          also carries the zoom slider — one readout, one place. */}

      {/* Mouse position indicator — bottom-left, outside the transform */}
      {onMove && mousePos && (
        <text x={6} y="100%" dy={-6}
          style={{ fontSize: 10, fill: "#475569", pointerEvents: "none", fontFamily: "monospace" }}>
          X:{Math.round(mousePos.x)} Y:{Math.round(mousePos.y)}
        </text>
      )}
    </svg>
    </DarkPage.Provider>
    </>
  );
}

// ── Per-object props ──────────────────────────────────────────────────────────

export interface ObjProps {
  obj: SynopticObject;
  /** The page wrapper draws the quality dot itself, out of the grey group of
   *  a Bad value (28-11-2026): the type branches then skip theirs. Children of
   *  a faceplate or a grid do not get it, and keep drawing their own. */
  qualityDotOutside?: boolean;
  /** Full list of page objects — used by pipe rendering to resolve anchor points. */
  objects: SynopticObject[];
  /** A top-level `tone_from_surface` object (the clock): the tone of the
   *  surface under it (`surfaceTones`). Absent: the page tone. */
  surfaceDark?: boolean;
  tagValues: Record<string, TagState>;
  selected: boolean;
  /** Size of the current multi-selection (whole page, not just this object).
   *  Used to tell "drag one of several already-selected objects" (preserve
   *  the group) apart from "click a single selected object" (default 0/1 —
   *  unused, so nested/non-interactive SvgObject instances need not pass it). */
  selectedCount?: number;
  isEditMode: boolean;
  customSymbols: CustomSymbol[];
  faceplates?: FaceplateDef[];
  selectedCell?: { objectId: string; row: number; col: number } | null;
  selectedCellChild?: { objectId: string; row: number; col: number } | null;
  selectedCellRange?: { objectId: string; r1: number; c1: number; r2: number; c2: number } | null;
  selectedSubCell?: { objectId: string; row: number; col: number; path: ("a" | "b")[] } | null;
  onSelect?: (id: string | null, shift?: boolean) => void;
  /** `apriGruppo`: doppio clic su un membro di un gruppo (vedi `startDrag`). */
  onStartDrag?: (e: React.MouseEvent<SVGElement>, obj: SynopticObject, apriGruppo?: boolean) => void;
  onWriteTag?: (tagId: string, value: string | number | boolean) => void;
  onScript?: (fn: string, args: Record<string, string | number | boolean>) => void;
  onNavigate?: (pageId: string) => void;
  onSelectCell?: (objectId: string, row: number, col: number) => void;
  onSelectCellChild?: (objectId: string, row: number, col: number) => void;
  onSelectCellRange?: (objectId: string, r1: number, c1: number, r2: number, c2: number) => void;
  onSelectSubCell?: (objectId: string, row: number, col: number, path: ("a" | "b")[]) => void;
  onExpandTrend?: (obj: SynopticObject) => void;
}

// ── Data log (F5.4): tabella storica paginata ───────────────────────────────
// Scarica la finestra (fino a 5000 campioni) e pagina lato client — il
// server non ha ancora un offset di paginazione; è annotato nel piano.
function DataLogWidget({ tag, windowS, pageSize, width, height, decimals, unit, corpo = 11, light = false }: {
  tag: string; windowS: number; pageSize: number; width: number; height: number;
  decimals: number; unit?: string;
  /** Il corpo della tabella e della barra delle pagine (25-10-2026). */
  corpo?: number;
  /** N2: the surface of the object is light; the inks take their dark
   *  counterparts (`tableInk`). False: the literals of before. */
  light?: boolean;
}) {
  const { t } = useTranslation();
  const [rows, setRows] = useState<Sample[]>([]);
  const [page, setPage] = useState(0);
  const [loading, setLoading] = useState(false);

  const load = useCallback(async () => {
    if (!tag) return;
    setLoading(true);
    try {
      const now = Date.now();
      const hist = await api.getHistory(tag, { fromMs: now - windowS * 1000, toMs: now, limit: 5000 });
      setRows(hist.slice().reverse()); // più recenti in alto
      setPage(0);
    } catch { /* storico non disponibile */ }
    setLoading(false);
  }, [tag, windowS]);

  useEffect(() => { void load(); }, [load]);

  const pages = Math.max(1, Math.ceil(rows.length / pageSize));
  const pageRows = rows.slice(page * pageSize, (page + 1) * pageSize);
  const qColor = (q: string) => q === "Good" ? "var(--brand-success, #22c55e)"
    : q === "Bad" ? "var(--brand-danger, #ef4444)" : "var(--brand-warning, #eab308)";
  const ink = tableInk(light);
  const dim = light ? "#475569" : "#64748b";
  const btn = { background: ink.surface, border: `1px solid ${ink.surface2}`, borderRadius: 3, color: "inherit", cursor: "pointer", padding: "0 6px" };

  return (
    <div style={{ width, height, display: "flex", flexDirection: "column", fontSize: corpo,
                  color: ink.text, boxSizing: "border-box" }}>
      <div style={{ display: "flex", alignItems: "center", gap: 6, padding: "2px 4px", flexShrink: 0 }}>
        <button onClick={() => setPage((p) => Math.max(0, p - 1))} disabled={page === 0}
          style={btn}>◀</button>
        <span style={{ color: dim }}>{page + 1}/{pages}</span>
        <button onClick={() => setPage((p) => Math.min(pages - 1, p + 1))} disabled={page >= pages - 1}
          style={btn}>▶</button>
        <button onClick={() => void load()} title={t("canvas.refresh")}
          style={btn}>⟳</button>
        <div style={{ flex: 1 }} />
        <button onClick={() => api.exportHistoryCsv([tag], Date.now() - windowS * 1000, Date.now())} title={t("canvas.exportCsv")}
          style={btn}>⬇ CSV</button>
        {loading && <span style={{ color: dim }}>…</span>}
      </div>
      <div style={{ flex: 1, overflowY: "auto", border: `1px solid ${ink.surface}`, borderRadius: 3 }}>
        <table style={{ width: "100%", borderCollapse: "collapse" }}>
          <thead>
            <tr style={{ position: "sticky", top: 0, background: ink.surface, color: ink.textMuted }}>
              <th style={{ textAlign: "left", padding: "2px 6px", fontWeight: 600 }}>Ora</th>
              <th style={{ textAlign: "right", padding: "2px 6px", fontWeight: 600 }}>{t("canvas.value")}</th>
              <th style={{ textAlign: "center", padding: "2px 6px", fontWeight: 600 }}>Q</th>
            </tr>
          </thead>
          <tbody>
            {pageRows.map((r, i) => {
              const n = Number(r.value);
              return (
                <tr key={r.ts_ms + "-" + i} style={{ background: i % 2 === 0 ? "transparent" : light ? "#f1f5f9" : "rgba(30,41,59,0.4)" }}>
                  <td style={{ padding: "1px 6px", fontFamily: "monospace", whiteSpace: "nowrap" }}>
                    {panelDateTimeString(r.ts_ms, undefined, { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit", second: "2-digit" })}
                  </td>
                  <td style={{ padding: "1px 6px", textAlign: "right", fontFamily: "monospace" }}>
                    {Number.isFinite(n) ? n.toFixed(decimals) : String(r.value)}{unit ? ` ${unit}` : ""}
                  </td>
                  <td style={{ padding: "1px 6px", textAlign: "center", color: qColor(r.quality) }}>●</td>
                </tr>
              );
            })}
            {pageRows.length === 0 && !loading && (
              <tr><td colSpan={3} style={{ padding: 8, textAlign: "center", color: dim }}>{t("canvas.noSamplesInTheWindow")}</td></tr>
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
}

// ── KPI tile (F5.5): confronto vs periodo precedente ────────────────────────
// Media della finestra corrente vs media della finestra precedente via
// /api/history/:tag/stats (due chiamate), aggiornato ogni 30 s; in edit una
// volta sola, al montaggio (regola UI 1: niente polling in edit).
/** Margine orizzontale del testo di «Data e ora» (lo stesso in `lvgl_render.rs`). */
const PAD_OROLOGIO = 6;

/** Il testo di «Data e ora», rinfrescato ogni secondo dall'orologio del browser. */
function TestoOrologio({ formato, secondi, modello, lingua }: {
  formato?: string; secondi: boolean; modello?: string; lingua: string;
}) {
  const [ora, setOra] = useState(() => new Date());
  useEffect(() => {
    const t = setInterval(() => setOra(new Date()), 1000);
    return () => clearInterval(t);
  }, []);
  return <>{testoOrologio(componentiDi(ora), formato, secondi, modello, lingua)}</>;
}

/** What a `kpi_tile` reads from its window, every 30 s: the change in percent
 *  of the mean against the window before (top right), and with `show_mean`
 *  (29-11-2026) the time-weighted mean of the window on a line under the
 *  value. One read of the two windows for both. Twin of `spawn_kpi_window`
 *  in `hmi-lvgl-viewer/src/client.rs`. */
function KpiWindow({ tag, windowS, corpo = 11, aggiorna = true, delta: deltaAt, mean: meanAt }: {
  tag: string; windowS: number; corpo?: number;
  /** Falso in edit: una richiesta al montaggio e basta. */
  aggiorna?: boolean;
  /** Where the change goes: the right edge and the top. */
  delta: { right: number; y: number };
  /** Where the mean goes, and what it writes. Absent: no mean line. */
  mean?: { x: number; baseline: number; word: string; decimals: number; unit?: string; color: string };
}) {
  const [k, setK] = useState<{ delta: number | null; mean: number | null }>({ delta: null, mean: null });
  useEffect(() => {
    if (!tag) return;
    let cancelled = false;
    const load = async () => {
      try {
        const now = Date.now();
        const w = windowS * 1000;
        const [cur, prev] = await Promise.all([
          api.getHistoryStats(tag, { fromMs: now - w, toMs: now }),
          api.getHistoryStats(tag, { fromMs: now - 2 * w, toMs: now - w }),
        ]);
        if (cancelled) return;
        // A window has a mean when it has samples or a value in force
        // (`covered_ms`, 28-11-2026: with the history on change a steady
        // value has no rows in the window).
        const has = (x: typeof cur) => x.count > 0 || (x.covered_ms ?? 0) > 0;
        setK({
          delta: has(cur) && has(prev) && prev.avg !== 0
            ? ((cur.avg - prev.avg) / Math.abs(prev.avg)) * 100
            : null,
          mean: has(cur) ? cur.avg : null,
        });
      } catch { /* stats non disponibili: nessun confronto */ }
    };
    load();
    const id = aggiorna ? setInterval(load, 30_000) : undefined;
    return () => { cancelled = true; clearInterval(id); };
  }, [tag, windowS, aggiorna]);

  const up = (k.delta ?? 0) >= 0;
  return (
    <>
      {k.delta !== null && (
        <foreignObject x={deltaAt.right - 68} y={deltaAt.y} width={68} height={18} style={{ pointerEvents: "none" }}>
          <div style={{ textAlign: "right" }}>
            <span style={{ fontSize: corpo, fontWeight: 700, color: up ? "var(--brand-success, #22c55e)" : "var(--brand-danger, #ef4444)" }}>
              {up ? "▲" : "▼"} {Math.abs(k.delta).toFixed(1)}%
            </span>
          </div>
        </foreignObject>
      )}
      {meanAt && k.mean !== null && (
        <text x={meanAt.x} y={meanAt.baseline} fill={meanAt.color} fontSize={corpo} style={{ pointerEvents: "none" }}>
          {kpiMeanText(meanAt.word, windowS, k.mean, meanAt.decimals, meanAt.unit)}
        </text>
      )}
    </>
  );
}

// ── AlarmViewerWidget ─────────────────────────────────────────────────────────

function AlarmViewerWidget({ width, height, mode, maxRows, prefix, allowedSev, showAck, showTs, showEmpty, bgColor, showAckAll, showShelve, shelveMinutes, askReason, corpo = 11 }: {
  width: number; height: number; mode: "list" | "banner" | "table";
  /** Il corpo del testo (25-10-2026); accantona e «ACK tutti» lo seguono
   *  (`corpoSecondario`), gli ACK di riga (`corpoAnnotazione`). */
  corpo?: number;
  maxRows: number; prefix: string;
  allowedSev?: AlarmSeverity[];
  showAck: boolean; showTs: boolean; showEmpty: boolean;
  bgColor?: string;
  /** F7.5 — barra con "ACK tutti" sopra l'elenco. */
  showAckAll?: boolean;
  /** F7.5 — pulsante di messa in silenzio (shelve) per riga. */
  showShelve?: boolean;
  shelveMinutes?: number;
  /** F7.5 — chiede un motivo alla conferma (registrato nel journal). */
  askReason?: boolean;
}) {
  const { t } = useTranslation();
  // Gli allarmi arrivano da qui, e prima non li chiedeva nessuno: campanella e
  // banner chiamavano `useAlarmStream`, l'elenco no. Una pagina con **solo**
  // un elenco allarmi restava vuota per sempre — gli allarmi scattavano
  // davvero nel runtime, semplicemente nessuno li aveva chiesti. Segnalato dal
  // maintainer il 23-09-2026 («muovendo lo slider non vedo partire gli
  // allarmi»), con tre allarmi attivi sul server nello stesso momento.
  // Il socket è condiviso (`socketCondiviso`), quindi due elenchi nella stessa
  // pagina non aprono due connessioni.
  useAlarmStream();
  // The secondary texts (time, «no alarm») follow the surface: #94a3b8 on the
  // dark default as before, the dark twin on a light background (S3).
  const secondaryInk = objectSecondaryTextColor(bgColor ?? "#0f172a", useContext(DarkPage));
  const alarmsMap = useAppStore((s) => s.alarms);
  const authRole = useAppStore((s) => s.authRole);
  const canAck = authRole === "Admin" || authRole === "Supervisor" || authRole === "Operator";
  // The 🔇 is Supervisor+, as the manual says (decision 17 of 18-12-2026):
  // an Operator acknowledges, but does not shelve.
  const canShelve = canShelveAlarms(authRole);
  // F1.3: messaggi di allarme localizzati come ogni altro testo di progetto.
  const langTable = useAppStore((s) => s.project?.languages);
  const projLang = useAppStore((s) => s.projectLang);
  const msgLang = effectiveProjectLang(langTable) || projLang;
  const locMsg = (msg?: string) => resolveMsg(msg ?? "", msgLang, langTable);

  const filtered = Object.values(alarmsMap)
    .filter((a) => {
      if (!a.active) return false;
      if (prefix && !a.def.id.startsWith(prefix)) return false;
      if (allowedSev && allowedSev.length > 0 && !allowedSev.includes(a.def.severity!)) return false;
      return true;
    })
    .sort((a, b) => (b.activated_at_ms ?? 0) - (a.activated_at_ms ?? 0))
    .slice(0, maxRows);

  const sevColor = (sev: string) => SEV_COLOR[(sev as AlarmSeverity) ?? "Info"] ?? SEV_COLOR.Info;

  // F7.5 — `askReason`: chiede un commento e lo manda con la conferma (finisce
  // nel journal di audit). Passa da api.ackAlarm invece della fetch nuda, così
  // il body con motivo e utente è uno solo in tutto il codice.
  const handleAck = useCallback(async (id: string, reason?: string) => {
    try {
      const st = useAppStore.getState();
      await api.ackAlarm(id, st.authUser ?? undefined, reason);
    } catch (err) { console.error(err); }
  }, []);

  // Il motivo obbligatorio lo controlla la finestra (`valida`): un motivo vuoto
  // la tiene aperta con l'errore, invece di chiuderla e dirlo dopo (F3).
  const chiediMotivo = useCallback((testo: string) => chiedi({
    testo,
    ok: testoSistema("conferma", msgLang), no: testoSistema("annulla", msgLang),
    valida: (v) => (v.trim() ? null : t("alarm.reasonRequired")),
  }), [msgLang, t]);

  const ackWithReason = useCallback(async (id: string) => {
    if (!askReason) { await handleAck(id); return; }
    const reason = await chiediMotivo(t("alarm.ackReasonPrompt"));
    if (reason === null) return;             // annullato
    await handleAck(id, reason.trim());
  }, [askReason, handleAck, chiediMotivo, t]);

  // F7.5 — ACK massivo: su un impianto che parte con venti allarmi insieme,
  // confermarli uno per uno è il momento in cui l'operatore smette di guardare
  // il pannello. Conferma solo quelli VISIBILI (filtri e prefisso compresi):
  // "acknowledge all" su tutto l'impianto sarebbe una scorciatoia pericolosa.
  const handleAckAll = useCallback(async (ids: string[]) => {
    // Un solo motivo per l'intera infornata: chiederlo venti volte di fila
    // sarebbe la ragione per cui nessuno lo compila.
    let reason: string | undefined;
    if (askReason && ids.length > 0) {
      const r = await chiediMotivo(t("alarm.ackAllReasonPrompt"));
      if (r === null) return;
      reason = r.trim();
    }
    for (const id of ids) await handleAck(id, reason);
  }, [handleAck, askReason, chiediMotivo, t]);

  // F7.5 — shelve dal viewer: mette a tacere un allarme noto per un tempo
  // limitato, con motivo registrato (l'API lo richiede e finisce nel journal).
  const handleShelve = useCallback(async (id: string) => {
    // L'API vuole il motivo: vuoto, la finestra resta aperta e lo dice.
    const reason = (await chiediMotivo(t("alarm.shelveReasonPrompt")))?.trim();
    if (!reason) return;
    try {
      await api.shelveAlarm(id, reason, Math.max(1, shelveMinutes ?? 15) * 60_000,
        useAppStore.getState().authUser ?? "operatore");
    } catch (err) { console.error(err); }
  }, [shelveMinutes, chiediMotivo, t]);

  const containerStyle: React.CSSProperties = {
    width, height,
    background: bgColor ?? "rgba(15,23,42,0.92)",
    overflow: "hidden",
    fontFamily: "monospace",
    fontSize: corpo,
    color: "var(--synoptic-text, #e2e8f0)",
    borderRadius: 4,
    border: "1px solid #334155",
    boxSizing: "border-box",
  };

  if (filtered.length === 0) {
    return (
      <div style={containerStyle}>
        {showEmpty && (
          <div style={{ display: "flex", alignItems: "center", justifyContent: "center", height: "100%", color: secondaryInk }}>
            {testoSistema("nessun_allarme_attivo", msgLang)}
          </div>
        )}
      </div>
    );
  }

  if (mode === "banner") {
    const a = filtered[0];
    const sev = a.def.severity ?? "Warning";
    const text = `${sev.toUpperCase()}: ${locMsg(a.def.message) || a.def.id}`;
    return (
      <div style={{ ...containerStyle, background: sevColor(sev) + "33", display: "flex", alignItems: "center", overflow: "hidden" }}>
        <div style={{
          whiteSpace: "nowrap", animation: filtered.length > 1 ? "hmi-marquee 10s linear infinite" : undefined,
          color: sevColor(sev), fontWeight: "bold", padding: "0 8px",
        }}>
          {text}
        </div>
        <style>{`@keyframes hmi-marquee { 0%{transform:translateX(100%)} 100%{transform:translateX(-100%)} }`}</style>
      </div>
    );
  }

  if (mode === "table") {
    const severityRank = (s: string) => (s === "Critical" ? 0 : s === "Warning" ? 1 : 2);
    const columns: DataTableColumn<AlarmState>[] = [
      {
        key: "severity", header: "●", width: 22, align: "center", filterable: false,
        accessor: (a) => severityRank(a.def.severity ?? "Warning"),
        render: (a) => <span style={{ color: sevColor(a.def.severity ?? "Warning") }}>●</span>,
      },
      { key: "id", header: "ID", accessor: (a) => a.def.id },
      // `|| a.def.id` come nella modalità elenco: un allarme senza messaggio
      // esiste, e una riga con la colonna vuota sembra un difetto del widget
      // invece che un messaggio non scritto.
      { key: "message", header: testoSistema("messaggio", msgLang), accessor: (a) => locMsg(a.def.message) || a.def.id },
      ...(showTs ? [{
        key: "ts", header: testoSistema("attivato", msgLang), width: 68, filterable: false,
        accessor: (a: AlarmState) => a.activated_at_ms ?? 0,
        render: (a: AlarmState) => a.activated_at_ms
          ? panelTimeString(a.activated_at_ms, "it-IT", { hour: "2-digit", minute: "2-digit" })
          : "—",
      } satisfies DataTableColumn<AlarmState>] : []),
      ...(showShelve && canShelve ? [{
        key: "shelve", header: "🔇", width: 30, align: "center" as const, sortable: false, filterable: false,
        accessor: () => "",
        render: (a: AlarmState) => (
          <button
            onClick={(e) => { e.stopPropagation(); void handleShelve(a.def.id); }}
            title={t("alarm.shelveTitle")}
            style={{ fontSize: corpoSecondario(corpo), padding: "1px 4px", background: "transparent", border: "none",
                     color: "#94a3b8", cursor: "pointer" }}
          >🔇</button>
        ),
      } satisfies DataTableColumn<AlarmState>] : []),
      ...(showAck ? [{
        key: "ack", header: "ACK", width: 56, align: "center" as const, sortable: false, filterable: false,
        accessor: () => "",
        render: (a: AlarmState) => canAck && !a.acknowledged ? (
          <button
            onClick={(e) => { e.stopPropagation(); void ackWithReason(a.def.id); }}
            style={{ fontSize: corpoAnnotazione(corpo), padding: "1px 6px", background: "#1e293b", border: "1px solid #334155", borderRadius: 2, color: "#94a3b8", cursor: "pointer" }}
          >
            ACK
          </button>
        ) : a.acknowledged ? <span style={{ color: "#64748b", fontStyle: "italic" }}>ACK</span> : null,
      } satisfies DataTableColumn<AlarmState>] : []),
    ];
    const barH = showAckAll && canAck ? 22 : 0;
    return (
      <div style={{ width, height, boxSizing: "border-box" }}>
        {barH > 0 && (
          <div style={{ height: barH, display: "flex", alignItems: "center", justifyContent: "flex-end", padding: "0 4px" }}>
            <button
              onClick={() => void handleAckAll(filtered.filter((a) => !a.acknowledged).map((a) => a.def.id))}
              disabled={filtered.every((a) => a.acknowledged)}
              title={t("alarm.ackAllTitle")}
              style={{ fontSize: corpoSecondario(corpo), padding: "1px 8px", background: "#1e293b",
                       border: "1px solid #334155", borderRadius: 3,
                       color: "#94a3b8", cursor: "pointer" }}
            >✓ ACK tutti ({filtered.filter((a) => !a.acknowledged).length})</button>
          </div>
        )}
        <DataTable<AlarmState>
          columns={columns}
          rows={filtered}
          rowKey={(a) => a.def.id}
          maxHeight={height - barH}
          compact
          dark
        />
      </div>
    );
  }

  // L'elenco ha le stesse azioni della tabella (collaudo del 07-11-2026): «ACK
  // tutti» e «metti a tacere» c'erano solo in modalità tabella, e nell'elenco
  // — il modo predefinito — le due caselle del pannello proprietà non facevano
  // niente.
  const daConfermare = filtered.filter((a) => !a.acknowledged).map((a) => a.def.id);
  return (
    <div style={{ ...containerStyle, overflowY: "auto" }}>
      {showAckAll && canAck && (
        <div style={{ display: "flex", justifyContent: "flex-end", padding: "2px 4px", borderBottom: "1px solid #1e293b" }}>
          <button
            data-testid="allarmi-ack-tutti"
            onClick={() => void handleAckAll(daConfermare)}
            disabled={daConfermare.length === 0}
            title={t("alarm.ackAllTitle")}
            style={{ fontSize: corpoSecondario(corpo), padding: "1px 8px", background: "#1e293b",
                     border: "1px solid #334155", borderRadius: 3, color: "#94a3b8", cursor: "pointer" }}
          >✓ ACK tutti ({daConfermare.length})</button>
        </div>
      )}
      {filtered.map((a) => {
        const sev = a.def.severity ?? "Warning";
        return (
        <div key={a.def.id} style={{
          display: "flex", alignItems: "center", gap: 4, padding: "2px 6px",
          borderBottom: "1px solid #1e293b",
          background: sevColor(sev) + "18",
        }}>
          <span style={{ color: sevColor(sev), flexShrink: 0 }}>●</span>
          {showTs && a.activated_at_ms && (
            <span style={{ color: secondaryInk, flexShrink: 0 }}>
              {panelTimeString(a.activated_at_ms, "it-IT", { hour: "2-digit", minute: "2-digit" })}
            </span>
          )}
          <span style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
            {locMsg(a.def.message) || a.def.id}
          </span>
          {showShelve && canShelve && (
            <button
              data-testid={`allarme-tacere-${a.def.id}`}
              onClick={(e) => { e.stopPropagation(); void handleShelve(a.def.id); }}
              title={t("alarm.shelveTitle")}
              style={{ fontSize: corpoAnnotazione(corpo), padding: "1px 4px", background: "transparent", border: "none", color: "#94a3b8", cursor: "pointer", flexShrink: 0 }}>
              🔇
            </button>
          )}
          {showAck && canAck && !a.acknowledged && (
            <button
              onClick={(e) => { e.stopPropagation(); void ackWithReason(a.def.id); }}
              style={{ fontSize: corpoAnnotazione(corpo), padding: "1px 4px", background: "#1e293b", border: "1px solid #334155", borderRadius: 2, color: "#94a3b8", cursor: "pointer", flexShrink: 0 }}>
              ACK
            </button>
          )}
        </div>
        );
      })}
    </div>
  );
}

/** Pressione e rilascio di un comando a runtime, uguali per mouse, dito e
 *  penna. Il menu della pressione lunga non si apre: sul pannello è il gesto
 *  stesso del momentaneo. */
function gestiPressione(premi: () => void, rilascia: () => void) {
  // Il rilascio una volta sola: col dito `pointerleave` arriva anche dopo
  // `pointerup`. Lo stato sta sull'elemento, perché fra pressione e rilascio
  // il componente si ridisegna (il valore del tag cambia).
  const lascia = (e: React.PointerEvent<SVGElement>) => {
    const el = e.currentTarget;
    if (el.dataset.premuto !== "1") return;
    delete el.dataset.premuto;
    rilascia();
  };
  return {
    onPointerDown: (e: React.PointerEvent<SVGElement>) => { e.currentTarget.dataset.premuto = "1"; premi(); },
    onPointerUp: lascia,
    onPointerLeave: lascia,
    onPointerCancel: lascia,
    onContextMenu: (e: React.MouseEvent) => e.preventDefault(),
  };
}

/** Lo svg di un simbolo custom sanificato e diviso, uno per simbolo (piano
 *  «viewer leggero», passo 5e): `sanitizeSvg` passa tutto il markup, e lo
 *  faceva a ogni disegno del simbolo. Il simbolo dello store non si modifica,
 *  si sostituisce; il testo si confronta lo stesso. */
const svgPronti = new WeakMap<CustomSymbol, { svg: string; pronto: { viewBox: string; inner: string } }>();
function svgPronto(sim: CustomSymbol, svg: string): { viewBox: string; inner: string } {
  const c = svgPronti.get(sim);
  if (c && c.svg === svg) return c.pronto;
  const pronto = parseSvg(sanitizeSvg(svg));
  svgPronti.set(sim, { svg, pronto });
  return pronto;
}

// I parametri dei faceplate vivono in `parametriFaceplate.ts` dal 09-11-2026:
// li usa anche la raccolta dei tag, che importandoli da qui passava dal canvas
// e dallo store. Si riesportano per chi li importa da qui.
export { effectiveFaceplateParams, figliDelFaceplate, substituteFaceplateParams };

// Pure, e vivono in `faceplate/definizione.ts` dal 29-10-2026: lo store le
// usa, e importarle da qui faceva un giro store → canvas → store.
export { faceplateDefBBox, normalizeFaceplateParams };

/** F6.3 — popup faceplate: rende i figli della definizione (parametri
 *  sostituiti, default inclusi) in una modale interattiva sopra la pagina.
 *  Un popup alla volta; Esc o click fuori chiudono. */
function FaceplatePopup({ faceplateId, params, faceplates, objects, tagValues, customSymbols, onWriteTag, onScript, onNavigate, onClose, nonAggiornato }: {
  faceplateId: string;
  params: Record<string, string>;
  faceplates: FaceplateDef[];
  objects: SynopticObject[];
  tagValues: Record<string, TagState>;
  customSymbols: CustomSymbol[];
  onWriteTag?: (tag: string, value: string | number | boolean) => void;
  onScript?: (fn: string, args: Record<string, string | number | boolean>) => void;
  onNavigate?: (page: string) => void;
  onClose: () => void;
  /** I dati in ritardo: i figli del popup sono a schermo come quelli della pagina. */
  nonAggiornato?: boolean;
}) {
  useEffect(() => {
    const handler = (e: KeyboardEvent) => { if (e.key === "Escape") onClose(); };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [onClose]);

  const defn = faceplates.find((f) => f.id === faceplateId);
  // Gli stessi figli della raccolta dei tag: i parametri del bottone coi
  // default della definizione; un popup non ha override. Una volta per
  // definizione e parametri (rilievo della revisione del 09-11-2026): il
  // popup sta nel ciclo della radice, che si ridisegna a ogni messaggio, e
  // figli rifatti a ogni giro sono oggetti nuovi che il memo ridisegna tutti.
  const figli = useMemo(() => (defn ? figliDelFaceplate({ faceplate_params: params }, defn) : []), [defn, params]);
  if (!defn) return null;
  const box = faceplateDefBBox(defn);
  const PAD = 16;

  return (
    <div
      style={{ position: "fixed", inset: 0, zIndex: 9500, background: "rgba(0,0,0,0.65)",
               display: "flex", alignItems: "center", justifyContent: "center" }}
      onClick={(e) => { if (e.target === e.currentTarget) onClose(); }}
    >
      <div style={{ background: "var(--brand-bg, #0f172a)", border: "1px solid var(--brand-surface-2, #334155)",
                    borderRadius: 10, padding: PAD, maxWidth: "92vw", maxHeight: "88vh", overflow: "auto" }}>
        <div style={{ display: "flex", alignItems: "center", marginBottom: 8 }}>
          <span style={{ fontSize: 13, fontWeight: 700, color: "var(--brand-text-muted, #94a3b8)" }}>{defn.label}</span>
          <div style={{ flex: 1 }} />
          <button onClick={onClose}
            style={{ background: "transparent", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4,
                     color: "var(--brand-text-muted, #94a3b8)", cursor: "pointer", padding: "1px 8px", fontSize: 13 }}>✕</button>
        </div>
        <svg width={box.w} height={box.h} style={{ display: "block", ...(nonAggiornato ? STILE_NON_AGGIORNATO : undefined) }}>
          {figli.map((child, i) => (
            <SvgObject
              key={child.id ?? i}
              obj={child}
              objects={objects}
              tagValues={tagValues}
              selected={false}
              isEditMode={false}
              customSymbols={customSymbols}
              faceplates={faceplates}
              onWriteTag={onWriteTag}
              onScript={onScript}
              onNavigate={onNavigate}
            />
          ))}
        </svg>
      </div>
    </div>
  );
}

/** Opacità e luminosità di **ogni** oggetto (26-09-2026), sui valori già
 *  risolti dai legami: un tag che oscilla (una waveform) le fa variare. Prima
 *  l'opacità la applicavano solo i 14 tipi che passano da `applyTransform`, e la
 *  luminosità non esisteva. Il `<g>` esterno di chi disegna la pagina resta
 *  libero per le animazioni di lampeggio: le due cose si moltiplicano.
 *
 *  È `memo` (piano «viewer leggero», passo 5c): un oggetto si ridisegna solo
 *  quando cambia un tag che legge, vedi `stesseDipendenze`. Prima ogni
 *  messaggio dei tag ridisegnava tutta la pagina. */
/** The period of the pipe flow, in ms: one dash pattern (20 px) in 10 steps. */
const FLOW_PERIOD_MS = 800;

/** The phase of a flow that is already on the page, in ms within a period,
 *  or null when there is none. It comes from that animation and not from the
 *  clock of the page: a pause under the expanded trend moves the flows away
 *  from the clock (test of the dev.47 on the TC620, 12-12-2026). */
function flowPhaseOnPage(except: Element): number | null {
  for (const other of document.querySelectorAll<SVGPathElement>("path[data-flow-way]")) {
    if (other === except) continue;
    const timing = other.getAnimations?.()[0]?.effect?.getComputedTiming();
    if (timing?.localTime == null) continue;
    const active = Number(timing.localTime) - Number(timing.delay ?? 0);
    return ((active % FLOW_PERIOD_MS) + FLOW_PERIOD_MS) % FLOW_PERIOD_MS;
  }
  return null;
}

/** Puts the steps of a flow in phase with the flows already on the page, or
 *  with the clock of the page when there is none (plan 2026-12-12): a pipe
 *  that starts to flow, or changes way, later than the others steps in the
 *  same frames as them, so the page is repainted once a step and not once a
 *  step for each pipe. The delay is set once a way. */
function syncFlowPhase(el: SVGPathElement | null, reverse: boolean) {
  if (!el) return;
  const way = reverse ? "rev" : "fwd";
  if (el.dataset.flowWay === way) return;
  el.dataset.flowWay = way;
  const phase = flowPhaseOnPage(el)
    ?? Number(document.timeline?.currentTime ?? performance.now()) % FLOW_PERIOD_MS;
  el.style.animationDelay = `${-phase}ms`;
}

export const SvgObject = memo(function SvgObject(p: ObjProps) {
  return p.obj.type === "pipe" ? <TuboVivo {...p} /> : <SvgObjectBase {...p} />;
}, stesseDipendenze);

/** Tutte le prop di `SvgObject`, una riga per prop: il tipo obbliga a tenere
 *  l'elenco uguale a `ObjProps`, una prop nuova senza la sua riga non compila.
 *  Il confronto del memo le scorre da qui, senza allocare due `Object.keys`
 *  per oggetto a ogni messaggio: nel profilo con 300 oggetti era la funzione
 *  JS più pesante (rilievo della revisione del 09-11-2026). */
const PROP_DI_OBJ: Record<keyof ObjProps, true> = {
  obj: true, qualityDotOutside: true, objects: true, surfaceDark: true, tagValues: true, selected: true, selectedCount: true, isEditMode: true,
  customSymbols: true, faceplates: true, selectedCell: true, selectedCellChild: true, selectedCellRange: true,
  selectedSubCell: true, onSelect: true, onStartDrag: true, onWriteTag: true, onScript: true, onNavigate: true,
  onSelectCell: true, onSelectCellChild: true, onSelectCellRange: true, onSelectSubCell: true, onExpandTrend: true,
};
/** Le prop confrontate per riferimento: tutte tranne le due che il memo guarda dentro. */
const PROP_PER_RIFERIMENTO = (Object.keys(PROP_DI_OBJ) as (keyof ObjProps)[])
  .filter((k) => k !== "tagValues" && k !== "objects");

/** Il confronto del memo di `SvgObject`. Tutte le prop per riferimento, tranne
 *  due:
 *  - `tagValues`: contano solo i tag di `dipendenzeOggetto`, la stessa fonte
 *    del filtro di pagina. Valore (`Object.is`) e qualità; il tempo solo se
 *    l'oggetto lo mostra (`conTempo`, la colonna «time» di una tabella),
 *    perché il bus ritrasmette anche i valori uguali col tempo nuovo. Lo stale
 *    non ha bisogno del tempo qui: la ⌛ la mette l'involucro, sotto. Con
 *    `tutti` (un legame sceglie il tag) si ridisegna sempre;
 *  - `objects`: conta solo per chi li legge (`usaOggetti`): un tubo agganciato,
 *    anche dentro una griglia o un faceplate. Prima contava per tipo, e in
 *    edit ogni griglia e ogni faceplate si ridisegnavano a ogni passo di
 *    trascinamento, figli compresi, anche senza tubi.
 *  L'involucro di pagina (visibilità, lampeggio, stale, Bad, moto, bordo
 *  d'allarme, dati in ritardo) sta nel ciclo della radice, che ha ancora la
 *  mappa intera: il memo non lo tocca. Dove serve il valore al momento del
 *  gesto (incremento, toggle) il bersaglio è fra le dipendenze, quindi la
 *  mappa che l'oggetto ha è giusta per lui. */
function stesseDipendenze(prima: ObjProps, dopo: ObjProps): boolean {
  for (const k of PROP_PER_RIFERIMENTO) {
    if (!Object.is(prima[k], dopo[k])) return false;
  }
  const dip = dipendenzeOggetto(dopo.obj, dopo.faceplates, dopo.objects);
  if (prima.objects !== dopo.objects && dip.usaOggetti) return false;
  if (prima.tagValues === dopo.tagValues) return true;
  if (dip.tutti) return false;
  for (const id of dip.ids) {
    const a = prima.tagValues[id];
    const b = dopo.tagValues[id];
    if (a === b) continue;
    if (!a || !b) return false;
    if (!Object.is(a.value, b.value) || a.quality !== b.quality) return false;
    if (dip.conTempo && a.timestamp_ms !== b.timestamp_ms) return false;
  }
  return true;
}

/** Un tubo si ridisegna quando arriva il manifesto della libreria: le bocche
 *  dei simboli a cui è agganciato stanno lì (15-10-2026). Solo i tubi si
 *  iscrivono, così gli altri oggetti non si ridisegnano a ogni SVG caricato. */
function TuboVivo(p: ObjProps) {
  useManifestoLib();
  // Fase 3 (26-10-2026): se un capo è agganciato a un oggetto che si muove su
  // un percorso, il tubo si ridisegna a ogni fotogramma finché quello scivola.
  // Solo i tubi agganciati a qualcosa in moto: gli altri non pagano niente.
  useSegueIlMoto(ancoreInMoto(p.obj, p.objects), p.tagValues);
  return <SvgObjectBase {...p} />;
}

function SvgObjectBase(p: ObjProps) {
  const r = resolveObject(p.obj, p.tagValues);
  const opacita = typeof r.opacity === "number" && Number.isFinite(r.opacity) ? Math.max(0, Math.min(1, r.opacity)) : 1;
  const luce = parametriLuminosita(luminositaValida(r.brightness));
  const corpo = <SvgObjectCorpo {...p} />;
  // Con l'opacità o la luminosità legate a un tag, il `<g>` resta sempre: se
  // comparisse e sparisse a ogni passaggio per 1, React rifarebbe il corpo da
  // capo, e una foto a tutta pagina si ridisegna da zero. Sul WP630 era un lampo
  // a ogni giro dello slider del lago, da giorno a notte (collaudo della 2.25.1).
  const legata = p.obj.bindings?.opacity !== undefined || p.obj.bindings?.brightness !== undefined;
  if (opacita >= 1 && !luce && !transitionStyle(r) && !legata) return corpo;
  const idFiltro = luce ? `sws-luce-${r.id}` : undefined;
  // L'opacità legata a un tag cambia a ogni scrittura: con uno strato suo il
  // browser la cambia componendo, senza ridisegnare il corpo. Sul WP630 una
  // foto a tutta pagina ridisegnata a ogni passo dello slider andava a scatti.
  const strato = p.obj.bindings?.opacity !== undefined ? { willChange: "opacity" } : undefined;
  return (
    <g opacity={opacita < 1 ? opacita : undefined} filter={idFiltro ? `url(#${idFiltro})` : undefined}
      style={strato || transitionStyle(r) ? { ...transitionStyle(r), ...strato } : undefined}>
      {luce && (
        <defs>
          <filter id={idFiltro} colorInterpolationFilters="sRGB">
            <feComponentTransfer>
              <feFuncR type="linear" slope={luce.slope} intercept={luce.intercept} />
              <feFuncG type="linear" slope={luce.slope} intercept={luce.intercept} />
              <feFuncB type="linear" slope={luce.slope} intercept={luce.intercept} />
            </feComponentTransfer>
          </filter>
        </defs>
      )}
      {corpo}
    </g>
  );
}

function SvgObjectCorpo(p: ObjProps) {
  const { qualityDotOutside, objects, tagValues, selected, selectedCount = 0, isEditMode, customSymbols, faceplates = NESSUN_FACEPLATE, selectedCell, selectedCellChild, selectedCellRange, onSelect, onStartDrag, onWriteTag, onScript, onNavigate, onSelectCell, onSelectCellChild, onSelectCellRange, onExpandTrend } = p;
  const { t } = useTranslation();
  // Toggle "Anteprima effetti" (rotazioni simboli, flusso pipe) anche in edit.
  const fxPreview = useAppStore((s) => s.previewEffects);
  // F1.2: default ereditati dal TagDef (unità/range/limiti), poi binding.
  const projectTags = useAppStore((s) => s.project?.tags);
  const resolved = resolveObject(p.obj, tagValues);
  // La localizzazione dei token `{{chiave}}` sta QUI, nell'imbuto da cui
  // passano *tutti* gli oggetti — compresi i figli di una `grid` e quelli di un
  // `faceplate`, che nascono dentro questo componente e che fino al 15-09-2026
  // restavano grezzi sul web mentre il pannello LVGL li traduceva. Vedi
  // `@/i18n/linguaContenuti`.
  //
  // E sta **dopo** `applyTagDefaults`, non prima: l'unità ereditata dal `TagDef`
  // viene innestata qui, quindi localizzare per prima cosa non l'avrebbe mai
  // vista. Era il secondo modo in cui un token poteva non risolversi.
  const projectTypes = useAppStore((s) => s.project?.types);
  const projectFunctions = useAppStore((s) => s.project?.functions);
  // Il lucchetto sui figli di un faceplate (R7, 04-11-2026): il gruppo della
  // pagina non li vede, sono disegnati qui dentro.
  const ruoloVista = useAppStore((s) => s.authRole);
  // Letture che prima si aggiornavano solo perché a ogni messaggio si
  // ridisegnava tutta la pagina (piano «viewer leggero», passo 5d): lo stile
  // dei simboli del progetto, che tubi e `coloreEffettivo` leggono fuori da
  // React, e la lingua scelta per i bottoni della lingua. Col memo l'oggetto se
  // ne accorge da solo.
  const stile = useStileProgetto();
  const linguaScelta = useAppStore((s) => s.projectLang);
  const lingueProgetto = useAppStore((s) => s.project?.languages);
  const descrizioni = projectTags ? descrizioniDeiTag(projectTags, projectTypes) : undefined;
  // The object style of the project fills the fields that the object leaves
  // absent, then the default of today (`styleAndDefaults`). A viewer receives them already filled by the
  // server; the editor resolves here, so that edit mode draws the same.
  const projectObjectStyle = useAppStore((s) => s.project?.object_style?.name);
  const objectStyleName = useContext(ObjectStyleOverride) ?? projectObjectStyle;
  // A clock on a band takes the tone of the band (`tone_from_surface`).
  const pageTone = useContext(DarkPage);
  const darkPageTone = p.surfaceDark ?? pageTone;
  const styled = styleAndDefaults(resolved, objectStyleName, darkPageTone);
  const conDefault = applyTagDefaults(styled, styled.tag ? descrizioni?.get(styled.tag) : undefined);
  const lingua = useLinguaContenuti();
  // Read so that `{{user.*}}` redraws when who is signed in changes
  // (`auth/profiloUtente.ts` sets the resolver from the same store).
  useAppStore((s) => s.authProfilo);
  useAppStore((s) => s.authUser);
  const obj = localizeObject(conDefault, lingua.lang, lingua.table);
  // Le tracce di un trend, lo stesso riferimento finché non cambiano (passo
  // 5e): `TrendCanvas` rifà tutto il disegno quando cambiano `seriesLabels` o
  // `seriesStyles`, e prima erano array nuovi a ogni render. Si confrontano
  // per contenuto: un'etichetta tradotta rifà l'array anche se è uguale.
  const tracceTrend = obj.type === "trend" ? tracesWithTagFormats(trendTraces(obj).filter((tr) => tr.tag), descrizioni) : undefined;
  const chiaveTracce = tracceTrend ? JSON.stringify(tracceTrend) : "";
  const serieTrend = useMemo(() => ({
    tags: (tracceTrend ?? []).map((tr) => tr.tag),
    etichette: (tracceTrend ?? []).map((tr) => tr.label ?? tr.tag),
    stili: tracceTrend ?? [],
    // The unit and the decimals of each tag, for the readings (phase T3).
    unita: (tracceTrend ?? []).map((tr) => tr.unit),
    decimali: (tracceTrend ?? []).map((tr) => tr.decimals),
  }), [chiaveTracce]);
  // The live quality of each trace (test of the rc.29, 23-11-2026: a Bad tag
  // drew as a valid flat line). Same reference until a quality changes, so a
  // value change alone doesn't redraw the canvas.
  const traceQualityKey = tracceTrend ? serieTrend.tags.map((tag) => tagValues[tag]?.quality ?? "").join("|") : "";
  const traceLiveQualities = useMemo(
    () => (traceQualityKey ? traceQualityKey.split("|").map((q) => (q || undefined) as TagState["quality"] | undefined) : undefined),
    [traceQualityKey],
  );
  // Draft text for the "setpoint" object type (T-46+ widget audit): null while
  // showing the live tag value, a string while the operator is typing a new
  // one — write only fires on explicit confirm (Enter/button), never on every
  // keystroke. Declared unconditionally (rules of hooks): this component
  // instance is keyed by obj.id, so the state stays with its object.
  const [setpointDraft, setSetpointDraft] = useState<string | null>(null);
  // F3.4: tastierino numerico touch del setpoint. Hook incondizionato.
  const [keypadOpen, setKeypadOpen] = useState(false);

  // F3.2/F3.3: ogni scrittura originata da questo oggetto passa da qui —
  // conferma configurabile, e per i comandi critici re-auth (password della
  // sessione) + motivo obbligatorio, entrambi registrati nell'audit.
  //
  // Dal 05-11-2026 (F3 della Finestra di avviso) le domande passano dalla
  // finestra in pagina e non dai pop-up del browser, quindi rispondono con una
  // Promise. **Senza domande la scrittura parte subito e l'esito è un `true`
  // nudo**, nello stesso giro: lo slider ci conta per non far tornare indietro
  // il cursore per un fotogramma (il lampo che il maintainer aveva visto sul
  // lago). Con una domanda, l'esito è la Promise della risposta.
  /** Vero se la scrittura è partita: falso se l'operatore l'ha annullata (o la
   *  password era sbagliata), così chi la chiama non la dà per fatta. */
  const guardedWrite = (
    tagId: string | undefined,
    value: ValoreScritto | (() => ValoreScritto),
    opzioni?: OpzioniScrittura,
  ): EsitoScrittura => {
    if (!tagId) return false;
    return guardedWrites([[tagId, value]], opzioni);
  };
  // L'ultimo valore dei tag, per chi lo legge dopo una domanda: il toggle si
  // ricalcola alla conferma, non al clic (F3, decisione 3).
  const valoriVivi = useRef(tagValues);
  valoriVivi.current = tagValues;
  const etichette = { si: testoSistema("conferma", lingua.lang), no: testoSistema("annulla", lingua.lang) };

  /** Più scritture con un gesto solo (le assegnazioni di un bottone): una
   *  conferma, una verifica della password e un motivo per tutte. Un valore
   *  può essere una funzione: la si chiama al momento di scrivere. */
  const guardedWrites = (
    scritture: [string, ValoreScritto | (() => ValoreScritto)][],
    opzioni?: OpzioniScrittura,
  ): EsitoScrittura => {
    const valide = scritture.filter(([id]) => !!id);
    if (!valide.length || isEditMode) return false;
    const valore = (v: ValoreScritto | (() => ValoreScritto)) => (typeof v === "function" ? v() : v);
    const scrivi = () => {
      // Una scrittura rifiutata non ferma le altre: ognuna va per conto suo.
      for (const [id, v] of valide) onWriteTag?.(id, valore(v));
    };
    if (opzioni?.diretta) { scrivi(); return true; }
    const chiediConferma = !!obj.require_confirm && !opzioni?.senzaConferma;
    if (!chiediConferma && !obj.critical) { scrivi(); return true; }

    return (async () => {
      // Il valore che la domanda mostra. Uno calcolato al momento (il toggle)
      // che alla risposta è cambiato vuol dire che il tag è già arrivato dove
      // chi ha confermato voleva: non si scrive l'opposto di quello che ha
      // letto nella finestra (dalla revisione di F3).
      const mostrati = valide.map(([, v]) => valore(v));
      const daScrivereOra = () => valide
        .map(([id, v], i) => [id, valore(v), mostrati[i]] as const)
        .filter(([, ora, prima]) => ora === prima)
        .map(([id, ora]) => [id, ora] as [string, ValoreScritto]);
      if (chiediConferma) {
        const descrizione = valide.length === 1
          ? String(mostrati[0])
          : valide.map(([id], i) => `${id} = ${String(mostrati[i])}`).join(", ");
        const base = t("viewer.confirmWrite", { value: descrizione });
        const testo = obj.confirm_message?.trim() ? `${obj.confirm_message}\n\n${base}` : base;
        if (!(await conferma({ testo, ...etichette }))) return false;
      }
      if (!obj.critical) {
        for (const [id, v] of daScrivereOra()) onWriteTag?.(id, v);
        return true;
      }
      // Il sentinella `"no-auth"` vuol dire due cose: un pannello senza utenti
      // (whoami risponde l'admin sintetico, con un nome) oppure **nessuno ha
      // fatto l'accesso** su un pannello che gli utenti li ha (nome vuoto). Nel
      // secondo caso la scrittura partiva senza credenziali e tornava «403
      // forbidden» (collaudo del 07-11-2026 sul TC620): si dice cosa manca.
      const sessione = useAppStore.getState();
      if (sessione.authToken === "no-auth" && !sessione.authUser) {
        void avviso({ testo: t("viewer.serveAccesso"), livello: "errore" });
        return false;
      }
      // In no-auth mode non esistono password: il flusso salta la verifica
      // (il server risponderebbe comunque 204) ma il motivo resta richiesto.
      if (sessione.authToken !== "no-auth") {
        const pw = await chiedi({ testo: t("viewer.reauthPrompt"), password: true, ok: etichette.si, no: etichette.no });
        if (pw === null) return false;
        try {
          await api.verifyPassword(pw);
        } catch {
          void avviso({ testo: t("viewer.reauthFailed"), livello: "errore" });
          return false;
        }
      }
      let motivo: string | undefined;
      if (obj.require_reason) {
        const r = await chiedi({
          testo: t("viewer.reasonPrompt"), ok: etichette.si, no: etichette.no,
          valida: (v) => (v.trim() ? null : t("viewer.reasonRequired")),
        });
        if (r === null) return false;
        motivo = r.trim();
      }
      // Sempre via HTTP: il motivo viaggia nel body e finisce nell'audit. Si
      // aspetta che le scritture siano arrivate: chi scrive dopo (il rilascio
      // di un impulso) deve arrivare dopo.
      const viaHttp = (righe: [string, ValoreScritto][]) => Promise.all(righe.map(([id, v]) =>
        api.writeTag(id, v, motivo).then(() => true, (e: unknown) => {
          void avviso({
            testo: t("viewer.writeFailedDetail", { tag: id, message: e instanceof Error ? e.message : String(e) }),
            livello: "errore",
          });
          return false;
        })));
      const daScrivere = daScrivereOra();
      const scritte = await viaHttp(daScrivere);
      // L'impulso di un momentaneo critico: il valore di rilascio, dopo il
      // tempo che serve a un PLC per vederlo, con lo stesso motivo.
      const impulso = opzioni?.impulso;
      if (impulso !== undefined && scritte.every(Boolean)) {
        await new Promise((fatto) => setTimeout(fatto, DURATA_IMPULSO_MS));
        await viaHttp(daScrivere.map(([id]) => [id, impulso]));
      }
      return true;
    })();
  };

  /** Il comando di un bottone, o di un simbolo che comanda (14-10-2026):
   *  le assegnazioni se ci sono, altrimenti `button_mode` sulla variabile
   *  `bersaglio` — `tag` per il bottone, `command_tag` per il simbolo.
   *  Il momentaneo scrive su pressione e rilascio, non qui. Stessa regola del
   *  pannello (`comando_del_bottone` in lvgl_render.rs). */
  const comando = (bersaglio: string | undefined) => {
    const mode = obj.button_mode ?? "write";
    const doCommand = () => {
      // Le assegnazioni (11-10-2026): se ci sono, il clic fa quelle.
      if (obj.assegnazioni?.length) {
        guardedWrites(obj.assegnazioni.map((a) => [a.tag, a.valore] as [string, string | number | boolean]));
        return;
      }
      if (!bersaglio) return;
      const cur = tagValues[bersaglio]?.value;
      switch (mode) {
        case "write":     guardedWrite(bersaglio, obj.write_value ?? true); break;
        case "toggle": {
          // Il valore si calcola quando si scrive, non al clic: con una
          // conferma in mezzo il tag può essere cambiato (F3, decisione 3).
          const inverso = () => {
            const c = valoriVivi.current[bersaglio]?.value;
            // `ON`/`OFF` (le luci di Zigbee2MQTT): la stringa opposta, nella
            // stessa grafia. Prima «OFF» era un testo non vuoto, cioè acceso, e
            // si scriveva `false` (12-11-2026). Gemello di `scritture_al_clic`.
            if (typeof c === "string" && /^(on|off)$/i.test(c.trim())) {
              const t = c.trim();
              const off = t.toLowerCase() === "off";
              const opposto = off ? "on" : "off";
              return t === t.toUpperCase() ? opposto.toUpperCase() : opposto;
            }
            return !(typeof c === "boolean" ? c : typeof c === "number" ? c !== 0 : String(c ?? "").length > 0);
          };
          guardedWrite(bersaglio, inverso); break;
        }
        case "set":       guardedWrite(bersaglio, obj.write_value ?? true); break;
        case "reset":     guardedWrite(bersaglio, obj.release_value ?? false); break;
        case "increment":
        case "decrement": {
          const base = typeof cur === "number" ? cur : Number(cur) || 0;
          const step = obj.step ?? 1;
          let next = mode === "increment" ? base + step : base - step;
          if (obj.min !== undefined) next = Math.max(next, obj.min);
          if (obj.max !== undefined) next = Math.min(next, obj.max);
          guardedWrite(bersaglio, next); break;
        }
        case "momentary": break; // gestito su press/release
      }
    };
    const momentaneo = mode === "momentary" && !obj.assegnazioni?.length && !!bersaglio;
    // Il momentaneo non chiede conferma, come sul pannello LVGL (F3, decisione
    // 1): una finestra fra pressione e rilascio renderebbe il comando
    // impossibile da tenere premuto. Un momentaneo **critico** chiede la
    // password alla pressione e poi dà un impulso — pressione e rilascio
    // insieme, a `DURATA_IMPULSO_MS` l'uno dall'altro e con lo stesso motivo —
    // perché il dito, a password data, non è più sul bottone; il rilascio vero
    // allora non scrive niente. Prima restava scritto il valore
    // della pressione se si annullava la seconda password, quella del rilascio.
    const premi = () => {
      if (!momentaneo) return;
      guardedWrite(bersaglio, obj.write_value ?? true, obj.critical
        ? { senzaConferma: true, impulso: obj.release_value ?? false }
        : { senzaConferma: true });
    };
    return {
      mode,
      doCommand,
      premi,
      rilascia: () => { if (momentaneo && !obj.critical) guardedWrite(bersaglio, obj.release_value ?? false, { senzaConferma: true }); },
    };
  };

  const handleMouseDown = (e: React.MouseEvent<SVGElement>) => {
    if (obj.locked && isEditMode) return;
    e.stopPropagation();
    // Doppio clic su un membro di un gruppo: si entra nel gruppo, e il gesto
    // prende il solo oggetto. `detail` conta i clic ravvicinati: un secondo
    // gestore `onDoubleClick` arriverebbe dopo il mousedown, a trascinamento
    // del gruppo già partito.
    if (e.detail >= 2 && obj.group_id && !e.shiftKey) {
      onStartDrag?.(e, obj, true);
      return;
    }
    // Plain click on an object that's already part of a multi-selection:
    // don't collapse the selection down to just this object — preserve it
    // so the upcoming drag moves the whole group. Shift-click (toggle) and
    // clicking an object outside the current selection behave as before.
    const isPartOfMultiSelect = !e.shiftKey && selected && selectedCount > 1;
    if (!isPartOfMultiSelect) onSelect?.(obj.id, e.shiftKey);
    // Don't start a drag when the user is just shift-clicking to extend
    // a multi-selection; otherwise the position would jump on the very
    // first click in the additive flow.
    if (!e.shiftKey) onStartDrag?.(e, obj);
  };

  const editCursor = selected ? "grab" : "pointer";

  /** Selection bounding rect for edit mode: on the object's true edge (it
   *  was 3 px outside until 20-11-2026, and an object past the page border
   *  looked like the others), in place of the grey edit outline. */
  const selRect = (x: number, y: number, w: number, h: number) =>
    selected
      ? <rect x={x} y={y} width={w} height={h} data-selection-outline=""
          fill="none" stroke="#facc15" strokeWidth={1} strokeDasharray="4 2"
          style={{ pointerEvents: "none" }} />
      : null;

  /** Hit-rect trasparente del pattern WYSIWYG (regole UI dell'editor):
   *  il contenuto reale sta sotto `pointerEvents:"none"` e questo rettangolo
   *  porta selezione e trascinamento. Solo in edit — a runtime i click devono
   *  arrivare al contenuto (input, pulsanti, liste).
   *
   *  Va reso DOPO il contenuto: in SVG l'ordine di disegno è anche l'ordine di
   *  hit-testing, e senza di esso un oggetto non selezionato e senza sfondo non
   *  si può selezionare col mouse (selRect esiste solo da selezionato,
   *  bgLayer solo con bg_color/bg_image). */
  const hitRect = (x: number, y: number, w: number, h: number) =>
    isEditMode
      ? <rect x={x} y={y} width={w} height={h} fill="transparent"
          style={{ cursor: editCursor }}
          onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()} />
      : null;

  /** Recursively render the contents of a split cell area. Walks `cell.sub`
   *  (and any nested `entry.sub`) down to leaf entries, drawing the bg
   *  rect + image + child for leaves and recursing for sub-divided slots.
   *  `pathPrefix` is empty at the top-level call (cell.sub) and grows by
   *  one "a"/"b" each recursion level. */
  const renderSubArea = (
    sg: import("@/types").SubGrid,
    x: number, y: number, w: number, h: number,
    pathPrefix: ("a" | "b")[],
    cellRow: number, cellCol: number, gridObjId: string,
  ): React.ReactNode => {
    const ratio = Math.max(0.05, Math.min(0.95, sg.ratio ?? 0.5));
    let aX = x, aY = y, aW = w, aH = h;
    let bX = x, bY = y, bW = w, bH = h;
    if (sg.orientation === "rows") {
      aH = h * ratio;
      bX = x; bY = y + aH; bW = w; bH = h - aH;
    } else {
      aW = w * ratio;
      bX = x + aW; bY = y; bW = w - aW; bH = h;
    }
    const slots: { key: "a" | "b"; entry: import("@/types").SubCellEntry | undefined; x: number; y: number; w: number; h: number }[] = [
      { key: "a", entry: sg.a, x: aX, y: aY, w: aW, h: aH },
      { key: "b", entry: sg.b, x: bX, y: bY, w: bW, h: bH },
    ];
    return (
      <>
        {slots.map(({ key: slot, entry, x: sx, y: sy, w: sw, h: sh }) => {
          const slotPath = [...pathPrefix, slot];
          const sel = p.selectedSubCell;
          const isSlotSel = isEditMode
            && sel?.objectId === gridObjId
            && sel.row === cellRow
            && sel.col === cellCol
            && sel.path.length === slotPath.length
            && sel.path.every((s, i) => s === slotPath[i]);
          // If this slot is itself split, recurse — the sub-sub-cells will
          // catch their own clicks (and stop propagation), so this slot's
          // bg rect underneath them is only reached on the (currently
          // impossible) "click on a non-existent gap" path. The bg rect
          // still renders so a future "select parent slot" affordance can
          // be added without restructuring.
          if (entry?.sub) {
            return (
              <g key={`sub-${slotPath.join("")}`}>
                {renderSubArea(entry.sub, sx, sy, sw, sh, slotPath, cellRow, cellCol, gridObjId)}
              </g>
            );
          }
          return (
            <g key={`sub-${slotPath.join("")}`}>
              <rect
                x={sx} y={sy} width={sw} height={sh}
                fill={entry?.bg_color ?? "transparent"}
                stroke={entry?.border_color ?? "none"}
                strokeWidth={entry?.border_color ? 2 : 1}
                style={{ cursor: isEditMode ? "pointer" : "default" }}
                onMouseDown={(e) => {
                  if (!isEditMode) return;
                  e.stopPropagation();
                  // Select the grid object first so the right panel renders
                  // the object-properties branch (otherwise selectedObjectId
                  // would stay null and the panel would show page properties
                  // even while the sub-slot looks highlighted).
                  p.onSelect?.(gridObjId, false);
                  p.onSelectSubCell?.(gridObjId, cellRow, cellCol, slotPath);
                }}
                onClick={(e) => e.stopPropagation()}
              />
              {entry?.bg_image && (
                <ImmagineSvg href={entry.bg_image}
                  x={sx} y={sy} width={sw} height={sh}
                  preserveAspectRatio="xMidYMid slice"
                  style={{ pointerEvents: "none" }} />
              )}
              {entry?.child && (() => {
                const ch2 = entry.child!;
                const cw = ch2.width ?? 100;
                const chh = ch2.height ?? 50;
                const childX = sx + (sw - cw) / 2;
                const childY = sy + (sh - chh) / 2;
                const placed = ch2.type === "line"
                  ? { ...ch2, x: childX, y: childY,
                      x2: childX + ((ch2.x2 ?? ch2.x + 100) - ch2.x),
                      y2: childY + ((ch2.y2 ?? ch2.y) - ch2.y) }
                  : { ...ch2, x: childX, y: childY };
                return (
                  <>
                    {/* Child visual — non-interactive in edit mode; the
                        overlay rect below catches clicks for selection. */}
                    <g style={{ pointerEvents: isEditMode ? "none" : "auto" }}>
                      <SvgObject
                        obj={placed}
                        objects={objects}
                        tagValues={tagValues}
                        selected={false}
                        isEditMode={false}
                        customSymbols={customSymbols}
                        faceplates={faceplates}
                        onWriteTag={onWriteTag}
                        onScript={onScript}
                        onNavigate={onNavigate}
                      />
                    </g>
                    {/* Click target — selects the parent sub-slot so the
                        panel surfaces the child's ObjectProps (and stops the
                        click from re-selecting through the slot rect
                        underneath, which is the same selection anyway but
                        the explicit stopPropagation keeps event flow tidy). */}
                    {isEditMode && (
                      <rect
                        x={childX} y={childY} width={cw} height={chh}
                        fill="transparent"
                        style={{ cursor: "pointer" }}
                        onMouseDown={(e) => {
                          e.stopPropagation();
                          // Same reason as the sub-slot rect above: select
                          // the grid first so the panel routes to the
                          // object-properties branch, then nail down which
                          // sub-cell is being edited.
                          p.onSelect?.(gridObjId, false);
                          p.onSelectSubCell?.(gridObjId, cellRow, cellCol, slotPath);
                        }}
                        onClick={(e) => e.stopPropagation()}
                      />
                    )}
                    {/* Selection rect around the child — visible whenever
                        the slot holding it is selected, so the user can
                        confirm which object the panel is editing. */}
                    {isEditMode && isSlotSel && (
                      <rect
                        x={childX - 2} y={childY - 2}
                        width={cw + 4} height={chh + 4}
                        fill="none" stroke="#0d9488"
                        strokeWidth={1.5} strokeDasharray="4 2"
                        style={{ pointerEvents: "none" }}
                      />
                    )}
                  </>
                );
              })()}
              {isSlotSel && (
                <rect
                  x={sx + 1} y={sy + 1} width={sw - 2} height={sh - 2}
                  fill="none" stroke="#14b8a6"
                  strokeWidth={1.5} strokeDasharray="4 2"
                  style={{ pointerEvents: "none" }}
                />
              )}
            </g>
          );
        })}
        {/* Divider line — visual only. Drag interaction handled by a wider
            transparent corridor rendered at SvgCanvas top level. */}
        {isEditMode && (() => {
          const divX1 = sg.orientation === "rows" ? aX : bX;
          const divY1 = sg.orientation === "rows" ? bY : aY;
          const divX2 = sg.orientation === "rows" ? aX + aW : bX;
          const divY2 = sg.orientation === "rows" ? bY : aY + aH;
          return (
            <line x1={divX1} y1={divY1} x2={divX2} y2={divY2}
              stroke="#475569" strokeWidth={1} strokeDasharray="3 3"
              style={{ pointerEvents: "none" }} />
          );
        })()}
      </>
    );
  };

  // ── Universal background layer ───────────────────────────────────────────
  // Flat color first, then image on top — the same stacking CSS gives
  // background-color + background-image. Rendered inside each type's own
  // applyTransform so rotation/flip carry over; pointerEvents none so it
  // never steals clicks from the object's own hit handlers. Types opt in by
  // calling this inside their block (not every type has a meaningful box:
  // line and pipe, for instance, are pure strokes).
  const bgLayer = (x: number, y: number, w: number, h: number, rx = 0) =>
    (obj.bg_color || obj.bg_image) ? (
      <>
        {obj.bg_color && (
          <rect x={x} y={y} width={w} height={h} rx={rx} fill={obj.bg_color} style={{ pointerEvents: "none" }} />
        )}
        {obj.bg_image && (
          <ImmagineSvg href={obj.bg_image} x={x} y={y} width={w} height={h}
            preserveAspectRatio="xMidYMid slice" style={{ pointerEvents: "none" }}
            opacity={obj.bg_image_opacity !== undefined ? Math.min(100, Math.max(0, obj.bg_image_opacity)) / 100 : undefined} />
        )}
      </>
    ) : null;

  // ── RECT ────────────────────────────────────────────────────────────────────

  if (obj.type === "rect") {
    const w = obj.width ?? 100; const h = obj.height ?? 50;
    const tv = obj.tag ? tagValues[obj.tag] : undefined;
    // F7.6 — angoli arrotondati, tratteggio del bordo e riempimento sfumato.
    // La sfumatura riusa la convenzione della pipe "tube": i due estremi si
    // ricavano schiarendo/scurendo il colore base se non dichiarati.
    const baseFill = obj.fill ?? obj.bg_color ?? predefinito("rect", "fill")!;
    const gradId = `rect-grad-${obj.id}`;
    const gradDir = obj.fill_gradient;
    const lightC = obj.gradient_light_color ?? lightenHex(baseFill);
    const darkC  = obj.gradient_dark_color  ?? darkenHex(baseFill);
    return (
      <>
        {applyTransform(obj, w, h, <>
          {gradDir && (
            <defs>
              {gradDir === "radial" ? (
                <radialGradient id={gradId}>
                  <stop offset="0%" stopColor={lightC} />
                  <stop offset="100%" stopColor={darkC} />
                </radialGradient>
              ) : (
                <linearGradient id={gradId}
                  x1="0" y1="0" x2={gradDir === "horizontal" ? "1" : "0"} y2={gradDir === "horizontal" ? "0" : "1"}>
                  <stop offset="0%" stopColor={lightC} />
                  <stop offset="100%" stopColor={darkC} />
                </linearGradient>
              )}
            </defs>
          )}
          {/* F0.2: bg_color = fallback del fill (un bgLayer dietro un corpo
              opaco sarebbe invisibile — qui lo sfondo È il fill). */}
          <rect x={obj.x} y={obj.y} width={w} height={h}
            rx={obj.corner_radius || undefined}
            fill={gradDir ? `url(#${gradId})` : baseFill}
            stroke={selected ? "#facc15" : (obj.stroke ?? "none")}
            strokeWidth={selected ? 2 : (obj.stroke_width ?? 0)}
            strokeDasharray={obj.stroke_dasharray || undefined}
            style={{ cursor: editCursor, ...transitionStyle(obj) }}
            onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()} />
          {obj.bg_image && (
            <ImmagineSvg href={obj.bg_image} x={obj.x} y={obj.y} width={w} height={h}
              preserveAspectRatio="xMidYMid slice" style={{ pointerEvents: "none" }} />
          )}
        </>)}
        {!qualityDotOutside && tv && obj.quality_dot !== false && <QDot x={obj.x + w - 8} y={obj.y + 8} quality={tv.quality} goodColor={obj.quality_dot_good_color} badColor={obj.quality_dot_bad_color} uncertainColor={obj.quality_dot_uncertain_color} />}
      </>
    );
  }

  // ── ELLIPSE ─────────────────────────────────────────────────────────────────

  if (obj.type === "ellipse") {
    const w = obj.width ?? 100; const h = obj.height ?? 60;
    const tv = obj.tag ? tagValues[obj.tag] : undefined;
    return (
      <>
        {selRect(obj.x, obj.y, w, h)}
        {applyTransform(obj, w, h, <>
          {bgLayer(obj.x, obj.y, w, h, 4)}
          <ellipse cx={obj.x + w / 2} cy={obj.y + h / 2} rx={w / 2} ry={h / 2}
            fill={coloreEffettivo(obj, "fill")}
            stroke={obj.stroke ?? "none"} strokeWidth={obj.stroke_width ?? 0}
            style={{ cursor: editCursor, ...transitionStyle(obj) }}
            onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()} />
        </>)}
        {!qualityDotOutside && tv && obj.quality_dot !== false && <QDot x={obj.x + w - 8} y={obj.y + 8} quality={tv.quality} goodColor={obj.quality_dot_good_color} badColor={obj.quality_dot_bad_color} uncertainColor={obj.quality_dot_uncertain_color} />}
      </>
    );
  }

  // ── LINE ────────────────────────────────────────────────────────────────────

  if (obj.type === "line") {
    const x2 = obj.x2 ?? obj.x + 100; const y2 = obj.y2 ?? obj.y;
    return (
      <>
        <line x1={obj.x} y1={obj.y} x2={x2} y2={y2}
          stroke={coloreEffettivo(obj, "stroke")} strokeWidth={obj.stroke_width ?? 2 * (obj.px_unit ?? 1)}
          strokeDasharray={scaledDash(obj.stroke_dasharray || undefined, obj.px_unit ?? 1)}
          style={{ cursor: editCursor, ...transitionStyle(obj) }}
          onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()} />
        {selected && <>
          <circle cx={obj.x} cy={obj.y} r={4} fill="#facc15" style={{ pointerEvents: "none" }} />
          <circle cx={x2} cy={y2} r={4} fill="#facc15" style={{ pointerEvents: "none" }} />
        </>}
      </>
    );
  }

  // ── POLILINEA (26-09-2026) ──────────────────────────────────────────────────
  // I punti sono assoluti, come il tubo. Chiusa torna al primo punto e si può
  // riempire; aperta è solo tratto. Sotto il tratto visibile c'è una copia
  // larga e trasparente: una polilinea sottile altrimenti non si prende col mouse.

  if (obj.type === "polyline") {
    const punti = puntiMovimento(obj.points);
    if (punti.length < 2) return null;
    const pts = puntiSvg(punti);
    const Forma = obj.closed ? "polygon" : "polyline";
    const xs = punti.map((p) => p.x), ys = punti.map((p) => p.y);
    const bx = Math.min(...xs), by = Math.min(...ys);
    return (
      <>
        {selRect(bx, by, Math.max(...xs) - bx, Math.max(...ys) - by)}
        <Forma points={pts}
          fill={obj.closed ? coloreEffettivo(obj, "fill") : "none"}
          stroke={coloreEffettivo(obj, "stroke")} strokeWidth={obj.stroke_width ?? 2 * (obj.px_unit ?? 1)}
          strokeDasharray={scaledDash(obj.stroke_dasharray || undefined, obj.px_unit ?? 1)} strokeLinejoin="round" strokeLinecap="round"
          style={{ cursor: editCursor, ...transitionStyle(obj) }}
          onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()} />
        <Forma points={pts} fill="none" stroke="transparent" strokeWidth={Math.max(10, (obj.stroke_width ?? 2) + 6)}
          style={{ cursor: editCursor }}
          onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()} />
      </>
    );
  }

  // ── POLIGONO REGOLARE / STELLA (26-09-2026) ─────────────────────────────────
  // Vertici da `verticiPoligono` (gemella di `hmi-core::vertici_poligono`):
  // rotazione e specchio sono già nei vertici, quindi niente `applyTransform`.

  if (obj.type === "polygon") {
    const w = obj.width ?? 100; const h = obj.height ?? 100;
    return (
      <>
        {selRect(obj.x, obj.y, w, h)}
        <polygon points={puntiSvg(verticiPoligono(obj))}
          fill={coloreEffettivo(obj, "fill")}
          stroke={obj.stroke ?? "none"} strokeWidth={obj.stroke_width ?? 0}
          strokeDasharray={obj.stroke_dasharray || undefined} strokeLinejoin="round"
          style={{ cursor: editCursor, ...transitionStyle(obj) }}
          onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()} />
      </>
    );
  }

  // ── PIPE ────────────────────────────────────────────────────────────────────

  if (obj.type === "pipe") {
    // 15-10-2026: capi sulle bocche vere e percorso calcolato (`tubazioni.ts`).
    //
    // 22-10-2026: i capi si risolvono sui **binding** degli oggetti agganciati,
    // non sulla loro geometria scritta nel file. `objects` qui è la lista
    // grezza della pagina (`SvgCanvas.tsx` la passa così perché serve solo a
    // trovare le ancore), mentre ogni oggetto viene disegnato da `resolveObject`
    // alla posizione che dicono i suoi binding. Senza questa riga il tubo nasce
    // staccato dalla pompa già al primo fotogramma, prima che un tag cambi.
    // Il moto su percorso lo disegna il browser e non sta nel modello: lo si
    // chiede a lui (`scostamentoMoto`), e solo per gli oggetti che ce l'hanno.
    // Phase B4 point 4: a child of a faceplate instance is an anchor too.
    const anchors = withFaceplateChildren(objects, faceplates);
    const risolviAncora = (o: SynopticObject) => {
      const r = resolveObject(o, tagValues);
      const d = scostamentoMoto(o.id);
      return d ? { ...r, x: r.x + d.dx, y: r.y + d.dy } : r;
    };
    const pts = percorsoTubo(obj, anchors, risolviAncora);
    if (pts.length < 2) return null;
    const pipeStyle = obj.pipe_style ?? "flat";
    // One screen pixel in the units of the pipe: 1 on a page, 1/s in a
    // faceplate scaled by s (`trueStrokeChild`). Every pixel constant below
    // is multiplied by it, as LVGL draws them in true pixels.
    const k = obj.px_unit ?? 1;
    const sw = obj.stroke_width ?? 8 * k;
    const swPx = sw / k;
    const baseColor = coloreEffettivo(obj, "stroke");
    const routing = obj.routing ?? "straight";
    const pathD = buildPipeD(pts, routing);
    // Gli stili 2.5D (15-10-2026): corpo ed estremità dal disegno condiviso col
    // pannello (`stiliTubo.ts`); riempimento, flusso ed etichetta restano sotto.
    const stileNuovo = stileTubo(obj.pipe_style);
    const bocche = stileNuovo ? diametriCapi(obj, anchors, risolviAncora) : [undefined, undefined] as const;
    const dTubo = obj.stroke_width ?? bocche[0] ?? bocche[1] ?? 8 * k;
    const larghezzaNuova = stileNuovo ? larghezzaTubo(stileNuovo, dTubo, k) : 0;

    // State / alarm colour override
    const alarmTv = obj.alarm_tag ? tagValues[obj.alarm_tag] : undefined;
    const stateTv = obj.state_tag ? tagValues[obj.state_tag] : undefined;
    const pipeColor =
      (alarmTv && alarmTv.value) ? (obj.state_alarm_color ?? "#ef4444") :
      (stateTv && stateTv.value) ? (obj.state_on_color ?? baseColor) :
      (obj.state_tag ? (obj.state_off_color ?? baseColor) : baseColor);

    const rientroCapo = (id: string | undefined, porta: string | undefined): number => {
      if (!id || frazioneLungo(porta) === undefined) return 0;
      const ospite = anchors.find((x) => x.id === id);
      if (ospite?.type !== "pipe") return 0;
      // The anchors are the raw objects of the page: a host pipe without its
      // own `pipe_style` takes the one of the project object style, as the
      // server fills it for the viewers (S3 of the project object style).
      const hostStyle = ospite.pipe_style ?? (objectStyleValue(objectStyleName, "pipe", "pipe_style", darkPageTone) as SynopticObject["pipe_style"]);
      return rientroInnesto(hostStyle, ospite.stroke_width);
    };
    let svgNuovo = "";
    if (stileNuovo) {
      const prog = stile;
      const coloreStato =
        (alarmTv && alarmTv.value) ? (obj.state_alarm_color ?? "#ef4444") :
        obj.state_tag ? ((stateTv && stateTv.value) ? obj.state_on_color : obj.state_off_color) : undefined;
      svgNuovo = svgTubo({
        id: `tubo-${obj.id}`, punti: pts, stile: stileNuovo, d: dTubo,
        coloreStato, stroke: obj.stroke, materiali: prog?.materials ?? {},
        volume: Math.min(100, Math.max(0, prog?.volume ?? 100)) / 100,
        contorno: [prog?.outline_color ?? CONTORNO_DISEGNO, prog?.outline_width ?? 1],
        // Phase B4: an end on another pipe gets the junction piece of the style.
        estremita: [
          frazioneLungo(obj.from_port) !== undefined && obj.from_obj_id ? estremitaInnesto(stileNuovo, obj.start_marker) : obj.start_marker,
          frazioneLungo(obj.to_port) !== undefined && obj.to_obj_id ? estremitaInnesto(stileNuovo, obj.end_marker) : obj.end_marker,
        ],
        bocche: [bocche[0], bocche[1]],
        // An end on another pipe starts on its side, not on its axis.
        rientri: [rientroCapo(obj.from_obj_id, obj.from_port), rientroCapo(obj.to_obj_id, obj.to_port)],
        px: k,
      });
    }

    // Gradient
    const useGrad = obj.pipe_gradient ?? (pipeStyle === "tube");
    const gradId = `pipe-grad-${obj.id}`;
    // lightenHex/darkenHex need a hex. A pipe without `stroke` has the
    // automatic tone, a CSS variable: the shades take its hex for the tone of
    // the page, as on LVGL (before: `#NaNNaNNaN`, an invisible tube).
    const gradBase = pipeColor.startsWith("#") ? pipeColor : coloreEffettivo(obj, "stroke", darkPageTone ? "#000000" : "#ffffff");
    const lightC = obj.gradient_light_color ?? lightenHex(gradBase);
    const darkC  = obj.gradient_dark_color  ?? darkenHex(gradBase);
    // A straight horizontal or vertical pipe has a bounding box with no
    // height or no width: there a gradient in bounding-box units paints
    // nothing (SVG spec). Then the shades go across the pipe in user units.
    const gradYs = pts.map((p) => p.y), gradXs = pts.map((p) => p.x);
    const gradAxis =
      Math.max(...gradYs) - Math.min(...gradYs) < 0.5
        ? { gradientUnits: "userSpaceOnUse" as const, x1: 0, x2: 0, y1: gradYs[0] - sw / 2, y2: gradYs[0] + sw / 2 }
        : Math.max(...gradXs) - Math.min(...gradXs) < 0.5
          ? { gradientUnits: "userSpaceOnUse" as const, y1: 0, y2: 0, x1: gradXs[0] - sw / 2, x2: gradXs[0] + sw / 2 }
          : { x1: "0%", y1: "0%", x2: "0%", y2: "100%" };

    // Fill level
    const flTag = obj.fill_level_tag ? tagValues[obj.fill_level_tag] : undefined;
    const rawLevel = flTag
      ? frazioneLivello(Number(flTag.value), obj, descrizioni?.get(obj.fill_level_tag!))
      : (obj.fill_level ?? 0);
    const fillLevel = clamp(rawLevel, 0, 1);
    const fillColor = coloreEffettivo(obj, "fill_color");
    // Il riempimento è un tratteggio `1` su `pathLength=1`: l'offset decide
    // quale metà del periodo cade dentro il percorso.
    //
    // Il ramo `end-to-start` era `fillLevel`, e sbagliava in due modi insieme:
    // riempiva `1 - fillLevel` **dall'inizio** invece che dalla fine, e a
    // livello pieno non mostrava niente (offset 1 sposta tutta la parte
    // visibile fuori dal percorso). Con `fillLevel + 1` la porzione visibile
    // è `[1 - fillLevel, 1]`, cioè davvero la coda. Trovato scrivendo la
    // versione LVGL, il 2026-08-26.
    const fillOffset = (obj.fill_direction ?? "start-to-end") === "start-to-end"
      ? (1 - fillLevel) : (fillLevel + 1);

    // Stroke widths per style
    const outerSw = (swPx + 2) * k;
    const innerSw = Math.max(1, swPx - 2) * k;
    const wireSw  = Math.max(2, Math.round(swPx / 4)) * k;
    const bodySw  = pipeStyle === "wire" ? wireSw : sw;
    const fillSw  = pipeStyle === "wire" ? Math.max(k, wireSw - k) : innerSw;

    // Midpoint for label / quality dot
    const midPt = pts[Math.floor((pts.length - 1) / 2)];

    // The labels along the pipe (phase B3, 02-12-2026). Without a list, the
    // `label` of the pipe stays in the middle, as before.
    const etichette = pipeLabelsOf(obj).map((l) => ({
      l,
      place: labelPlace(pts, l.position, l.offset),
      text: pipeLabelText(l, l.tag ? tagValues[l.tag]?.value : undefined, descrizioni),
    }));

    // Marker size, in stroke widths at scale 1. The marker is drawn in user
    // space (`mUser` wide, its content scaled from `mSz`): with the default
    // `strokeWidth` units the size grew with `sw / k` twice in a scaled
    // faceplate (defect 1 of sws-validator, 02-12-2026).
    const mSz = Math.max(4, swPx * (obj.marker_size ?? 1));
    const mUser = mSz * sw;
    const mId = (s: string) => `pipe-m${s}-${obj.id}`;

    const dasharray = scaledDash(pipeStyle === "wire" ? (obj.stroke_dasharray ?? "6,3") : (obj.stroke_dasharray ?? undefined), k);

    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()}
         style={{ cursor: editCursor }}>
        <defs>
          {useGrad && (
            <linearGradient id={gradId} {...gradAxis}>
              <stop offset="0%"   stopColor={lightC} />
              <stop offset="50%"  stopColor={pipeColor} />
              <stop offset="100%" stopColor={darkC} />
            </linearGradient>
          )}
          {obj.start_marker && obj.start_marker !== "none" && (
            <marker id={mId("s")} markerWidth={mUser} markerHeight={mUser}
                    markerUnits="userSpaceOnUse" viewBox={`0 0 ${mSz} ${mSz}`}
                    refX={mSz / 2} refY={mSz / 2} orient="auto-start-reverse">
              {obj.start_marker === "arrow" && <path d={`M 0 0 L ${mSz} ${mSz/2} L 0 ${mSz} Z`} fill={pipeColor} />}
              {obj.start_marker === "dot"   && <circle cx={mSz/2} cy={mSz/2} r={mSz/2 - 0.5} fill={pipeColor} />}
              {obj.start_marker === "flange" && <rect x={0} y={0} width={mSz * 0.35} height={mSz} fill={pipeColor} />}
            </marker>
          )}
          {obj.end_marker && obj.end_marker !== "none" && (
            <marker id={mId("e")} markerWidth={mUser} markerHeight={mUser}
                    markerUnits="userSpaceOnUse" viewBox={`0 0 ${mSz} ${mSz}`}
                    refX={mSz / 2} refY={mSz / 2} orient="auto">
              {obj.end_marker === "arrow" && <path d={`M 0 0 L ${mSz} ${mSz/2} L 0 ${mSz} Z`} fill={pipeColor} />}
              {obj.end_marker === "dot"   && <circle cx={mSz/2} cy={mSz/2} r={mSz/2 - 0.5} fill={pipeColor} />}
              {obj.end_marker === "flange" && <rect x={0} y={0} width={mSz * 0.35} height={mSz} fill={pipeColor} />}
            </marker>
          )}
        </defs>

        {stileNuovo && <g style={{ pointerEvents: "none", ...transitionStyle(obj) }} dangerouslySetInnerHTML={htmlStabile(svgNuovo)} />}

        {/* Outer shadow for tube style */}
        {!stileNuovo && pipeStyle === "tube" && (
          <path d={pathD} fill="none" stroke={darkC} strokeWidth={outerSw}
            strokeLinecap="round" strokeLinejoin="round"
            style={{ pointerEvents: "none" }} />
        )}

        {/* Main pipe body */}
        {!stileNuovo && <path d={pathD} fill="none"
          stroke={useGrad ? `url(#${gradId})` : pipeColor}
          strokeWidth={bodySw}
          strokeLinecap="round" strokeLinejoin="round"
          strokeDasharray={dasharray}
          markerStart={obj.start_marker && obj.start_marker !== "none" ? `url(#${mId("s")})` : undefined}
          markerEnd={obj.end_marker && obj.end_marker !== "none" ? `url(#${mId("e")})` : undefined}
          style={{ ...transitionStyle(obj) }} />}

        {/* Inner highlight for tube style */}
        {!stileNuovo && pipeStyle === "tube" && (
          <path d={pathD} fill="none" stroke={lightC}
            strokeWidth={Math.max(1, Math.round(swPx * 0.22)) * k}
            strokeLinecap="round" strokeLinejoin="round"
            style={{ pointerEvents: "none", opacity: 0.55 }} />
        )}

        {/* Fill level overlay (stroke-dasharray trick with pathLength=1) */}
        {fillLevel > 0 && (
          <path d={pathD} fill="none"
            stroke={fillColor} strokeWidth={stileNuovo ? Math.max(k, larghezzaNuova * 0.55) : fillSw}
            strokeLinecap="round" strokeLinejoin="round"
            pathLength={1}
            strokeDasharray="1"
            strokeDashoffset={fillOffset}
            style={{ pointerEvents: "none", ...transitionStyle(obj) }} />
        )}

        {/* F6.10: flusso animato — tratteggio in movimento quando pipe_flow è
            attivo (e pipe_flow_tag, se impostato, è truthy); direzione dal
            SEGNO del valore del tag quando numerico (negativo = indietro). */}
        {(!isEditMode || fxPreview) && obj.pipe_flow && (() => {
          const ftv = obj.pipe_flow_tag ? tagValues[obj.pipe_flow_tag] : undefined;
          if (obj.pipe_flow_tag) {
            const v = ftv?.value;
            const on = typeof v === "boolean" ? v : typeof v === "number" ? v !== 0 : !!v;
            if (!on) return null;
          }
          const reverse = typeof ftv?.value === "number" && ftv.value < 0;
          return (
            <path d={pathD} fill="none"
              // Without `fill_color`, the default of the fill (S3 of the project
              // object style): the IDE wrote it into every pipe, and now drops it
              // when it equals the default, so absent must look the same.
              stroke={obj.fill_color ?? fillColor} strokeWidth={Math.max(2 * k, sw * 0.35)}
              strokeLinecap="round" strokeLinejoin="round"
              strokeDasharray={scaledDash("6 14", k)} opacity={0.9}
              data-anim="1"
              ref={(el) => syncFlowPhase(el, reverse)}
              // In 10 steps, not at every frame (plan 2026-12-12, the panel
              // slow on the charts): the dashes move about 12 times a second,
              // and the page is repainted at each step, not 60 times a second.
              style={{ pointerEvents: "none", animation: `${reverse ? "hmi-flow-rev" : "hmi-flow"} 0.8s steps(10, end) infinite`,
                ...(k !== 1 ? { ["--flow-px" as string]: k } : {}) }} />
          );
        })()}

        {/* Transparent wider hit area so it's easy to click */}
        <path d={pathD} fill="none" stroke="transparent"
          strokeWidth={Math.max(stileNuovo ? larghezzaNuova : bodySw, 14 * k)}
          strokeLinecap="round" strokeLinejoin="round" />

        {/* The labels — F0.2: colour and size of the pipe, or of the label. */}
        {etichette.map(({ l, place, text }, i) => text && (
          <text key={`lbl-${i}`} x={place.x} y={place.y}
            textAnchor={place.side === "right" ? "start" : "middle"}
            dominantBaseline={place.side === "right" ? "middle" : undefined}
            fill={pipeLabelColor(l, obj.color, darkPageTone)} fontSize={l.font_size ?? obj.font_size ?? 12}
            style={{ pointerEvents: "none" }}>
            {text}
          </text>
        ))}

        {/* Quality dot at midpoint */}
        {!qualityDotOutside && flTag && obj.quality_dot !== false && (
          <QDot x={midPt.x + 7} y={midPt.y - 7} quality={flTag.quality}
            goodColor={obj.quality_dot_good_color}
            badColor={obj.quality_dot_bad_color}
            uncertainColor={obj.quality_dot_uncertain_color} />
        )}
      </g>
    );
  }

  // ── DATA E ORA (piano cornici, 15-10-2026) ──────────────────────────────────

  if (obj.type === "clock") {
    const w = obj.width ?? 180; const h = obj.height ?? 36;
    const anchor = obj.text_anchor ?? "middle";
    const tx = anchor === "start" ? obj.x + PAD_OROLOGIO : anchor === "end" ? obj.x + w - PAD_OROLOGIO : obj.x + w / 2;
    return (
      <>
        {selRect(obj.x, obj.y, w, h)}
        {applyTransform(obj, w, h, <>
          {bgLayer(obj.x, obj.y, w, h, 3)}
          <text x={tx} y={obj.y + h / 2} textAnchor={anchor} dominantBaseline="central"
            fill={obj.color ?? clockTextColor(obj.bg_color, darkPageTone) ?? coloreEffettivo(obj, "color")} fontSize={obj.font_size ?? 16}
            fontFamily={cssFamiglia(obj.font_family)}
            fontWeight={(obj.font_weight ?? "normal") as React.SVGAttributes<SVGTextElement>["fontWeight"]}
            style={{ pointerEvents: "none" }}>
            <TestoOrologio formato={obj.clock_formato} secondi={!!obj.clock_secondi}
              modello={obj.clock_modello} lingua={lingua.lang} />
          </text>
          {hitRect(obj.x, obj.y, w, h)}
        </>)}
      </>
    );
  }

  // ── TEXT ────────────────────────────────────────────────────────────────────

  if (obj.type === "text") {
    const tv = obj.tag ? tagValues[obj.tag] : undefined;
    // Precedence: bound tag → format template (default "{value}");
    //             otherwise → static `text` field; otherwise → placeholder.
    // Il VALORE di un tag stringa può essere un token `{{chiave}}`: è la via
    // per cui uno script scrive uno stato leggibile in tutte le lingue —
    // `tr()` in `hmi-pyscript` restituisce apposta un riferimento e non una
    // traduzione, perché lo script non sa chi leggerà. Risolvere qui, dove si
    // disegna, è l'unico punto che la lingua la conosce.
    // Una stringa vuota vale come un valore che manca (decisione del
    // maintainer, 11-11-2026): si vede il `text` di ripiego, per esempio «—».
    // Senza un `text`, resta vuota: il nome del tag lì non dice niente.
    const vuoto = tv != null && (tv.value === "" || maiRicevuto(tv));
    const content = tv != null && !vuoto
      ? resolveMsg(formatValue(conEtichetta(descrizioni, obj.tag, tv.value), obj.format ?? "{value}"), lingua.lang, lingua.table)
      : vuoto ? (obj.text ?? "") : (obj.text ?? obj.tag ?? "Testo");
    const size      = obj.font_size ?? 14;
    const family    = cssFamiglia(obj.font_family);
    const weight    = obj.font_weight ?? "normal";
    const style     = obj.font_style ?? "normal";
    const anchor    = obj.text_anchor ?? "start";
    const staticColour = obj.color ?? obj.fill ?? coloreEffettivo(obj, "color");
    const colour    = (obj.text_color_by_threshold && tv && Number.isFinite(Number(tv.value)))
      ? (thresholdColor(Number(tv.value), obj.alarm_low, obj.warn_low, obj.warn_high, obj.alarm_high) ?? staticColour)
      : staticColour;
    // F7.4 — testo multiriga: con `text_wrap` il contenuto va a capo dentro
    // width/height dichiarati, con allineamento verticale. Serve un
    // foreignObject: SVG <text> non manda a capo da solo (bisognerebbe
    // spezzare a mano in <tspan> misurando i caratteri). Il ramo storico a una
    // riga resta il default per non spostare i testi dei progetti esistenti.
    if (obj.text_wrap) {
      const bw = obj.width ?? 160;
      const bh = obj.height ?? 60;
      const valign = obj.text_valign ?? "top";
      return (
        <>
          {selRect(obj.x, obj.y, bw, bh)}
          {applyTransform(obj, bw, bh, <>
            {bgLayer(obj.x, obj.y, bw, bh, 3)}
            <foreignObject x={obj.x} y={obj.y} width={bw} height={bh}
              style={{ pointerEvents: "none" }}>
              <div style={{
                width: "100%", height: "100%", boxSizing: "border-box",
                display: "flex",
                alignItems: valign === "middle" ? "center" : valign === "bottom" ? "flex-end" : "flex-start",
                justifyContent: anchor === "middle" ? "center" : anchor === "end" ? "flex-end" : "flex-start",
                color: colour, fontSize: size, fontFamily: family,
                fontWeight: weight as React.CSSProperties["fontWeight"], fontStyle: style,
                lineHeight: obj.line_height ?? 1.25,
                textAlign: anchor === "middle" ? "center" : anchor === "end" ? "right" : "left",
                // pre-wrap: rispetta gli a-capo scritti a mano E manda a capo
                // da solo; break-word evita che una parola lunga sfori il box.
                whiteSpace: "pre-wrap", wordBreak: "break-word", overflow: "hidden",
              }}>
                {content}
              </div>
            </foreignObject>
            {hitRect(obj.x, obj.y, bw, bh)}
            {/* A runtime il testo non è interattivo: basta il rettangolo
                trasparente per il click di selezione in editor. */}
          </>)}
          {/* Nell'angolo opposto al testo: un valore allineato a destra arriva
              fino al bordo, e nell'angolo in alto a destra il pallino gli
              copriva le ultime lettere (11-11-2026). */}
          {!qualityDotOutside && tv && obj.quality_dot !== false && <QDot x={anchor === "end" ? obj.x + 8 : obj.x + bw - 8} y={obj.y + 8} quality={tv.quality} goodColor={obj.quality_dot_good_color} badColor={obj.quality_dot_bad_color} uncertainColor={obj.quality_dot_uncertain_color} />}
        </>
      );
    }

    // Selection rect is a rough estimate — SVG text has no width attr without measuring.
    const approxW   = Math.max(40, content.length * size * 0.6);
    const dx        = anchor === "middle" ? -approxW / 2 : anchor === "end" ? -approxW : 0;
    return (
      <>
        {selRect(obj.x + dx - 2, obj.y - size + 2, approxW + 4, size + 6)}
        {applyTransform(obj, approxW, size, <>
          {bgLayer(obj.x + dx - 4, obj.y - size, approxW + 8, size + 8, 3)}
          <text
            x={obj.x}
            y={obj.y}
            fill={colour}
            fontSize={size}
            fontFamily={family}
            fontWeight={weight as any}
            fontStyle={style}
            textAnchor={anchor}
            style={{ cursor: editCursor, ...transitionStyle(obj) }}
            onMouseDown={handleMouseDown}
            onClick={(e) => e.stopPropagation()}
          >
            {content}
          </text>
        </>)}
        {!qualityDotOutside && tv && obj.quality_dot !== false && <QDot x={xPallinoTesto(obj.x, anchor, approxW)} y={obj.y - size / 2} quality={tv.quality} goodColor={obj.quality_dot_good_color} badColor={obj.quality_dot_bad_color} uncertainColor={obj.quality_dot_uncertain_color} />}
      </>
    );
  }

  // ── BUTTON ──────────────────────────────────────────────────────────────────

  if (obj.type === "button") {
    const w = obj.width ?? 120; const h = obj.height ?? 40;
    // F3.5 — modalità comando: write (storica), momentary, toggle, set/reset,
    // increment/decrement. Il momentary usa press/release; le altre il click.
    const { doCommand, premi, rilascia } = comando(obj.tag);
    return (
      <g style={{ cursor: isEditMode ? editCursor : "pointer", touchAction: isEditMode ? undefined : "none" }}
        onMouseDown={(e) => {
          if (isEditMode) handleMouseDown(e);
        }}
        // A runtime pressione e rilascio sono eventi **pointer** (07-11-2026):
        // coi soli eventi del mouse, sullo schermo touch del TC620 una pressione
        // lunga non mandava niente finché il dito non si alzava, e un tocco
        // breve mandava pressione e rilascio insieme — il momentaneo accendeva
        // la luce per un istante e tenendo premuto non faceva nulla.
        // `pointercancel` è il browser che si prende il gesto (uno scorrimento):
        // il comando non deve restare attivo.
        {...(isEditMode ? {} : gestiPressione(premi, rilascia))}
        onClick={(e) => {
          e.stopPropagation();
          if (!isEditMode) doCommand();
          else onSelect?.(obj.id);
        }}>
        {applyTransform(obj, w, h, <>
          {/* N1: `corner_radius`, `stroke`, `stroke_width` as rect and navbutton;
              absent = the look of before (twin `button_border` on LVGL). */}
          <rect x={obj.x} y={obj.y} width={w} height={h} rx={obj.corner_radius ?? 6}
            fill={obj.fill ?? obj.bg_color ?? predefinito("button", "fill")!}
            stroke={selected ? "#facc15" : (obj.stroke ?? "var(--brand-primary-hover, #2563eb)")}
            strokeWidth={selected ? 2 : (obj.stroke_width ?? 1)}
            style={transitionStyle(obj)} />
          {obj.bg_image && (
            <ImmagineSvg href={obj.bg_image} x={obj.x} y={obj.y} width={w} height={h}
              preserveAspectRatio="xMidYMid slice" style={{ pointerEvents: "none" }} />
          )}
          <text x={obj.x + w / 2} y={obj.y + h / 2 + 5}
            textAnchor="middle" fill={coloreEffettivo(obj, "color")} fontSize={obj.font_size ?? 14} fontWeight={600}
            style={{ pointerEvents: "none" }}>
            {obj.label ?? "Button"}
          </text>
        </>)}
      </g>
    );
  }

  // ── NAVBUTTON ───────────────────────────────────────────────────────────────

  if (obj.type === "navbutton") {
    const w = obj.width ?? 140; const h = obj.height ?? 36;
    return (
      <g style={{ cursor: isEditMode ? editCursor : "pointer" }}
        onMouseDown={isEditMode ? handleMouseDown : undefined}
        onClick={(e) => {
          e.stopPropagation();
          if (!isEditMode && obj.target_page) onNavigate?.(obj.target_page);
          else if (isEditMode) onSelect?.(obj.id);
        }}>
        {applyTransform(obj, w, h, <>
          {/* F7.6 — il bordo era hardcoded sul colore primario del tema: ora
              segue `stroke` (esposto nel pannello) con lo stesso default. */}
          <rect x={obj.x} y={obj.y} width={w} height={h} rx={obj.corner_radius ?? 4}
            fill={obj.fill ?? obj.bg_color ?? predefinito("navbutton", "fill")!}
            stroke={selected ? "#facc15" : coloreEffettivo(obj, "stroke")}
            strokeWidth={selected ? 2 : (obj.stroke_width ?? 1.5)}
            style={transitionStyle(obj)} />
          {obj.bg_image && (
            <ImmagineSvg href={obj.bg_image} x={obj.x} y={obj.y} width={w} height={h}
              preserveAspectRatio="xMidYMid slice" style={{ pointerEvents: "none" }} />
          )}
          {/* F0.2: glifo e label seguono `color` (prima erano hardcoded). */}
          <text x={obj.x + 10} y={obj.y + h / 2 + 5}
            fill={obj.color ?? "var(--brand-primary, #3b82f6)"} fontSize={14}
            style={{ pointerEvents: "none" }}>▶</text>
          <text x={obj.x + 28} y={obj.y + h / 2 + 5}
            fill={coloreEffettivo(obj, "color")} fontSize={obj.font_size ?? 13}
            style={{ pointerEvents: "none" }}>
            {obj.label ?? "Go to page"}
          </text>
        </>)}
      </g>
    );
  }

  // ── PAGE NAVIGATOR ──────────────────────────────────────────────────────────
  // Un bottone per pagina, generato dall'albero delle pagine. Vedi `PageNavigatorView`.

  if (obj.type === "page_navigator") {
    const w = obj.width ?? 400; const h = obj.height ?? 48;
    return (
      <g style={{ cursor: isEditMode ? editCursor : "default" }}
        onMouseDown={isEditMode ? handleMouseDown : undefined}
        onClick={(e) => {
          if (isEditMode) { e.stopPropagation(); onSelect?.(obj.id); }
        }}>
        {applyTransform(obj, w, h,
          <PageNavigatorView obj={obj} w={w} h={h} isEditMode={!!isEditMode} selected={!!selected} onNavigate={onNavigate} />)}
      </g>
    );
  }

  // ── LANGUAGE BUTTON (T-40) ──────────────────────────────────────────────────
  if (obj.type === "lang_button") {
    const w = obj.width ?? 80; const h = obj.height ?? 32;
    const code = obj.target_lang ?? "";
    const active = linguaScelta ? linguaScelta === code : lingueProgetto?.default === code;
    return (
      <g style={{ cursor: isEditMode ? editCursor : "pointer" }}
        onMouseDown={isEditMode ? handleMouseDown : undefined}
        onClick={(e) => {
          e.stopPropagation();
          if (!isEditMode && code) useAppStore.getState().setProjectLang(code);
          else if (isEditMode) onSelect?.(obj.id);
        }}>
        {applyTransform(obj, w, h, <>
          <rect x={obj.x} y={obj.y} width={w} height={h} rx={4}
            fill={obj.fill ?? (active ? "var(--brand-primary, #3b82f6)" : obj.bg_color ?? "#334155")}
            stroke={selected ? "#facc15" : "#475569"} strokeWidth={selected ? 2 : 1}
            style={transitionStyle(obj)} />
          {obj.bg_image && (
            <ImmagineSvg href={obj.bg_image} x={obj.x} y={obj.y} width={w} height={h}
              preserveAspectRatio="xMidYMid slice" style={{ pointerEvents: "none" }} />
          )}
          <text x={obj.x + w / 2} y={obj.y + h / 2 + 5} textAnchor="middle"
            fill={langButtonText(obj.fill, obj.bg_color, active)} fontSize={obj.font_size ?? 13} fontWeight={active ? 700 : 400}
            style={{ pointerEvents: "none" }}>
            {obj.label ?? (code ? code.toUpperCase() : "LANG")}
          </text>
        </>)}
      </g>
    );
  }

  // ── LANGUAGE SELECTOR (T-40) ────────────────────────────────────────────────
  if (obj.type === "lang_selector") {
    const w = obj.width ?? 120; const h = obj.height ?? 32;
    const langs = lingueProgetto?.langs ?? [];
    const cur = linguaScelta || lingueProgetto?.default || "";

    // WYSIWYG (2026-08-23): <select> vero anche in editor. Il rettangolo finto
    // serviva perché il select ingoiava il mousedown prima del <g>: ora il
    // foreignObject è pointerEvents:none e il drag passa dall'hit-rect, quindi
    // il controllo vero si può mostrare senza perdere il trascinamento.
    return (
      <g style={{ cursor: isEditMode ? editCursor : "default" }}>
        {applyTransform(obj, w, h, <>
          {selRect(obj.x, obj.y, w, h)}
          <foreignObject x={obj.x} y={obj.y} width={w} height={h}
            style={isEditMode ? { pointerEvents: "none" } : undefined}>
            <select value={cur} disabled={isEditMode}
              onChange={(e) => useAppStore.getState().setProjectLang(e.target.value)}
              style={{ width: "100%", height: "100%", boxSizing: "border-box",
                // N2: the text follows the box it sits on (twin `lang_selector_inks`).
                background: obj.fill ?? "#334155", color: langSelectorText(obj.fill, darkPageTone),
                border: "1px solid #475569",
                borderRadius: 4, fontSize: obj.font_size ?? 13, padding: "0 6px",
                ...(obj.bg_image ? { backgroundImage: `url(${obj.bg_image})`, backgroundSize: "cover", backgroundPosition: "center" } : {}) }}>
              {langs.length === 0 && <option value="">—</option>}
              {langs.map((l) => <option key={l} value={l}>{l.toUpperCase()}</option>)}
            </select>
          </foreignObject>
          {hitRect(obj.x, obj.y, w, h)}
        </>)}
      </g>
    );
  }

  // ── LED INDICATOR ───────────────────────────────────────────────────────────

  if (obj.type === "led") {
    const { x: lx, y: ly, d } = geometriaLed(obj);
    const r = d / 2;
    const cx = lx + r; const cy = ly + r;
    const letto = obj.tag ? tagValues[obj.tag] : undefined;
    // Mai ricevuto: il grigio «senza dato», non lo spento.
    const tv = maiRicevuto(letto) ? undefined : letto;
    const onVal = obj.on_value ?? true;
    const isOn = tv != null && (
      typeof onVal === "boolean" ? Boolean(tv.value) === onVal
      : String(tv.value) === String(onVal)
    );
    // Bad is not red any more (B4, 24-11-2026): the red is the alarm's. The
    // led keeps its last colour, and the wrapper greys it and adds the "?".
    const ledColor = tv == null
      ? "var(--brand-surface-2, #334155)"
      : isOn ? coloreEffettivo(obj, "on_color") : coloreEffettivo(obj, "off_color");
    const glowColor = isOn ? coloreEffettivo(obj, "on_color") : "transparent";

    const ledW = r * 2;
    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()}
         style={{ cursor: editCursor }}>
        {selected && ((obj.led_shape ?? "circle") === "circle"
          ? <circle cx={cx} cy={cy} r={r + 4} fill="none" stroke="#facc15" strokeWidth={1} />
          : selRect(lx, ly, r * 2, r * 2))}
        {applyTransform(obj, ledW, ledW, <>
          {bgLayer(lx, ly, ledW, ledW, 4)}
          {/* F7.6 — forma del led: cerchio (default), quadrato o triangolo. Il
              glow e il riflesso seguono la forma scelta. */}
          {(() => {
            const shape = obj.led_shape ?? "circle";
            const tri = (rad: number) => {
              const p = [0, 120, 240].map((a) => polar(cx, cy + rad * 0.15, rad, a - 0));
              return p.map((q) => `${q.x},${q.y}`).join(" ");
            };
            const body = shape === "square"
              ? <rect x={cx - r} y={cy - r} width={r * 2} height={r * 2} rx={r * 0.2}
                  fill={ledColor} style={transitionStyle(obj)} />
              : shape === "triangle"
                ? <polygon points={tri(r)} fill={ledColor} style={transitionStyle(obj)} />
                : <circle cx={cx} cy={cy} r={r} fill={ledColor} style={transitionStyle(obj)} />;
            const glow = !isOn ? null : shape === "square"
              ? <rect x={cx - r - 3} y={cy - r - 3} width={(r + 3) * 2} height={(r + 3) * 2} rx={r * 0.3}
                  fill={glowColor} opacity={0.25} style={{ pointerEvents: "none" }} />
              : shape === "triangle"
                ? <polygon points={tri(r + 3)} fill={glowColor} opacity={0.25} style={{ pointerEvents: "none" }} />
                : <circle cx={cx} cy={cy} r={r + 3} fill={glowColor} opacity={0.25} style={{ pointerEvents: "none" }} />;
            return <>
              {glow}
              {body}
              {shape !== "triangle" && (
                <circle cx={cx - r * 0.25} cy={cy - r * 0.25} r={r * 0.3} fill="white" opacity={0.3}
                  style={{ pointerEvents: "none" }} />
              )}
            </>;
          })()}
          {/* Label */}
          {obj.label && (
            <text x={cx} y={ly + r * 2 + 14} textAnchor="middle" fill="#94a3b8" fontSize={obj.font_size ?? 11}
              style={{ pointerEvents: "none" }}>
              {obj.label}
            </text>
          )}
        </>)}
      </g>
    );
  }

  // ── STATE LAMP ───────────────────────────────────────────────────────────────
  // Same data model as text_list (text_list_entries: value→label→color), but
  // renders a colored circle (like led) with the matched entry's label next to
  // it, instead of just text — a middle ground between a binary led and a
  // purely-textual state readout.

  if (obj.type === "state_lamp") {
    const h = obj.height ?? 24;
    const r = h / 2;
    const cx = obj.x + r; const cy = obj.y + r;
    const tv = obj.tag ? tagValues[obj.tag] : undefined;
    const entry = tv != null ? matchTextListEntry(obj.text_list_entries, tv.value) : undefined;
    const lampColor = entry ? (entry.color ?? "var(--synoptic-text, var(--brand-text, #e2e8f0))") : "var(--brand-surface-2, #334155)";
    const label = entry ? entry.label : (obj.text_list_default ?? "");
    const labelColor = entry ? lampColor : coloreEffettivo(obj, "text_list_default_color");
    const size = obj.font_size ?? 13;

    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()} style={{ cursor: editCursor }}>
        {selRect(obj.x, obj.y, obj.width ?? 140, h)}
        {bgLayer(obj.x, obj.y, obj.width ?? 140, h, 4)}
        <circle cx={cx} cy={cy} r={r - 2} fill={lampColor} style={transitionStyle(obj)} />
        <circle cx={cx - (r - 2) * 0.25} cy={cy - (r - 2) * 0.25} r={(r - 2) * 0.3} fill="white" opacity={0.3} style={{ pointerEvents: "none" }} />
        {label && (
          <text x={obj.x + h + 6} y={cy + size / 3} fill={labelColor} fontSize={size}
            style={{ pointerEvents: "none" }}>
            {label}
          </text>
        )}
        {!qualityDotOutside && tv && obj.quality_dot !== false && <QDot x={obj.x} y={obj.y} quality={tv.quality} />}
      </g>
    );
  }

  // ── PROGRESS BAR ────────────────────────────────────────────────────────────

  if (obj.type === "progress_bar") {
    const w = obj.width ?? 200; const h = obj.height ?? 28;
    const tv = obj.tag ? tagValues[obj.tag] : undefined;
    const min = obj.min ?? 0; const max = obj.max ?? 100;
    const rawVal = tv ? Number(tv.value) : min;
    const pct = clamp((rawVal - min) / (max - min), 0, 1);
    const barColor =
      thresholdColor(rawVal, obj.alarm_low, obj.warn_low, obj.warn_high, obj.alarm_high)
      ?? coloreEffettivo(obj, "fill");
    // F0.2: orientation era offerta nel pannello ma il rendering era sempre
    // orizzontale. In verticale la barra riempie dal basso verso l'alto.
    const vertical = obj.orientation === "vertical";
    const barW = Math.round(pct * w);
    const barH = Math.round(pct * h);
    // N3 of the object style: the corner radius, 4 when absent (as before).
    const rad = obj.corner_radius ?? 4;
    // Posizione (x1,y1)-(x2,y2) del marker di soglia per un valore dato.
    const markerLine = (value: number) => {
      const p2 = clamp((value - min) / (max - min), 0, 1);
      return vertical
        ? { x1: obj.x, y1: obj.y + h - p2 * h, x2: obj.x + w, y2: obj.y + h - p2 * h }
        : { x1: obj.x + p2 * w, y1: obj.y, x2: obj.x + p2 * w, y2: obj.y + h };
    };

    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()}
         style={{ cursor: editCursor }}>
        {selRect(obj.x, obj.y, w, h)}
        {applyTransform(obj, w, h, <>
          {/* Track */}
          <rect x={obj.x} y={obj.y} width={w} height={h} rx={rad} fill={obj.bg_color ?? PROGRESS_BAR_TRACK} />
          {obj.bg_image && (
            <ImmagineSvg href={obj.bg_image} x={obj.x} y={obj.y} width={w} height={h}
              preserveAspectRatio="xMidYMid slice" style={{ pointerEvents: "none" }} />
          )}
          {/* Fill */}
          {(vertical ? barH : barW) > 0 && (vertical ? (
            <rect x={obj.x} y={obj.y + h - barH} width={w} height={barH} rx={rad} fill={barColor}
              style={transitionStyle(obj)} />
          ) : (
            <rect x={obj.x} y={obj.y} width={barW} height={h} rx={rad} fill={barColor}
              style={transitionStyle(obj)} />
          ))}
          {/* Border */}
          <rect x={obj.x} y={obj.y} width={w} height={h} rx={rad}
            fill="none" stroke="#334155" strokeWidth={1} style={{ pointerEvents: "none" }} />
          {/* Value text */}
          {obj.show_value !== false && (
            <text x={obj.x + w / 2} y={obj.y + h / 2 + 4}
              textAnchor="middle" fill={progressBarValueText(obj.bg_color)} fontSize={obj.font_size ?? 11} fontWeight={600}
              style={{ pointerEvents: "none" }}>
              {rawVal.toFixed(obj.decimals ?? 1)}{obj.unit ? ` ${obj.unit}` : ""}
            </text>
          )}
          {/* Warn/alarm markers */}
          {obj.warn_high !== undefined && (
            <line {...markerLine(obj.warn_high)}
              stroke="#eab308" strokeWidth={1.5} strokeDasharray="3 2"
              style={{ pointerEvents: "none" }} />
          )}
          {obj.alarm_high !== undefined && (
            <line {...markerLine(obj.alarm_high)}
              stroke="#ef4444" strokeWidth={1.5} strokeDasharray="3 2"
              style={{ pointerEvents: "none" }} />
          )}
          {/* Label */}
          {obj.label && (
            <text x={obj.x} y={obj.y - 4} fill="#94a3b8" fontSize={obj.label_font_size ?? 11}
              style={{ pointerEvents: "none" }}>
              {obj.label}
            </text>
          )}
        </>)}
        {/* Quality dot — axis-aligned */}
        {!qualityDotOutside && tv && obj.quality_dot !== false && <QDot x={obj.x + w - 8} y={obj.y + 8} quality={tv.quality} goodColor={obj.quality_dot_good_color} badColor={obj.quality_dot_bad_color} uncertainColor={obj.quality_dot_uncertain_color} />}
      </g>
    );
  }

  // ── GAUGE ───────────────────────────────────────────────────────────────────

  if (obj.type === "gauge") {
    // The drawing comes from the layout shared with the LVGL panel
    // (`gauge/gaugeLayout.ts` and `hmi-core/src/gauge_layout.rs`, phase 1 of
    // the gauge plan): here the frame, the selection and the mouse. The flips
    // are in the layout (the texts do not turn upside down): the transform
    // keeps the rotation only.
    const w = obj.width ?? 160; const h = obj.height ?? 140;
    const tv = obj.tag ? tagValues[obj.tag] : undefined;
    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()}
         style={{ cursor: editCursor }}>
        {selRect(obj.x, obj.y, w, h)}
        {applyTransform({ ...obj, flip_h: false, flip_v: false }, w, h, <>
          {/* Invisible hit-area: <g> has no own geometry — without this rect clicks fall through */}
          <rect x={obj.x} y={obj.y} width={w} height={h} fill="transparent" />
          {bgLayer(obj.x, obj.y, w, h, 4)}
          <Gauge obj={obj} tagValues={tagValues} motion={transitionStyle(obj)} />
        </>)}
        {/* Quality dot — axis-aligned */}
        {!qualityDotOutside && tv && obj.quality_dot !== false && <QDot x={obj.x + w - 10} y={obj.y + 10} quality={tv.quality} goodColor={obj.quality_dot_good_color} badColor={obj.quality_dot_bad_color} uncertainColor={obj.quality_dot_uncertain_color} />}
      </g>
    );
  }

  // ── SLIDER ──────────────────────────────────────────────────────────────────

  if (obj.type === "slider") {
    const w = obj.width ?? 200; const h = obj.height ?? 50;
    const tv = obj.tag ? tagValues[obj.tag] : undefined;
    const min = obj.min ?? 0; const max = obj.max ?? 100;
    const rawVal = tv ? Number(tv.value) : min;
    // Un valore non numerico (una stringa, un tag di tipo sbagliato) stampava
    // `NaN`: si scrive «—» e il cursore resta al minimo.
    const numerico = Number.isFinite(rawVal);
    const decimali = obj.decimals ?? (obj.step && obj.step < 1 ? 2 : 0);
    // Disegnato in SVG dalla fase 2 della revisione (30-10-2026): prima era un
    // `<input type="range">` nativo in un foreignObject, che accettava un
    // colore solo. Stesso disegno in edit e a runtime (WYSIWYG): in edit è
    // inerte e si seleziona dall'`hitRect`.
    //
    // F3.6: si scrive al rilascio salvo `write_on_release: false`;
    // `write_deadband` filtra le variazioni piccole. `read_only` non si muove.
    // Un tag mai ricevuto: grigio come i dati vecchi, anche dentro un
    // faceplate (che non passa dal grigio di pagina). Si trascina lo stesso.
    const mai = !isEditMode && maiRicevuto(tv);
    return (
      <g onMouseDown={isEditMode ? handleMouseDown : undefined} onClick={(e) => e.stopPropagation()}
        style={mai ? STILE_NON_AGGIORNATO : undefined}>
        {selRect(obj.x, obj.y, w, h)}
        {bgLayer(obj.x, obj.y, w, h, 4)}
        <SliderSvg
          x={obj.x} y={obj.y} w={w} h={h}
          verticale={obj.orientation === "vertical"}
          min={min} max={max} step={obj.step}
          valoreTag={tv && numerico && !maiRicevuto(tv) ? rawVal : tv ? null : min}
          colore={coloreEffettivo(obj, "fill")}
          coloreTraccia={obj.slider_track_color || undefined}
          spessore={obj.slider_track_thickness}
          posizioneValore={obj.slider_value_position}
          stile={obj.slider_style}
          icona={obj.slider_icon}
          opacitaTraccia={obj.slider_track_opacity}
          taccaMaggiore={obj.slider_tick_major}
          taccaMinore={obj.slider_tick_minor}
          numeriTacche={obj.slider_tick_labels}
          agganciaTacche={obj.slider_snap_ticks}
          modoBande={obj.slider_bands}
          limiti={{ alarmLow: obj.alarm_low, warnLow: obj.warn_low, warnHigh: obj.warn_high, alarmHigh: obj.alarm_high }}
          riposo={obj.slider_rest_value}
          origine={obj.slider_origin}
          valorePv={obj.slider_pv_tag ? (Number.isFinite(Number(tagValues[obj.slider_pv_tag]?.value)) && !maiRicevuto(tagValues[obj.slider_pv_tag]) ? Number(tagValues[obj.slider_pv_tag]?.value) : null) : undefined}
          colorePv={obj.slider_pv_color || undefined}
          sfondo={obj.bg_color || undefined}
          etichetta={obj.label || undefined}
          corpoEtichetta={obj.label_font_size ?? 11}
          corpoValore={obj.font_size ?? 12}
          mostraValore={obj.show_value !== false}
          formatta={(v) => `${v.toFixed(decimali)}${obj.unit ? ` ${obj.unit}` : ""}`}
          // Senza tag non comanda niente (il validatore lo dice nell'IDE): a
          // runtime si lasciava trascinare e ricadeva al minimo. Inerte come
          // `read_only`, e così fa anche il pannello LVGL (31-10-2026).
          sola={!!obj.read_only || !obj.tag?.trim()}
          inEdit={isEditMode}
          // Con una domanda (conferma, password) si scrive al rilascio, sempre:
          // durante il trascinamento la finestra chiederebbe del primo valore
          // toccato e il resto del gesto andrebbe perso (revisione di F3).
          scriviAlRilascio={obj.write_on_release !== false || !!obj.require_confirm || !!obj.critical}
          deadband={obj.write_deadband}
          scrivi={(v, come) => guardedWrite(obj.tag, v,
            come === "riposo" ? { diretta: true } : come === "molla" ? { senzaConferma: true } : undefined)}
          nome={obj.label || obj.tag}
        />
        {hitRect(obj.x, obj.y, w, h)}
      </g>
    );
  }

  // ── SETPOINT ─────────────────────────────────────────────────────────────────
  // Numeric value entry with explicit confirm (button + Enter) — unlike
  // `slider`, which writes on every drag. Shows the live current value
  // alongside the input so the operator can see what they're changing from.

  if (obj.type === "setpoint") {
    const w = obj.width ?? 140;
    // A tag never received is no value: «—» and an empty field, not the 0 the
    // runtime seeds (twin of LVGL, `mai_ricevuto`).
    const letto = obj.tag ? tagValues[obj.tag] : undefined;
    const tv = maiRicevuto(letto) ? undefined : letto;
    const currentVal = tv ? Number(tv.value) : undefined;
    const unit = obj.unit ? ` ${obj.unit}` : "";
    const readOnly = !!obj.read_only;
    // Tre corpi, non cinque (22-10-2026, scelta del maintainer): l'etichetta,
    // il testo — la riga «Attuale:» e il campo — e i due pulsantini. La riga
    // «Attuale:» sta due punti sotto il valore (`corpoAnnotazione`), che coi
    // corpi di oggi da' i 10 di prima contro i 12 del campo.
    const corpoEtichetta = obj.label_font_size ?? 11;
    const corpoTesto = obj.font_size ?? 12;
    const corpoPulsanti = obj.button_font_size ?? 12;
    // L'altezza minima dai tre corpi, la stessa funzione che usa il pannello:
    // in 56 px tre righe non ci stanno, e il riquadro si allarga invece di far
    // cadere una riga o di stringere il testo.
    const hMin = altezzaMinimaSetpoint(corpoEtichetta, corpoTesto, corpoPulsanti, !!obj.label);
    const h = Math.max(obj.height ?? 56, hMin);
    // N2: the inks follow `bg_color` (the only surface `bgLayer` paints), or
    // the page without it. Twin `setpoint_inks`.
    const spInk = setpointInks(obj.bg_color, darkPageTone);

    // WYSIWYG (2026-08-23): stesso layout del runtime anche in editor
    // (input disabilitati, pulsante ⌨ visibile) — l'anteprima non mente più.

    const commit = () => {
      if (setpointDraft === null || !obj.tag) return;
      const n = Number(setpointDraft);
      if (!Number.isFinite(n)) return; // leave the draft as-is so the operator can fix it
      guardedWrite(obj.tag, n);
      setSetpointDraft(null);
    };

    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()}>
        {selRect(obj.x, obj.y, w, h)}
        {bgLayer(obj.x, obj.y, w, h, 4)}
        <foreignObject x={obj.x} y={obj.y} width={w} height={h}
          style={isEditMode ? { pointerEvents: "none" } : undefined}>
          <div style={{ display: "flex", flexDirection: "column", gap: 3, padding: "4px 2px", boxSizing: "border-box", height: "100%" }}>
            {obj.label && (
              <span style={{ color: spInk.label, fontSize: corpoEtichetta }}>{obj.label}</span>
            )}
            <span style={{ color: spInk.current, fontSize: corpoAnnotazione(corpoTesto) }}>
              {testoSistema("sp_attuale", lingua.lang)} {currentVal !== undefined && Number.isFinite(currentVal) ? `${(currentVal as number).toFixed(obj.decimals ?? 1)}${unit}` : "—"}
            </span>
            <div style={{ display: "flex", gap: 4 }}>
              <CampoNumero
                min={obj.min} max={obj.max} step={obj.step ?? 1}
                disabled={readOnly}
                value={setpointDraft ?? (currentVal !== undefined && Number.isFinite(currentVal) ? currentVal : "")}
                onTesto={(e) => setSetpointDraft(e)}
                onKeyDown={(e) => { if (e.key === "Enter") commit(); }}
                onClick={(e) => e.stopPropagation()}
                style={{
                  flex: 1, minWidth: 0, boxSizing: "border-box",
                  background: spInk.fieldBg, border: `1px solid ${spInk.fieldBorder}`,
                  borderRadius: 4, color: spInk.fieldText, padding: "3px 6px", fontSize: corpoTesto,
                }}
              />
              <button
                disabled={readOnly || setpointDraft === null}
                onClick={(e) => { e.stopPropagation(); commit(); }}
                title={t("canvas.setpointWrite")}
                style={{
                  background: obj.confirm_fill ?? predefinito("setpoint", "confirm_fill"), border: "none", borderRadius: 4,
                  color: "#fff", cursor: readOnly ? "default" : "pointer", padding: "0 10px", fontSize: corpoPulsanti,
                  opacity: (readOnly || setpointDraft === null) ? 0.5 : 1, flexShrink: 0,
                }}
              >
                ✓
              </button>
              {/* F3.4: tastierino touch — sui pannelli kiosk l'input HTML non
                  è digitabile (nessuna tastiera virtuale di sistema). */}
              {!readOnly && (
                <button
                  onClick={(e) => { e.stopPropagation(); setKeypadOpen(true); }}
                  title={t("keypad.open")}
                  style={{
                    background: spInk.keyBg, border: "none", borderRadius: 4,
                    color: spInk.keyText, cursor: "pointer", padding: "0 8px",
                    fontSize: corpoPulsanti, flexShrink: 0,
                  }}
                >
                  ⌨
                </button>
              )}
            </div>
          </div>
        </foreignObject>
        {hitRect(obj.x, obj.y, w, h)}
        {keypadOpen && (
          <NumericKeypad
            label={obj.label}
            unit={obj.unit}
            initial={currentVal !== undefined && Number.isFinite(currentVal) ? currentVal : undefined}
            min={obj.min}
            max={obj.max}
            confirmFill={obj.confirm_fill ?? predefinito("setpoint", "confirm_fill")}
            onConfirm={(n) => { setKeypadOpen(false); guardedWrite(obj.tag, n); }}
            onCancel={() => setKeypadOpen(false)}
          />
        )}
      </g>
    );
  }

  // ── CHECKBOX ────────────────────────────────────────────────────────────────

  if (obj.type === "checkbox") {
    const w = obj.width ?? 180; const h = obj.height ?? 32;
    const tv = obj.tag ? tagValues[obj.tag] : undefined;
    const checkedVal = obj.checked_value ?? true;
    const isChecked = tv != null && String(tv.value) === String(checkedVal);

    // WYSIWYG (2026-08-23): layout runtime anche in editor (input disabled).

    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()} style={{ cursor: editCursor }}>
        {selRect(obj.x, obj.y, w, h)}
        {bgLayer(obj.x, obj.y, w, h, 4)}
        <foreignObject x={obj.x} y={obj.y} width={w} height={h}
          style={isEditMode ? { pointerEvents: "none" } : undefined}>
        <div
          style={{ display: "flex", alignItems: "center", gap: 8, height: "100%", cursor: obj.read_only ? "default" : "pointer" }}
          onClick={() => {
            if (obj.read_only || !obj.tag) return;
            guardedWrite(obj.tag, isChecked ? (obj.unchecked_value ?? false) : checkedVal);
          }}
        >
          <div style={{
            width: 18, height: 18, borderRadius: 3, flexShrink: 0,
            background: isChecked ? coloreEffettivo(obj, "fill") : "transparent",
            border: `2px solid ${isChecked ? coloreEffettivo(obj, "fill") : "#64748b"}`,
            display: "flex", alignItems: "center", justifyContent: "center",
          }}>
            {isChecked && (
              <svg width="12" height="12" viewBox="0 0 12 12">
                <path d="M2 6 L5 9 L10 3" stroke="white" strokeWidth="2" fill="none"
                  strokeLinecap="round" strokeLinejoin="round" />
              </svg>
            )}
          </div>
          <span style={{ color: "var(--synoptic-text, var(--brand-text, #e2e8f0))", fontSize: obj.font_size ?? 13, userSelect: "none" }}>
            {obj.label ?? ""}
          </span>
          {tv && tv.quality !== "Good" && (
            <span style={{ width: 6, height: 6, borderRadius: "50%", flexShrink: 0,
              background: qualityColor(tv.quality), display: "inline-block" }} />
          )}
        </div>
        </foreignObject>
        {hitRect(obj.x, obj.y, w, h)}
      </g>
    );
  }

  // ── RADIO ───────────────────────────────────────────────────────────────────

  if (obj.type === "radio") {
    const opts = obj.options ?? [];
    const w = obj.width ?? 180;
    const isH = obj.orientation === "horizontal";
    // Due testi, due campi (21-10-2026): `font_size` governa le opzioni,
    // `label_font_size` l'intestazione. Le due altezze non sono piu' letterali:
    // vengono dal corpo (`geometriaTesto`), cosi' alzandolo le opzioni non si
    // sovrappongono — ed e' la stessa funzione che usa il pannello LVGL.
    const corpoOpzioni = obj.font_size ?? 13;
    const corpoEtichetta = obj.label_font_size ?? 11;
    const itemH = passoRiga(corpoOpzioni);
    const hEtichetta = obj.label ? altezzaEtichetta(corpoEtichetta) : 0;
    const totalH = obj.height ?? (isH ? itemH + hEtichetta : opts.length * itemH + hEtichetta);
    const tv = obj.tag ? tagValues[obj.tag] : undefined;
    const currentVal = tv ? tv.value : null;

    // WYSIWYG (2026-08-23): layout runtime anche in editor (input disabled).

    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()} style={{ cursor: editCursor }}>
        {selRect(obj.x, obj.y, w, totalH)}
        {bgLayer(obj.x, obj.y, w, totalH, 4)}
        <foreignObject x={obj.x} y={obj.y} width={w} height={totalH}
          style={isEditMode ? { pointerEvents: "none" } : undefined}>
        <div
          style={{ display: "flex", flexDirection: "column", gap: 2 }}
        >
          {obj.label && (
            <span style={{ color: "var(--brand-text-muted, #94a3b8)", fontSize: corpoEtichetta, marginBottom: 4 }}>{obj.label}</span>
          )}
          <div style={{ display: "flex", flexDirection: isH ? "row" : "column", gap: isH ? 12 : 4 }}>
            {opts.map((opt, i) => (
              <label key={i} style={{ display: "flex", alignItems: "center", gap: 6, cursor: obj.read_only ? "default" : "pointer" }}>
                <input
                  type="radio"
                  name={obj.id}
                  disabled={obj.read_only || isEditMode}
                  checked={currentVal !== null && String(currentVal) === String(opt.value)}
                  onChange={() => guardedWrite(obj.tag!, opt.value as string | number | boolean)}
                  style={{ accentColor: coloreEffettivo(obj, "fill"), cursor: obj.read_only ? "default" : "pointer" }}
                />
                <span style={{ color: "var(--synoptic-text, var(--brand-text, #e2e8f0))", fontSize: corpoOpzioni, userSelect: "none" }}>
                  {opt.label}
                </span>
              </label>
            ))}
          </div>
        </div>
        </foreignObject>
        {hitRect(obj.x, obj.y, w, totalH)}
      </g>
    );
  }

  // ── DATA TABLE ──────────────────────────────────────────────────────────────

  if (obj.type === "table") {
    // F7.1 (Table 2.0) — la tabella era un disegno SVG a tre colonne fisse
    // (nome/valore/qualità) senza ordinamento, filtri né scorrimento: con più
    // righe dell'altezza dichiarata sfondava il box. Ora usa il DataTable
    // condiviso (lo stesso di allarmi e ricette): colonne scelte, header
    // cliccabili, filtri opzionali, scroll dentro il box, soglie per riga e
    // celle scrivibili.
    const rows = obj.table_rows ?? [];
    const w = obj.width ?? 300;
    const rowH = 24;
    const headerH = 26;
    const totalH = obj.height ?? (headerH + rows.length * rowH + 2);
    const cols = obj.table_columns ?? ["label", "value", "quality"];
    // `font_size` per tutti dal 21-10-2026; `table_font_size` resta letto
    // perché i progetti che ce l'hanno si disegnino identici.
    const fontSize = obj.font_size ?? obj.table_font_size ?? 11;
    // N2: the inks follow the surface the table paints (twin of `riga_tabella`
    // and `tabella::inks` on LVGL); on a dark surface they are the literals of before.
    const tableBg = obj.bg_color ?? "#1e293b";
    const ink = tableInkOn(tableBg, darkPageTone);
    // N3: the corner radius of the box, 4 when absent (twin `tabella::raggi`).
    const tableRadius = Math.max(0, obj.corner_radius ?? 4);

    /** Valore numerico della riga, quando è un numero. */
    const rowNum = (r: TableRow): number | undefined => {
      const v = tagValues[r.tag]?.value;
      // An empty string is not 0: `Number("")` is 0, and a slot with no
      // address showed «0» (PLX800, 11-12-2026).
      if (typeof v === "string" && v.trim() === "") return undefined;
      const n = Number(v);
      return typeof v === "boolean" || v === undefined || !Number.isFinite(n) ? undefined : n;
    };
    /** Unità della riga: la sua, altrimenti quella della variabile o del membro. */
    const unitaRiga = (r: TableRow): string | undefined => r.unit ?? descrizioni?.get(r.tag)?.unit;
    /** Testo del valore: format esplicito, altrimenti decimali+unità (della riga o della variabile). */
    const rowText = (r: TableRow): string => {
      const tv = tagValues[r.tag];
      if (tv == null) return "—";
      const etichetta = etichettaDelValore(descrizioni, r.tag, tv.value);
      if (etichetta !== undefined) return etichetta;
      if (r.format) return formatValue(tv.value, r.format);
      const n = rowNum(r);
      const dec = r.decimals ?? descrizioni?.get(r.tag)?.decimals;
      const base = n !== undefined && dec !== undefined ? n.toFixed(dec) : String(tv.value);
      const unit = unitaRiga(r);
      return cols.includes("unit") ? base : `${base}${unit ? ` ${unit}` : ""}`;
    };

    const columns: DataTableColumn<TableRow>[] = cols.map((c): DataTableColumn<TableRow> => {
      if (c === "label") {
        return { key: "label", header: obj.table_label_header ?? testoSistema("dati", lingua.lang).toUpperCase(), accessor: (r) => r.label };
      }
      if (c === "unit") {
        return { key: "unit", header: testoSistema("unita", lingua.lang), accessor: (r) => unitaRiga(r) ?? "", width: 52, filterable: false };
      }
      if (c === "quality") {
        return {
          key: "quality", header: "Q", width: 28, align: "center", filterable: false,
          accessor: (r) => tagValues[r.tag]?.quality ?? "",
          render: (r) => {
            const tv = tagValues[r.tag];
            if (!tv) return null;
            return <span style={{ display: "inline-block", width: 8, height: 8, borderRadius: "50%", background: qualityColor(tv.quality) }} />;
          },
        };
      }
      if (c === "time") {
        return {
          key: "time", header: testoSistema("ora", lingua.lang), width: 72, filterable: false,
          accessor: (r) => tagValues[r.tag]?.timestamp_ms ?? 0,
          render: (r) => {
            const ts = tagValues[r.tag]?.timestamp_ms;
            return ts ? panelTimeString(ts) : "—";
          },
        };
      }
      // Colonna del valore: soglie per riga, e cella scrivibile se richiesto.
      return {
        key: "value", header: testoSistema("valore", lingua.lang).toUpperCase(), align: "right", filterable: false,
        // Ordinamento numerico quando il valore è un numero.
        accessor: (r) => rowNum(r) ?? rowText(r),
        render: (r) => {
          const tv = tagValues[r.tag];
          const n = rowNum(r);
          const thr = n !== undefined
            ? thresholdColor(n, r.alarm_low, r.warn_low, r.warn_high, r.alarm_high)
            : undefined;
          // A Bad value: grey and the "?" (B4, 24-11-2026), not red — the red
          // is the alarm's — and not a threshold colour either: the number is
          // not valid, so it is not above or under anything.
          // In edit only with «Anteprima effetti», as the other objects (rule
          // UI 1; 29-11-2026: the table showed it always), and never with
          // `bad_value_style: "none"`.
          const bad = (!isEditMode || fxPreview) && badMarkShown(obj, tv);
          const color = bad ? BAD_CELL_GREY : thr
            ?? (tv ? (tv.quality === "Good" ? ink.text : "#eab308")
                   : "var(--brand-border, #475569)");
          if (r.writable && !isEditMode) {
            return (
              <input
                type="text"
                defaultValue={n !== undefined ? String(n) : String(tv?.value ?? "")}
                onClick={(e) => e.stopPropagation()}
                onKeyDown={(e) => {
                  if (e.key !== "Enter") return;
                  const raw = (e.target as HTMLInputElement).value.trim();
                  const num = Number(raw);
                  guardedWrite(r.tag, Number.isFinite(num) && raw !== "" ? num : raw);
                }}
                // Literal dark colours, as the table around it (`dark` of
                // DataTable): the app theme of a panel whose OS gives no dark
                // signal is light, and `--brand-bg` made the box white under
                // the light text of a dark page (PLX800, 11-12-2026).
                data-table-input="1"
                style={{
                  width: "100%", boxSizing: "border-box", textAlign: "right",
                  background: ink.bg, color,
                  border: `1px solid ${ink.surface2}`, borderRadius: 3,
                  padding: "1px 4px", fontSize,
                }}
                title={t("canvas.setpointEnterToWrite")}
              />
            );
          }
          return (
            <span style={{ color, fontWeight: thr && !bad ? 600 : 400 }}>
              {rowText(r)}{r.writable ? " ✎" : ""}
              {bad && <span data-bad-mark="1" style={BAD_CELL_MARK}>?</span>}
            </span>
          );
        },
      };
    });

    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()}
         style={{ cursor: editCursor }}>
        {selRect(obj.x, obj.y, w, totalH)}
        {applyTransform(obj, w, totalH, <>
          {bgLayer(obj.x, obj.y, w, totalH, tableRadius)}
          <foreignObject x={obj.x} y={obj.y} width={w} height={totalH}
            style={isEditMode ? { pointerEvents: "none" } : undefined}>
            <div style={{
              width: "100%", height: "100%", boxSizing: "border-box",
              background: tableBg,
              borderRadius: tableRadius, overflow: "hidden",
              ...(obj.bg_image ? { backgroundImage: `url(${obj.bg_image})`, backgroundSize: "cover", backgroundPosition: "center" } : {}),
            }}>
              <DataTable
                columns={columns.map((c) => ({ ...c, sortable: obj.table_sortable !== false && c.sortable !== false }))}
                rows={rows}
                rowKey={(r) => `${r.tag}|${r.label}`}
                emptyLabel={t("canvas.noRowsConfigureInThe")}
                maxHeight={totalH}
                compact
                fontSize={fontSize}
                hideFilters={obj.table_filterable !== true}
                dark
                light={ink.light}
                radius={tableRadius}
              />
            </div>
          </foreignObject>
          {hitRect(obj.x, obj.y, w, totalH)}
        </>)}
      </g>
    );
  }

  // ── TREND ───────────────────────────────────────────────────────────────────

  if (obj.type === "trend") {
    const w = obj.width ?? 360;
    const h = obj.height ?? 180;
    // Edit mode: static placeholder (no polling, no canvas — drag-friendly).
    // View mode: full TrendCanvas with polling. The handleMouseDown captures
    // clicks even in view mode so the operator can still "select" if needed.
    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()}
         style={{ cursor: editCursor }}>
        {selRect(obj.x, obj.y, w, h)}
        {/* WYSIWYG (2026-08-23): stesso TrendCanvas del runtime anche in
            editor — chrome completo (assi/griglia/scale/legenda), una fetch
            di storico al mount, sinusoidi demo dove non ci sono campioni,
            niente polling. pointerEvents none: il click seleziona. */}
        {(
          <g style={isEditMode ? { pointerEvents: "none" } : undefined}>
          <>
            <foreignObject x={obj.x} y={obj.y} width={w} height={h}>
              <TrendCanvas
                tags={serieTrend.tags}
                seriesLabels={serieTrend.etichette}
                seriesUnits={serieTrend.unita}
                seriesDecimals={serieTrend.decimali}
                windowS={obj.window_s ?? 60}
                width={w}
                height={h}
                lineColor={obj.line_color}
                yMin={obj.y_min}
                yMax={obj.y_max}
                opcuaBackfill={obj.opcua_backfill}
                seriesStyles={serieTrend.stili}
                corpo={obj.font_size ?? 10}
                dtDateOrder={obj.trend_dt_date_order}
                dtSeparator={obj.trend_dt_separator}
                dtTimeFormat={obj.trend_dt_time_format}
                dtShowSeconds={obj.trend_dt_show_seconds}
                dtShowYear={obj.trend_dt_show_year}
                dtTwoLines={obj.trend_dt_two_lines}
                dtAlwaysShowDate={obj.trend_dt_always_show_date}
                showThresholds={obj.trend_show_thresholds}
                warnLow={obj.warn_low}
                warnHigh={obj.warn_high}
                alarmLow={obj.alarm_low}
                alarmHigh={obj.alarm_high}
                showAlarmMarkers={obj.trend_show_alarm_markers}
                logScale={obj.trend_log_scale}
                yUnit={obj.unit}
                bgColor={obj.bg_color}
                bgImage={obj.bg_image}
                axisColor={obj.axis_color}
                gridColor={obj.grid_color}
                gridStyle={obj.grid_style}
                gridLineWidth={obj.grid_line_width}
                gridMajorEvery={obj.grid_major_every}
                zeroLine={obj.zero_line}
                cornerRadius={obj.corner_radius}
                // The zooms, ↶, ⟲ and the pan live in the canvas (T2).
                zoomable
                panStepS={obj.pan_step_s}
                buttonPct={obj.trend_button_pct}
                // The expanded view gets the traces with the formats of their tags.
                onExpand={onExpandTrend ? () => onExpandTrend({ ...obj, trend_tags: tracceTrend }) : undefined}
                editPreview={isEditMode}
                // Also in edit: quality is data, like the quality dot, not a
                // runtime effect behind «Anteprima effetti» (rc.30, B).
                liveQualities={traceLiveQualities}
              />
            </foreignObject>
          </>
          </g>
        )}
        {/* hit-rect: in edit il click sul trend seleziona/trascina */}
        {isEditMode && (
          <rect x={obj.x} y={obj.y} width={w} height={h} fill="transparent"
            onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()}
            style={{ cursor: editCursor }} />
        )}
      </g>
    );
  }

  // ── XY PLOT ──────────────────────────────────────────────────────────────────
  // Live point + trailing trail against two tags (trajectory/position), not a
  // time series — see XyPlotCanvas for the sampling/trail logic.

  if (obj.type === "xy_plot") {
    const w = obj.width ?? 200; const h = obj.height ?? 200;

    // WYSIWYG (2026-08-23): XyPlotCanvas vero anche in editor (cornice, scale
    // e punto live), invece degli assi finti col punto fisso al centro.
    // Multi-coppia (F5.3x/T-70, 2026-09-12): xySeriesOf legge il formato
    // nuovo o migra al volo il legacy tag/y_tag — vedi xyModel.ts.

    const liveSeries: XyPlotSeriesLive[] = xySeriesOf(obj).map((s) => {
      const xv = s.tag ? tagValues[s.tag] : undefined;
      const yv = s.y_tag ? tagValues[s.y_tag] : undefined;
      return {
        tag: s.tag, yTag: s.y_tag, label: s.label, color: s.color,
        width: s.width, dash: s.dash,
        xValue: xv ? Number(xv.value) : undefined,
        yValue: yv ? Number(yv.value) : undefined,
      };
    });

    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()}>
        {selRect(obj.x, obj.y, w, h)}
        <foreignObject x={obj.x} y={obj.y} width={w} height={h}
          style={isEditMode ? { pointerEvents: "none" } : undefined}>
          <XyPlotCanvas
            series={liveSeries}
            trailS={obj.xy_trail_s}
            width={w}
            height={h}
            sampleMs={obj.xy_sample_ms}
            xLabel={obj.xy_x_label}
            yLabel={obj.xy_y_label}
            xMin={obj.xy_x_min}
            xMax={obj.xy_x_max}
            yMin={obj.xy_y_min}
            yMax={obj.xy_y_max}
            bgColor={obj.bg_color}
            bgImage={obj.bg_image}
            corpo={obj.font_size ?? 10}
            cornerRadius={obj.corner_radius}
          />
        </foreignObject>
        {hitRect(obj.x, obj.y, w, h)}
      </g>
    );
  }

  // ── TEXT LIST ────────────────────────────────────────────────────────────────

  if (obj.type === "text_list") {
    const letto = obj.tag ? tagValues[obj.tag] : undefined;
    // Mai ricevuto: il testo predefinito («non collegata»), non la voce dello zero.
    const tv = maiRicevuto(letto) ? undefined : letto;
    const liveVal = tv?.value;
    const entry = matchTextListEntry(obj.text_list_entries, liveVal);
    const label = entry ? entry.label : (obj.text_list_default ?? (liveVal !== undefined ? String(liveVal) : testoSistema("nd", lingua.lang)));
    const textFill = entry ? (entry.color ?? coloreEffettivo(obj, "color")) : coloreEffettivo(obj, "text_list_default_color");
    const size = obj.font_size ?? 16;
    const anchor = obj.text_anchor ?? "middle";
    const cx = obj.x + (obj.width ?? 120) / 2;
    const cy = obj.y + (obj.height ?? 32) / 2;
    const tx = anchor === "middle" ? cx : anchor === "end" ? obj.x + (obj.width ?? 120) : obj.x;
    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()} style={{ cursor: editCursor }}>
        {selRect(obj.x, obj.y, obj.width ?? 120, obj.height ?? 32)}
        {bgLayer(obj.x, obj.y, obj.width ?? 120, obj.height ?? 32, 4)}
        <text x={tx} y={cy + size / 3}
          fill={textFill} fontSize={size}
          fontFamily={cssFamiglia(obj.font_family)} fontWeight={obj.font_weight as any ?? "normal"}
          fontStyle={obj.font_style ?? "normal"} textAnchor={anchor}
          style={{ pointerEvents: "none", ...transitionStyle(obj) }}>
          {label}
        </text>
        {!qualityDotOutside && tv && obj.quality_dot !== false && <QDot x={obj.x + 2} y={obj.y + 2} quality={tv.quality} />}
      </g>
    );
  }

  // ── BAR CHART ────────────────────────────────────────────────────────────────

  if (obj.type === "bar_chart") {
    // The layout is shared with the LVGL panel (`barChart/barLayout.ts` and
    // `hmi-core/src/bar_layout.rs`, phase B1 of the trend and bar chart plan):
    // here the frame, the selection and the mouse. The legend reacts to a
    // tap in the viewer only (phase B5).
    const w = obj.width ?? 240; const h = obj.height ?? 180;
    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()} style={{ cursor: editCursor }}>
        {selRect(obj.x, obj.y, w, h)}
        {/* N3: `corner_radius`, 4 when absent (twin `barre::raggi`). */}
        <rect x={obj.x} y={obj.y} width={w} height={h} rx={Math.max(0, obj.corner_radius ?? 4)} fill={obj.bg_color ?? "#0f172a"} stroke={selected ? "#facc15" : "#334155"} strokeWidth={selected ? 2 : 1} />
        {obj.bg_image && (
          <ImmagineSvg href={obj.bg_image} x={obj.x} y={obj.y} width={w} height={h}
            preserveAspectRatio="xMidYMid slice" style={{ pointerEvents: "none" }} />
        )}
        <BarChart obj={obj} tagValues={tagValues} interactive={!isEditMode} effects={!isEditMode || fxPreview}
          barStyle={transitionStyle(obj)} />
      </g>
    );
  }

  // ── PIE / DONUT CHART ────────────────────────────────────────────────────────

  if (obj.type === "pie_chart") {
    // Un campo solo per tutto il testo del grafico (21-10-2026): gli spicchi
    // lo usano tale e quale, la legenda passa da `corpoSecondario`, il testo
    // nel foro sta tre punti sopra. Col 10 di prima escono i 10, i 9 e i 13 di
    // prima — e su LVGL si chiudono due divergenze: gli spicchi erano 11 e il
    // centro 16.
    const corpo = obj.font_size ?? 10;
    const corpoMinore = corpoSecondario(corpo);
    const corpoCentro = corpo + 3;
    const w = obj.width ?? 200; const h = obj.height ?? 200;
    const rawSlices = obj.pie_slices ?? [];
    const mode = obj.pie_mode ?? "pie";
    const innerR = mode === "donut" ? clamp(obj.pie_inner_ratio ?? 0.5, 0.1, 0.9) : 0;
    const showLabels = obj.pie_show_labels !== false;
    const showLegend = obj.pie_show_legend === true;
    // F7.3 — colore del foro configurabile: era fisso a #0f172a, un disco
    // scuro su qualunque sfondo chiaro.
    const holeColor = obj.pie_hole_color ?? obj.bg_color ?? "#0f172a";
    const unit = obj.unit ?? "";
    const dec = obj.decimals ?? 1;
    const labelMode = obj.pie_label_mode ?? "percent";
    const explode = obj.pie_explode_px ?? 0;
    // N3: the corner radius of the box, 4 when absent (as the LVGL `riquadro`).
    const pieRadius = Math.max(0, obj.corner_radius ?? 4);

    // WYSIWYG (2026-08-23): SVG puro su tagValues — stesso rendering in edit.

    // View mode: no slices configured → render nothing.
    if (rawSlices.length === 0) {
      const cx0 = obj.x + w / 2; const cy0 = obj.y + h / 2;
      return (
        <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()}>
          {selRect(obj.x, obj.y, w, h)}
          <rect x={obj.x} y={obj.y} width={w} height={h} rx={pieRadius} fill={obj.bg_color ?? "#0f172a"} stroke="#1e293b" />
          {obj.bg_image && (
            <ImmagineSvg href={obj.bg_image} x={obj.x} y={obj.y} width={w} height={h}
              preserveAspectRatio="xMidYMid slice" style={{ pointerEvents: "none" }} />
          )}
          <text x={cx0} y={cy0 + 4} textAnchor="middle" fill="#475569" fontSize={11} style={{ pointerEvents: "none" }}>{t("canvas.noData")}</text>
        </g>
      );
    }

    // F7.3 — raggruppamento "altro": le fette sotto la soglia percentuale
    // diventano una sola voce, così un grafico con venti tag resta leggibile.
    const rawValues = rawSlices.map((s) => Math.max(0, Number(s.tag ? (tagValues[s.tag]?.value ?? 0) : 0)));
    const rawTotal = rawValues.reduce((a, b) => a + b, 0) || 1;
    const minPct = clamp(obj.pie_group_below_pct ?? 0, 0, 99) / 100;
    type Slice = { label: string; color?: string; value: number };
    let entries: Slice[] = rawSlices.map((s, i) => ({ label: s.label, color: s.color ?? PALETTE[i % PALETTE.length], value: rawValues[i] }));
    if (minPct > 0) {
      const keep = entries.filter((e) => e.value / rawTotal >= minPct);
      const rest = entries.filter((e) => e.value / rawTotal < minPct);
      const restSum = rest.reduce((a, b) => a + b.value, 0);
      entries = restSum > 0
        ? [...keep, { label: obj.pie_group_label ?? testoSistema("altro", lingua.lang), color: obj.pie_group_color ?? "#64748b", value: restSum }]
        : keep;
    }

    const legendRows = showLegend ? Math.ceil(entries.length / 2) : 0;
    const legendH = showLegend ? Math.min(legendRows * 14 + 4, 60) : 0;
    const chartH = h - legendH;
    const cx2 = obj.x + w / 2; const cy2 = obj.y + chartH / 2;
    const r = Math.min(w, chartH) / 2 - 6 - explode;

    const values = entries.map((e) => e.value);
    const total = values.reduce((a, b) => a + b, 0) || 1;
    // La fetta staccata è la più grande: è quella che si vuole far notare.
    const biggest = values.indexOf(Math.max(...values));
    let angle = -Math.PI / 2;

    const paths = entries.map((e, i) => {
      const pct = values[i] / total;
      const sweep = pct * 2 * Math.PI;
      const startA = angle;
      angle += sweep;
      const midAngle = startA + sweep / 2;
      // Spostamento radiale della fetta staccata.
      const off = (explode > 0 && i === biggest) ? explode : 0;
      const ox = cx2 + off * Math.cos(midAngle);
      const oy = cy2 + off * Math.sin(midAngle);
      const x1 = ox + r * Math.cos(startA); const y1 = oy + r * Math.sin(startA);
      const x2 = ox + r * Math.cos(angle);  const y2 = oy + r * Math.sin(angle);
      const large = sweep > Math.PI ? 1 : 0;
      let d: string;
      if (mode === "donut") {
        const ir = r * innerR;
        const ix1 = ox + ir * Math.cos(startA); const iy1 = oy + ir * Math.sin(startA);
        const ix2 = ox + ir * Math.cos(angle);  const iy2 = oy + ir * Math.sin(angle);
        d = `M ${x1} ${y1} A ${r} ${r} 0 ${large} 1 ${x2} ${y2} L ${ix2} ${iy2} A ${ir} ${ir} 0 ${large} 0 ${ix1} ${iy1} Z`;
      } else {
        d = `M ${ox} ${oy} L ${x1} ${y1} A ${r} ${r} 0 ${large} 1 ${x2} ${y2} Z`;
      }
      const labelR = r * (mode === "donut" ? (1 + innerR) / 2 : 0.65);
      return { d, color: e.color, pct, midAngle, labelR, label: e.label, value: values[i], ox, oy, key: i };
    });

    /** F7.3 — l'etichetta può mostrare percentuale, valore, o entrambi. */
    const sliceLabel = (pct: number, value: number, label: string) => {
      const pctTxt = `${(pct * 100).toFixed(0)}%`;
      const valTxt = `${value.toFixed(dec)}${unit}`;
      switch (labelMode) {
        case "value":         return valTxt;
        case "value_percent": return `${valTxt} (${pctTxt})`;
        case "label_percent": return `${label} ${pctTxt}`;
        default:              return pctTxt;
      }
    };

    const centerTag = obj.pie_center_tag ? tagValues[obj.pie_center_tag] : undefined;
    const centerText = centerTag
      ? (obj.pie_center_format ? obj.pie_center_format.replace("{value}", String(centerTag.value)) : String(centerTag.value))
      : (obj.pie_center_text ?? "");

    // SVG arc is degenerate when a single slice covers exactly 360°
    // (start == end point). Detect and replace with a <circle>.
    const singleVisible = paths.filter((p) => p.pct > 0);
    const isFullCircle = singleVisible.length === 1 && singleVisible[0].pct >= 0.9999;

    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()} style={{ cursor: editCursor }}>
        {selRect(obj.x, obj.y, w, h)}
        {bgLayer(obj.x, obj.y, w, h, pieRadius)}
        {isFullCircle ? (
          <>
            <circle cx={cx2} cy={cy2} r={r} fill={singleVisible[0].color} />
            {mode === "donut" && <circle cx={cx2} cy={cy2} r={r * innerR - 1} fill={holeColor} />}
            {showLabels && (
              <text x={cx2} y={cy2 + 4} textAnchor="middle" fill="#fff" fontSize={corpo} fontWeight="bold" style={{ pointerEvents: "none" }}>
                {sliceLabel(1, singleVisible[0].value, singleVisible[0].label)}
              </text>
            )}
          </>
        ) : paths.map(({ d, color, pct, midAngle, labelR, label, value, ox, oy, key }) => (
          <g key={key}>
            <path d={d} fill={color} stroke="#0f172a" strokeWidth={1} />
            {showLabels && pct > 0.05 && (
              <text
                x={ox + labelR * Math.cos(midAngle)}
                y={oy + labelR * Math.sin(midAngle) + 4}
                textAnchor="middle" fill="#fff" fontSize={corpo} fontWeight="bold"
                style={{ pointerEvents: "none" }}>
                {sliceLabel(pct, value, label)}
              </text>
            )}
          </g>
        ))}
        {!isFullCircle && mode === "donut" && <circle cx={cx2} cy={cy2} r={r * innerR - 1} fill={holeColor} />}
        {!isFullCircle && mode === "donut" && centerText && (
          <text x={cx2} y={cy2 + 5} textAnchor="middle" fill={pieCenterText(holeColor, darkPageTone)} fontSize={corpoCentro} fontWeight="bold" style={{ pointerEvents: "none" }}>{centerText}</text>
        )}
        {showLegend && entries.map((e, i) => (
          <g key={i}>
            <rect x={obj.x + 6 + (i % 2) * (w / 2)} y={obj.y + chartH + 4 + Math.floor(i / 2) * 14} width={8} height={8} fill={e.color} rx={1} />
            <text x={obj.x + 18 + (i % 2) * (w / 2)} y={obj.y + chartH + 11 + Math.floor(i / 2) * 14} fill={pieLegendText(obj.bg_color, darkPageTone)} fontSize={corpoMinore} style={{ pointerEvents: "none" }}>{e.label}</text>
          </g>
        ))}
      </g>
    );
  }

  // ── SPARKLINE ────────────────────────────────────────────────────────────────

  if (obj.type === "data_log") {
    const w = obj.width ?? 380; const h = obj.height ?? 240;
    const corpo = obj.font_size ?? 11;
    const corpoEtichetta = obj.label_font_size ?? 11;
    // Lo spazio dell'etichetta dal suo corpo: con 11 i 18 e 22 px di prima.
    const sopra = obj.label ? corpoEtichetta + 7 : 4;
    // N2: the inks follow the surface the object paints (its `bg_color`, else
    // the #0f172a of the frame). Twin of `render_data_log` on LVGL.
    const ink = tableInkOn(obj.bg_color ?? "#0f172a", darkPageTone);
    // N3: the corner radius of the box, 4 when absent (as the LVGL frame).
    const logRadius = Math.max(0, obj.corner_radius ?? 4);
    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()} style={{ cursor: editCursor }}>
        {selRect(obj.x, obj.y, w, h)}
        {bgLayer(obj.x, obj.y, w, h, logRadius)}
        <rect x={obj.x} y={obj.y} width={w} height={h} rx={logRadius} fill={obj.bg_color ? "transparent" : "#0f172a"}
          stroke={selected ? "#facc15" : ink.surface2} strokeWidth={selected ? 2 : 1}
          style={{ pointerEvents: isEditMode ? undefined : "none" }} />
        {obj.label && (
          <text x={obj.x + 6} y={obj.y + corpoEtichetta + 3} fill={ink.textMuted} fontSize={corpoEtichetta}
            style={{ pointerEvents: "none" }}>{obj.label}</text>
        )}
        {isEditMode ? (
          <text x={obj.x + w / 2} y={obj.y + h / 2} textAnchor="middle" fill={ink.light ? "#475569" : "#64748b"} fontSize={corpo + 1}
            style={{ pointerEvents: "none" }}>
            Data log — {obj.tag || t("canvas.noTag")}
          </text>
        ) : (
          <foreignObject x={obj.x + 4} y={obj.y + sopra} width={w - 8} height={h - sopra - 4}>
            <DataLogWidget
              tag={obj.tag ?? ""} windowS={obj.window_s ?? 3600}
              pageSize={obj.datalog_page_size ?? 25}
              width={w - 8} height={h - sopra - 4}
              decimals={obj.decimals ?? 1} unit={obj.unit} corpo={corpo} light={ink.light} />
          </foreignObject>
        )}
      </g>
    );
  }

  if (obj.type === "kpi_tile") {
    const w = obj.width ?? 180; const h = obj.height ?? 100;
    const tv = obj.tag ? tagValues[obj.tag] : undefined;
    const rawVal = tv ? Number(tv.value) : NaN;
    // N2: the inks follow the surface the tile paints (twin `kpi_tile_inks`).
    const kpiInk = kpiTileInks(obj.bg_color ?? KPI_TILE_SURFACE, darkPageTone);
    const valColor =
      (Number.isFinite(rawVal)
        ? thresholdColor(rawVal, obj.alarm_low, obj.warn_low, obj.warn_high, obj.alarm_high)
        : undefined) ?? obj.color ?? kpiInk.value;
    const windowS = obj.spark_window_s ?? 3600;
    // I tre corpi (25-10-2026): etichetta (e delta), valore, unità.
    const corpoEtichetta = obj.label_font_size ?? 11;
    const corpoValore = obj.font_size ?? 26;
    const corpoUnita = obj.unit_font_size ?? 12;
    // Le righe dai corpi: con 11 e 26 i 16 e 44 px di prima.
    const yEtichetta = obj.y + corpoEtichetta + 5;
    const yValore = yEtichetta + Math.round(corpoValore * 1.08);
    const valueText = Number.isFinite(rawVal)
      ? `${rawVal.toFixed(obj.decimals ?? 1)}`
      : "—";

    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()} style={{ cursor: editCursor }}>
        {selRect(obj.x, obj.y, w, h)}
        <rect x={obj.x} y={obj.y} width={w} height={h} rx={obj.corner_radius ?? 6}
          fill={obj.bg_color ?? "#1e293b"}
          stroke={selected ? "#facc15" : "#334155"} strokeWidth={selected ? 2 : 1} />
        {obj.bg_image && (
          <ImmagineSvg href={obj.bg_image} x={obj.x} y={obj.y} width={w} height={h}
            preserveAspectRatio="xMidYMid slice" style={{ pointerEvents: "none" }} />
        )}
        <text x={obj.x + 10} y={yEtichetta} fill={kpiInk.label} fontSize={corpoEtichetta}
          style={{ pointerEvents: "none" }}>{obj.label ?? obj.tag ?? "KPI"}</text>
        <text x={obj.x + 10} y={yValore} fill={valColor} fontSize={corpoValore} fontWeight={700}
          style={{ pointerEvents: "none" }}>
          {valueText}
          {obj.unit && <tspan fontSize={corpoUnita} fill={kpiInk.unit}> {obj.unit}</tspan>}
        </text>
        {/* Anche in edit (regola UI 1, 09-11-2026): prima l'editor mostrava la
            kpi senza variazione né mini tendenza. In edit niente polling. */}
        {obj.tag && (
          <>
            <KpiWindow tag={obj.tag} windowS={windowS} corpo={corpoEtichetta} aggiorna={!isEditMode}
              delta={{ right: obj.x + w - 6, y: obj.y + 6 }}
              mean={obj.show_mean ? {
                x: obj.x + 10,
                baseline: yValore + corpoEtichetta + 4,
                word: testoSistema("kpi_mean", lingua.lang),
                decimals: obj.decimals ?? 1,
                unit: obj.unit,
                color: kpiInk.label,
              } : undefined} />
            <foreignObject x={obj.x + 6} y={obj.y + h - 34} width={w - 12} height={30} style={{ pointerEvents: "none" }}>
              <MiniTendenza
                tag={obj.tag} windowS={windowS} width={w - 12} height={30}
                color={coloreEffettivo(obj, "spark_color")}
                strokeWidth={1.5} fill fillOpacity={0.15} showLast={false}
                valore={tv} />
            </foreignObject>
          </>
        )}
        {!qualityDotOutside && tv && obj.quality_dot !== false && <QDot x={obj.x + w - 8} y={obj.y + h - 8} quality={tv.quality} goodColor={obj.quality_dot_good_color} badColor={obj.quality_dot_bad_color} uncertainColor={obj.quality_dot_uncertain_color} />}
      </g>
    );
  }

  if (obj.type === "sparkline") {
    const w = obj.width ?? 120; const h = obj.height ?? 30;
    const color = coloreEffettivo(obj, "spark_color");
    const strokeW = obj.spark_stroke_width ?? 1.5;
    const windowS = obj.spark_window_s ?? 60;

    // WYSIWYG (2026-08-23): widget vero anche in editor (seed dallo storico).
    // La mini tendenza riceve solo lo stato del suo tag (09-11-2026).
    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()}>
        {selRect(obj.x, obj.y, w, h)}
        {bgLayer(obj.x, obj.y, w, h, 2)}
        <foreignObject x={obj.x} y={obj.y} width={w} height={h}
          style={isEditMode ? { pointerEvents: "none" } : undefined}>
          <MiniTendenza
            tag={obj.tag ?? ""}
            windowS={windowS}
            width={w}
            height={h}
            color={color}
            strokeWidth={strokeW}
            fill={obj.spark_fill ?? false}
            fillOpacity={obj.spark_fill_opacity ?? 0.2}
            showLast={obj.spark_show_last ?? false}
            yMin={obj.y_min}
            yMax={obj.y_max}
            valore={obj.tag ? tagValues[obj.tag] : undefined}
            corpo={obj.font_size ?? 9}
          />
        </foreignObject>
        {hitRect(obj.x, obj.y, w, h)}
      </g>
    );
  }

  // ── ALARM VIEWER ─────────────────────────────────────────────────────────────

  if (obj.type === "alarm_viewer") {
    const w = obj.width ?? 360; const h = obj.height ?? 160;
    const mode = obj.alarm_viewer_mode ?? "list";
    const maxRows = obj.alarm_viewer_max_rows ?? 5;
    const prefix = obj.alarm_viewer_id_prefix ?? "";
    const allowedSev = obj.alarm_viewer_severities;
    const showAck = obj.alarm_viewer_show_ack !== false;
    const showTs = obj.alarm_viewer_show_ts !== false;
    const showEmpty = obj.alarm_viewer_show_empty !== false;

    // WYSIWYG (2026-08-23): widget vero anche in editor — il placeholder
    // "Alarm Viewer (list)" non diceva niente su come sarebbe venuta la
    // tabella. Gli allarmi vivi sono già nello store, nessun polling nuovo.
    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()}>
        {selRect(obj.x, obj.y, w, h)}
        <foreignObject x={obj.x} y={obj.y} width={w} height={h}
          style={isEditMode ? { pointerEvents: "none" } : undefined}>
          <AlarmViewerWidget
            width={w} height={h} mode={mode} maxRows={maxRows}
            prefix={prefix} allowedSev={allowedSev}
            showAck={showAck} showTs={showTs} showEmpty={showEmpty}
            bgColor={obj.alarm_viewer_bg_color}
            showAckAll={obj.alarm_viewer_show_ack_all}
            showShelve={obj.alarm_viewer_show_shelve}
            shelveMinutes={obj.alarm_shelve_minutes}
            askReason={obj.require_reason}
            corpo={obj.font_size ?? 11}
          />
        </foreignObject>
        {hitRect(obj.x, obj.y, w, h)}
      </g>
    );
  }

  // ── ALARM BELL ────────────────────────────────────────────────────────────────

  if (obj.type === "alarm_bell") {
    const w = obj.width ?? 130; const h = obj.height ?? 34;

    // WYSIWYG (2026-08-23): campanella vera anche in editor (badge, conteggio).
    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()}>
        {selRect(obj.x, obj.y, w, h)}
        {bgLayer(obj.x, obj.y, w, h, h / 2)}
        <foreignObject x={obj.x} y={obj.y} width={w} height={h}
          style={isEditMode ? { pointerEvents: "none" } : undefined}>
          <AlarmBellPanel
            idPrefix={obj.alarm_bell_id_prefix}
            allowedSev={obj.alarm_bell_severities}
            showHistory={obj.alarm_bell_show_history ?? true}
            showShelve={obj.alarm_bell_show_shelve ?? true}
            badgeFill={obj.fill}
            corpo={obj.font_size ?? 12}
            sound={obj.alarm_bell_sound}
            soundSeverities={obj.alarm_bell_sound_severities}
            soundRepeatS={obj.alarm_bell_sound_repeat_s}
            /* In editor il suono è sempre spento: un allarme vero che suona
               mentre si disegna una pagina è solo un fastidio. */
            muted={isEditMode}
          />
        </foreignObject>
        {hitRect(obj.x, obj.y, w, h)}
      </g>
    );
  }

  // ── ALARM BANNER ──────────────────────────────────────────────────────────────

  if (obj.type === "alarm_banner") {
    const w = obj.width ?? 600; const h = obj.height ?? 32;

    // WYSIWYG (2026-08-23): barra vera anche in editor.
    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()}>
        {selRect(obj.x, obj.y, w, h)}
        {bgLayer(obj.x, obj.y, w, h, 4)}
        <foreignObject x={obj.x} y={obj.y} width={w} height={h}
          style={isEditMode ? { pointerEvents: "none" } : undefined}>
          <AlarmBanner
            idPrefix={obj.alarm_banner_id_prefix}
            allowedSev={obj.alarm_banner_severities}
            corpo={obj.font_size ?? 13}
          />
        </foreignObject>
        {hitRect(obj.x, obj.y, w, h)}
      </g>
    );
  }

  // ── ALARM HISTORY (F7.5) ─────────────────────────────────────────────────────
  // Lo storico esisteva solo come pannello dentro la campanella: qui diventa un
  // oggetto piazzabile, per le pagine "diario di impianto".

  if (obj.type === "alarm_history") {
    const w = obj.width ?? 420; const h = obj.height ?? 220;
    // N2: the inks follow the surface (twin of `render_alarm_history`).
    const ink = tableInkOn(obj.bg_color ?? "#1e293b", darkPageTone);
    // N3: the corner radius of the box, 4 when absent (twin `tabella::raggi`).
    const radius = Math.max(0, obj.corner_radius ?? 4);
    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()}>
        {selRect(obj.x, obj.y, w, h)}
        {bgLayer(obj.x, obj.y, w, h, radius)}
        <foreignObject x={obj.x} y={obj.y} width={w} height={h}
          style={isEditMode ? { pointerEvents: "none" } : undefined}>
          <div style={{
            width: "100%", height: "100%", boxSizing: "border-box", overflow: "auto",
            background: obj.bg_color ?? "#1e293b",
            border: `1px solid ${ink.surface2}`, borderRadius: radius,
          }}>
            <AlarmHistory alarmId={obj.alarm_history_id} corpo={obj.font_size ?? 11} light={ink.light} />
          </div>
        </foreignObject>
        {hitRect(obj.x, obj.y, w, h)}
      </g>
    );
  }

  // ── ENERGY (06-12-2026) ─────────────────────────────────────────────────────
  // The energy of the house or of a group: tiles, bars per period, flow,
  // breakdown. The same component in the editor (one fetch, WYSIWYG) and in
  // the viewer.

  if (obj.type === "energy_view") {
    const w = obj.width ?? 760; const h = obj.height ?? 420;
    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()}>
        {selRect(obj.x, obj.y, w, h)}
        {bgLayer(obj.x, obj.y, w, h, 4)}
        <foreignObject x={obj.x} y={obj.y} width={w} height={h}
          style={isEditMode ? { pointerEvents: "none" } : undefined}>
          <div style={{
            width: "100%", height: "100%", boxSizing: "border-box", overflow: "hidden",
            background: obj.bg_color ?? "#1e293b", border: "1px solid #334155", borderRadius: 4,
          }}>
            <EnergyView obj={obj} width={w} editMode={isEditMode} tagValues={tagValues} lang={lingua.lang}
              light={energySurfaceIsLight(obj.bg_color, darkPageTone)} />
          </div>
        </foreignObject>
        {hitRect(obj.x, obj.y, w, h)}
      </g>
    );
  }

  // ── RECIPE PANEL ────────────────────────────────────────────────────────────

  if (obj.type === "recipe_panel") {
    const w = obj.width ?? 260; const h = obj.height ?? 160;
    // N2: the inks follow the surface (twin of `render_recipe_panel`).
    const ink = tableInkOn(obj.bg_color ?? "#1e293b", darkPageTone);

    // WYSIWYG (2026-08-23): lista ricette vera anche in editor — lo scheletro
    // di righe grigie non mostrava né i nomi veri né l'altezza reale delle voci.
    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()}>
        {selRect(obj.x, obj.y, w, h)}
        <foreignObject x={obj.x} y={obj.y} width={w} height={h}
          style={isEditMode ? { pointerEvents: "none" } : undefined}>
          <div style={{ width: w, height: h, overflowY: "auto", boxSizing: "border-box", padding: 6, background: obj.bg_color ?? "#1e293b", border: `1px solid ${ink.surface2}`,
            // N3: `corner_radius`, 4 when absent (as the LVGL container).
            borderRadius: Math.max(0, obj.corner_radius ?? 4),
            ...(obj.bg_image ? { backgroundImage: `url(${obj.bg_image})`, backgroundSize: "cover", backgroundPosition: "center" } : {}) }}>
            <RecipePanel idPrefix={obj.recipe_panel_id_prefix} compact dark light={ink.light} corpo={obj.font_size ?? 11} />
          </div>
        </foreignObject>
        {hitRect(obj.x, obj.y, w, h)}
      </g>
    );
  }

  // ── SYMBOL ──────────────────────────────────────────────────────────────────
  // Built-in SCADA symbol rendered inside a 100×100 design viewBox, scaled to
  // the object's width × height. State (off/on/alarm) is derived from tags:
  //   - alarm_tag truthy → alarm
  //   - state_tag truthy → on
  //   - otherwise        → off

  if (obj.type === "symbol") {
    const isCustom = obj.symbol_id?.startsWith("custom:");
    const customEntry = isCustom
      ? customSymbols.find((s) => s.id === obj.symbol_id!.slice(7))
      : undefined;
    // Fase 2 del piano dei simboli di libreria: `lib:<famiglia>/<slug>` viene
    // dal manifesto di /symbols/lib/, con le parti vive (corpo, livello, rotore).
    // Dalla 6b anche un id builtin (`pump`) passa di qui: è un alias di un
    // disegno della libreria (`replaces`), che `OggettoLib` risolve.
    const libId = !isCustom && obj.symbol_id ? obj.symbol_id : undefined;
    const w = obj.width  ?? 80;
    const h = obj.height ?? 80;

    const segnaposto = (
      <>
        <rect x={obj.x} y={obj.y} width={w} height={h} rx={4}
          fill="#0f172a" stroke={selected ? "#facc15" : "#7f1d1d"} strokeWidth={selected ? 2 : 1} />
        <text x={obj.x + w / 2} y={obj.y + h / 2 + 4}
          textAnchor="middle" fill="#fca5a5" fontSize={11}
          style={{ pointerEvents: "none" }}>
          {t("canvas.simboloMancante")}
        </text>
      </>
    );
    if (!customEntry && !libId) {
      return (
        <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()}
           style={{ cursor: editCursor }}>
          {selRect(obj.x, obj.y, w, h)}
          {segnaposto}
        </g>
      );
    }

    const truthy = (id?: string) => !!id && veroSimbolo(tagValues[id]?.value);
    // Il simbolo che comanda: `command_tag` presente (anche vuoto) o assegnazioni.
    const comandaSimbolo = obj.command_tag !== undefined || !!obj.assegnazioni?.length;
    const cmdSimbolo = comando(obj.command_tag || undefined);
    // F6.6: mappa N-stati sul valore di state_tag (valore esatto o range,
    // stesso matcher di text_list). L'allarme vince comunque. La regola è una
    // sola e la condivide il pannello (tests/fixtures/stato-simbolo.json).
    const stato = statoSimbolo(
      obj.alarm_tag ? tagValues[obj.alarm_tag]?.value : undefined,
      obj.state_tag ? tagValues[obj.state_tag]?.value : undefined,
      obj.symbol_states,
    );
    const stateEntry = stato.voce !== null ? obj.symbol_states![stato.voce] : undefined;
    const state = stato.stato;

    const onColorEff = stateEntry?.color ?? coloreEffettivo(obj, "state_on_color");
    const badgeColor =
      state === "alarm" ? coloreEffettivo(obj, "state_alarm_color") :
      state === "on"    ? onColorEff :
                          coloreEffettivo(obj, "state_off_color");

    // F6.7: livello continuo dal tag (riusa fill_level_tag/scale delle pipe).
    let level: number | undefined;
    if (obj.fill_level_tag) {
      const lv = Number(tagValues[obj.fill_level_tag]?.value);
      if (Number.isFinite(lv)) level = frazioneLivello(lv, obj, descrizioni?.get(obj.fill_level_tag));
    } else if (obj.fill_level !== undefined) {
      level = (obj.fill_level_scale ?? "0-100") === "0-100" ? obj.fill_level / 100 : obj.fill_level;
    }

    // F6.10: rotazione continua (ventole/pompe/agitatori).
    const spinActive = (!isEditMode || fxPreview) && (
      obj.symbol_spin === "always" ||
      (obj.symbol_spin === "on_state" && state === "on") ||
      (obj.symbol_spin === "tag" && truthy(obj.symbol_spin_tag))
    );
    // Fase 4: i tempi vengono dall'oggetto, poi dallo stile del progetto.
    const anim = animazioniEffettive(obj, stile);
    const spinStyle: React.CSSProperties | undefined = spinActive
      ? { animation: `hmi-spin ${anim.spinS}s linear infinite`, transformOrigin: "50px 50px" }
      : undefined;
    // F6.6: lampeggio per stato (entry.blink), sopra il blink universale.
    const entryBlink = (!isEditMode || fxPreview) && !!stateEntry?.blink;
    const blinkStyle = entryBlink ? { animation: `hmi-obj-blink ${anim.blinkMs}ms step-start infinite` } : undefined;

    // Un simbolo di libreria, per id `lib:` o per alias di un builtin (`ripiego`).
    const disegnoLib = (id: string, ripiego?: React.ReactNode) => (
      <g style={blinkStyle} data-anim={entryBlink ? "1" : undefined}>
        <OggettoLib symbolId={id} objId={obj.id} x={obj.x} y={obj.y} w={w} h={h}
          dataAnim={spinActive}
          legami={partsWithTagDefaults(obj.symbol_parts, (t) => descrizioni?.get(t))}
          valoreTag={(t) => tagValues[t]?.value}
          valoreTesto={(t) => (maiRicevuto(tagValues[t]) ? undefined : tagValues[t]?.value)}
          segnaposto={segnaposto}
          ripiego={ripiego}
          valori={{
            // Il corpo prende il colore di stato solo se lo stato è legato:
            // altrimenti resta del suo materiale (decisione 4 del seme).
            corpo: (obj.state_tag || obj.alarm_tag || obj.symbol_states?.length) ? badgeColor : null,
            livello: level,
            gira: spinActive,
            periodoS: anim.spinS,
            livelloMs: anim.livelloMs,
            // The animated pieces (19-11-2026): the timed ones like the other
            // runtime effects, previewed in the editor with «Anteprima effetti».
            animate: !isEditMode || fxPreview,
            blinkMs: anim.blinkMs,
          }}
          sovrascritture={obj} />
      </g>
    );

    return (
      <g style={{ cursor: editCursor }}>
        {selRect(obj.x, obj.y, w, h)}
        {/* Transparent hit-area so the symbol is always clickable/draggable even when
            all visual children have pointerEvents:"none" (same fix as gauge).
            In runtime, se il simbolo comanda (14-10-2026), è anche il pulsante. */}
        <rect x={obj.x} y={obj.y} width={w} height={h} fill="transparent"
          data-testid={comandaSimbolo && !isEditMode ? `simbolo-comando-${obj.id}` : undefined}
          onMouseDown={(e) => { if (isEditMode || !comandaSimbolo) handleMouseDown(e); }}
          {...(!isEditMode && comandaSimbolo ? gestiPressione(cmdSimbolo.premi, cmdSimbolo.rilascia) : {})}
          onClick={(e) => { e.stopPropagation(); if (!isEditMode && comandaSimbolo) cmdSimbolo.doCommand(); }}
          style={{ cursor: !isEditMode && comandaSimbolo ? "pointer" : editCursor,
                   touchAction: !isEditMode && comandaSimbolo ? "none" : undefined }} />
        {applyTransform(obj, w, h, <>
          {bgLayer(obj.x, obj.y, w, h, 4)}
          {customEntry?.svg ? (
            /* F6.9: simbolo custom multi-stato — markup inline con gli
               elementi colorable_ids ricolorati per stato. */
            (() => {
              const { viewBox, inner } = svgPronto(customEntry, customEntry.svg);
              const colored = customEntry.colorable_ids?.length
                ? applyStateColor(inner, customEntry.colorable_ids, badgeColor)
                : inner;
              return (
                <svg x={obj.x} y={obj.y} width={w} height={h} viewBox={viewBox}
                  preserveAspectRatio="xMidYMid meet" style={{ pointerEvents: "none" }}
                  data-anim={spinActive ? "1" : undefined}>
                  <g style={spinStyle} dangerouslySetInnerHTML={htmlStabile(colored)} />
                </svg>
              );
            })()
          ) : customEntry ? (
            <ImmagineSvg href={customEntry.url} x={obj.x} y={obj.y} width={w} height={h}
              preserveAspectRatio="xMidYMid meet" style={{ pointerEvents: "none" }} />
          ) : libId ? disegnoLib(libId) : null}
        </>)}
        {/* Sopra il contenuto, solo in edit: i builtin disegnano forme che prendono
            il clic, e senza questo un clic sul corpo del simbolo non lo selezionava
            (pattern WYSIWYG, vedi hitRect). */}
        {hitRect(obj.x, obj.y, w, h)}
        {/* Status badge — axis-aligned, outside transform so it stays top-right
            regardless of rotation/flip orientation. */}
        {(obj.state_tag || obj.alarm_tag) && (
          <circle cx={obj.x + w - 7} cy={obj.y + 7} r={6}
            fill={badgeColor} stroke="#0f172a" strokeWidth={1}
            style={{ pointerEvents: "none", ...transitionStyle(obj) }} />
        )}
        {/* F6.6: label dello stato attivo sotto il simbolo */}
        {stateEntry?.label && (
          <text x={obj.x + w / 2} y={obj.y + h + (obj.label_font_size ?? 11) + 1} textAnchor="middle"
            fill={stateEntry.color ?? badgeColor} fontSize={obj.label_font_size ?? 11} fontWeight={600}
            style={{ pointerEvents: "none" }}>
            {stateEntry.label}
          </text>
        )}
      </g>
    );
  }

  // ── GRID ────────────────────────────────────────────────────────────────────

  if (obj.type === "grid") {
    const w = obj.width ?? 400;
    const h = obj.height ?? 300;
    const nRows = obj.grid_rows ?? 2;
    const nCols = obj.grid_cols ?? 2;
    const showBorders = obj.grid_show_borders !== false;
    const borderColor = obj.grid_border_color ?? "#64748b";
    // F7.6 — margine interno e spazio tra celle. Il padding restringe l'area
    // su cui si dividono righe e colonne; il gap si sottrae a ogni cella al
    // momento del disegno (metà per lato), così le tracce restano regolari.
    const gPad = obj.grid_padding ?? 0;
    const gGap = obj.grid_gap ?? 0;
    const usableW = Math.max(1, w - gPad * 2);
    const usableH = Math.max(1, h - gPad * 2);

    // Compute column widths
    const colWidthsDef = (obj.col_widths as number[] | undefined) ?? [];
    const colW: number[] = [];
    for (let c = 0; c < nCols; c++) {
      colW.push(c < colWidthsDef.length ? colWidthsDef[c] : usableW / nCols);
    }
    // Compute row heights
    const rowHeightsDef = (obj.row_heights as number[] | undefined) ?? [];
    const rowH: number[] = [];
    for (let r = 0; r < nRows; r++) {
      rowH.push(r < rowHeightsDef.length ? rowHeightsDef[r] : usableH / nRows);
    }
    // Cumulative offsets
    const colX: number[] = [];
    let cx = obj.x + gPad;
    for (let c = 0; c < nCols; c++) { colX.push(cx); cx += colW[c]; }
    const rowY: number[] = [];
    let ry = obj.y + gPad;
    for (let r = 0; r < nRows; r++) { rowY.push(ry); ry += rowH[r]; }

    // Map from "r-c" to cell definition
    const definedCells = (obj.grid_cells ?? []) as GridCell[];
    const cellMap = new Map<string, GridCell>();
    for (const cell of definedCells) cellMap.set(`${cell.row}-${cell.col}`, cell);

    // Track positions covered by a span (non-origin)
    const covered = new Set<string>();
    for (const cell of definedCells) {
      const rs = cell.rowspan ?? 1;
      const cs = cell.colspan ?? 1;
      for (let rr = cell.row; rr < Math.min(cell.row + rs, nRows); rr++) {
        for (let cc = cell.col; cc < Math.min(cell.col + cs, nCols); cc++) {
          if (rr !== cell.row || cc !== cell.col) covered.add(`${rr}-${cc}`);
        }
      }
    }

    return (
      <g>
        {bgLayer(obj.x, obj.y, w, h, 4)}
        {/* Transparent hit rect for grid-level drag/select */}
        <rect
          x={obj.x} y={obj.y} width={w} height={h}
          fill="transparent"
          stroke={selected ? "#facc15" : showBorders ? borderColor : "none"}
          strokeWidth={selected ? 2 : 1}
          onMouseDown={handleMouseDown}
          onClick={(e) => e.stopPropagation()}
          style={{ cursor: editCursor }}
        />
        {Array.from({ length: nRows }, (_, r) =>
          Array.from({ length: nCols }, (_, c) => {
            const key = `${r}-${c}`;
            if (covered.has(key)) return null;

            const cellDef = cellMap.get(key);
            const rs = cellDef?.rowspan ?? 1;
            const cs = cellDef?.colspan ?? 1;
            let cellW = 0;
            for (let cc = c; cc < Math.min(c + cs, nCols); cc++) cellW += colW[cc];
            let cellH = 0;
            for (let rr = r; rr < Math.min(r + rs, nRows); rr++) cellH += rowH[rr];
            // Rettangolo effettivo della cella dopo il gap (metà per lato).
            const cellX = colX[c] + gGap / 2;
            const cellY = rowY[r] + gGap / 2;
            cellW = Math.max(1, cellW - gGap);
            cellH = Math.max(1, cellH - gGap);

            const cellVisible = (() => {
              if (!cellDef) return true;
              if (cellDef.visible_tag && tagValues[cellDef.visible_tag]) {
                const v = tagValues[cellDef.visible_tag].value;
                return typeof v === "boolean" ? v : typeof v === "number" ? v !== 0 : String(v).trim().length > 0;
              }
              return cellDef.visible !== false;
            })();
            if (!cellVisible && !isEditMode) return null;

            const isCellSel = isEditMode && selectedCell?.objectId === obj.id
              && selectedCell.row === r && selectedCell.col === c;

            return (
              <g
                key={key}
                style={{ opacity: !cellVisible && isEditMode ? 0.35 : 1 }}
                onMouseDown={(e) => {
                  if (isEditMode) {
                    e.stopPropagation();
                    // Shift+click on a cell of the already-selected grid
                    // extends the cell selection to a rectangular range
                    // anchored on the previously-selected cell. Does NOT
                    // start an object drag (would be confusing while
                    // building a range).
                    if (e.shiftKey && selectedCell?.objectId === obj.id) {
                      onSelectCellRange?.(obj.id, selectedCell.row, selectedCell.col, r, c);
                      return;
                    }
                    onSelect?.(obj.id, e.shiftKey);
                    if (!e.shiftKey) onStartDrag?.(e, obj);
                    onSelectCell?.(obj.id, r, c);
                  } else if (cellDef?.on_press_fn && onScript) {
                    e.stopPropagation();
                    onScript(cellDef.on_press_fn, {});
                  }
                }}
                onMouseEnter={(e) => {
                  // Shift+drag: primary button held + shift → extend range live
                  if (isEditMode && e.shiftKey && e.buttons === 1 && selectedCell?.objectId === obj.id) {
                    onSelectCellRange?.(obj.id, selectedCell.row, selectedCell.col, r, c);
                  }
                }}
                onMouseUp={(e) => {
                  if (!isEditMode && cellDef?.on_release_fn && onScript) {
                    e.stopPropagation();
                    onScript(cellDef.on_release_fn, {});
                  }
                }}
                onClick={(e) => e.stopPropagation()}
              >
                <rect
                  x={cellX} y={cellY} width={cellW} height={cellH}
                  fill={cellDef?.bg_color ?? "transparent"}
                  stroke={isCellSel ? "#facc15" : cellDef?.border_color ?? (showBorders ? borderColor : "none")}
                  strokeWidth={isCellSel || cellDef?.border_color ? 2 : 1}
                  style={{
                    cursor: isEditMode ? "pointer"
                      : (cellDef?.on_press_fn ? "pointer" : "default"),
                  }}
                />
                {isEditMode && (
                  <rect
                    x={cellX} y={cellY} width={cellW} height={cellH}
                    fill="none"
                    stroke={isCellSel ? "#facc15" : "var(--brand-border, #475569)"}
                    strokeWidth={isCellSel ? 1.5 : 1}
                    strokeDasharray="4 3"
                    opacity={isCellSel ? 0.9 : 0.5}
                    style={{ pointerEvents: "none" }}
                  />
                )}
                {!cellDef?.sub && cellDef?.bg_image && (
                  <ImmagineSvg
                    href={cellDef.bg_image}
                    x={cellX} y={cellY} width={cellW} height={cellH}
                    preserveAspectRatio="xMidYMid slice"
                    style={{ pointerEvents: "none" }}
                  />
                )}
                {cellDef?.sub && renderSubArea(cellDef.sub, cellX, cellY, cellW, cellH, [], r, c, obj.id)}
                {!cellDef?.sub && cellDef?.child && (() => {
                  const child = cellDef.child!;
                  const cw = child.width ?? 100;
                  const ch = child.height ?? 50;
                  const childX = cellX + (cellW - cw) / 2;
                  const childY = cellY + (cellH - ch) / 2;
                  const placed = child.type === "line"
                    ? { ...child, x: childX, y: childY,
                        x2: childX + ((child.x2 ?? child.x + 100) - child.x),
                        y2: childY + ((child.y2 ?? child.y) - child.y) }
                    : { ...child, x: childX, y: childY };
                  const isChildSel = isEditMode
                    && selectedCellChild?.objectId === obj.id
                    && selectedCellChild.row === r
                    && selectedCellChild.col === c;
                  return (
                    <>
                      {/* Child visual — always non-interactive in edit mode */}
                      <g style={{ pointerEvents: isEditMode ? "none" : "auto" }}>
                        <SvgObject
                          obj={placed}
                          objects={objects}
                          tagValues={tagValues}
                          selected={false}
                          isEditMode={false}
                          customSymbols={customSymbols}
                          onWriteTag={onWriteTag}
                          onScript={onScript}
                          onNavigate={onNavigate}
                        />
                      </g>
                      {/* Transparent overlay — enables clicking the child when the cell is already selected */}
                      {isEditMode && isCellSel && (
                        <rect
                          x={childX} y={childY} width={cw} height={ch}
                          fill="transparent"
                          style={{ cursor: "pointer" }}
                          onMouseDown={(e) => {
                            e.stopPropagation();
                            onSelectCellChild?.(obj.id, r, c);
                          }}
                          onClick={(e) => e.stopPropagation()}
                        />
                      )}
                      {/* Teal selection rect around the child when it is the active sub-selection */}
                      {isEditMode && isChildSel && (
                        <rect
                          x={childX - 2} y={childY - 2}
                          width={cw + 4} height={ch + 4}
                          fill="none" stroke="#0d9488"
                          strokeWidth={1.5} strokeDasharray="4 2"
                          style={{ pointerEvents: "none" }}
                        />
                      )}
                    </>
                  );
                })()}
              </g>
            );
          })
        )}

        {/* Multi-cell range overlay — teal dashed rect around the union of
            selected cells. Non-interactive so cells underneath remain clickable. */}
        {isEditMode && selectedCellRange?.objectId === obj.id && (() => {
          const { r1, c1, r2, c2 } = selectedCellRange;
          const safeR1 = Math.max(0, Math.min(nRows - 1, r1));
          const safeR2 = Math.max(0, Math.min(nRows - 1, r2));
          const safeC1 = Math.max(0, Math.min(nCols - 1, c1));
          const safeC2 = Math.max(0, Math.min(nCols - 1, c2));
          const rx = colX[safeC1];
          const ry = rowY[safeR1];
          let rw = 0;
          for (let cc = safeC1; cc <= safeC2; cc++) rw += colW[cc];
          let rh = 0;
          for (let rr = safeR1; rr <= safeR2; rr++) rh += rowH[rr];
          return (
            <rect
              x={rx} y={ry} width={rw} height={rh}
              fill="rgba(20,184,166,0.08)" stroke="#14b8a6"
              strokeWidth={2} strokeDasharray="6 4"
              style={{ pointerEvents: "none" }}
            />
          );
        })()}
      </g>
    );
  }

  // ── IMAGE ───────────────────────────────────────────────────────────────────

  if (obj.type === "image" && !obj.src) {
    // WYSIWYG (2026-08-23): senza src l'oggetto era INVISIBILE e non
    // selezionabile sul canvas (recuperabile solo dalla lista oggetti).
    const w = obj.width ?? 120; const h = obj.height ?? 90;
    return (
      <g onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()} style={{ cursor: editCursor }}>
        {selRect(obj.x, obj.y, w, h)}
        <rect x={obj.x} y={obj.y} width={w} height={h} rx={4}
          fill="rgba(148,163,184,0.06)" stroke={selected ? "#facc15" : "#475569"}
          strokeWidth={selected ? 2 : 1} strokeDasharray="5 3" />
        <text x={obj.x + w / 2} y={obj.y + h / 2 + 4} textAnchor="middle"
          fill="#64748b" fontSize={11} style={{ pointerEvents: "none" }}>
          🖼 {isEditMode ? t("canvas.noImageEmptySrc") : ""}
        </text>
      </g>
    );
  }

  if (obj.type === "image" && obj.src) {
    const w = obj.width ?? 100; const h = obj.height ?? 100;
    // F7.6 — come l'immagine riempie il box. "stretch" resta il default
    // (comportamento storico: deforma per riempire); "contain" la rimpicciolisce
    // dentro il box conservando le proporzioni, "cover" ritaglia.
    const fitAttr = obj.image_fit === "contain" ? "xMidYMid meet"
      : obj.image_fit === "cover" ? "xMidYMid slice"
      : "none";
    return (
      <>
        {selRect(obj.x, obj.y, w, h)}
        {applyTransform(obj, w, h, <>
          {bgLayer(obj.x, obj.y, w, h, 4)}
          <ImmagineSvg href={obj.src} x={obj.x} y={obj.y} width={w} height={h}
            preserveAspectRatio={fitAttr}
            style={{ cursor: editCursor }}
            onMouseDown={handleMouseDown} onClick={(e) => e.stopPropagation()} />
        </>)}
      </>
    );
  }

  // ── Faceplate instance ────────────────────────────────────────────────────
  if (obj.type === "faceplate") {
    const defn = faceplates.find((f) => f.id === obj.faceplate_id);
    const w = obj.width ?? 120;
    const h = obj.height ?? 80;

    if (!defn) {
      // Unknown faceplate — show placeholder
      return (
        <>
          {selRect(obj.x, obj.y, w, h)}
          {/* `transparent` e non `none`: con `none` lo si prendeva solo sul
              tratteggio, e spostarlo era una caccia al pixel (29-10-2026). */}
          <rect x={obj.x} y={obj.y} width={w} height={h}
            fill="transparent" stroke="#f59e0b" strokeWidth={1.5} strokeDasharray="4 2"
            style={{ cursor: editCursor }} onMouseDown={handleMouseDown}
            onClick={(e) => e.stopPropagation()} />
          <text x={obj.x + 4} y={obj.y + 14} fill="#f59e0b" fontSize={11} fontFamily="monospace" style={{ pointerEvents: "none" }}>
            {obj.faceplate_id ?? "faceplate"}
          </text>
        </>
      );
    }

    // I figli coi parametri sostituiti (F6.2: i default della definizione
    // riempiono quelli non forniti) e poi gli override per figlio (F6.4). La
    // stessa funzione della raccolta dei tag, così il filtro di pagina chiede
    // proprio i tag che i figli leggono.
    // How the content follows the box: zoom, stretch or fit, the same on the
    // LVGL viewer (`canvas/faceplateLayout.ts`, 25-11-2026). Stretching is no
    // longer one SVG transform: that deformed the texts.
    const layout = faceplateLayout(obj, w, h, defn ? faceplateDefBBox(defn) : { w, h });
    const figli = figliDelFaceplate(obj, defn).map(layout.child);
    const scaleTf = layout.transform;
    const sfondo = layout.background;

    if (isEditMode) {
      // Edit mode: render the faceplate's own children (the same `figli` as
      // view mode) for a faithful preview — each child shows its own
      // edit-mode rendering, all static, no new polling. Children sit under
      // pointerEvents:none so they never intercept the click; a single
      // transparent hit-rect on top (same size as the faceplate) carries
      // select/drag, with onClick stopPropagation — same pattern as `symbol`/
      // `gauge`'s dedicated hit-area, and the one this block was missing
      // entirely (root cause of "faceplate not selectable from the canvas").
      return (
        <>
          {selRect(obj.x, obj.y, w, h)}
          <g transform={`translate(${obj.x}, ${obj.y})${scaleTf}`} style={{ pointerEvents: "none" }}>
            {/* bgLayer DENTRO il transform: fuori restava alla dimensione del
                box e non seguiva faceplate_scale (in editor lo sfondo non
                combaciava coi figli scalati). */}
            {bgLayer(sfondo.x, sfondo.y, sfondo.w, sfondo.h, 4)}
            {figli.map((resolved, i) => {
              return (
                <SvgObject
                  key={resolved.id ?? i}
                  obj={resolved}
                  objects={objects}
                  tagValues={tagValues}
                  selected={false}
                  /* I figli si disegnano col rendering RUNTIME (come le celle
                     del grid): con isEditMode={true} ognuno aggiungeva il
                     proprio hit-rect e i propri placeholder dentro l'istanza. */
                  isEditMode={false}
                  customSymbols={customSymbols}
                  faceplates={faceplates}
                  onWriteTag={onWriteTag}
                  onScript={onScript}
                  onNavigate={onNavigate}
                />
              );
            })}
          </g>
          <rect x={obj.x} y={obj.y} width={w} height={h}
            fill="transparent"
            style={{ cursor: "move" }} onMouseDown={handleMouseDown}
            onClick={(e) => e.stopPropagation()} />
          <text x={obj.x + 4} y={obj.y + h - 4} fill="#f59e0b" fontSize={9} fontFamily="monospace" style={{ pointerEvents: "none" }}>
            {defn.label}
          </text>
        </>
      );
    }

    // View mode: render child objects with param substitution at (obj.x, obj.y) offset
    return (
      <g transform={`translate(${obj.x}, ${obj.y})${scaleTf}`} style={{ cursor: "default" }}>
        {bgLayer(sfondo.x, sfondo.y, sfondo.w, sfondo.h, 4)}
        {figli.map((resolved, i) => {
          const lucchetto = ruoloCheServe(resolved, ruoloVista, projectTags, projectTypes, projectFunctions);
          return (
            <Fragment key={resolved.id ?? i}>
              <SvgObject
                obj={resolved}
                objects={objects}
                tagValues={tagValues}
                selected={false}
                isEditMode={false}
                customSymbols={customSymbols}
                faceplates={faceplates}
                onWriteTag={onWriteTag}
                onScript={onScript}
                onNavigate={onNavigate}
              />
              {lucchetto && (
                <LucchettoRuolo destra={resolved.x + (resolved.width ?? 100)} alto={resolved.y} ruolo={lucchetto.ruolo} />
              )}
            </Fragment>
          );
        })}
      </g>
    );
  }

  return null;
}
