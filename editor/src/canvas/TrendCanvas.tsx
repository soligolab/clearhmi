import { useContext, useEffect, useMemo, useRef, useState } from "react";
import { surfaceIsLight } from "@/theme";
import { DarkPage } from "@/canvas/pageTone";
import { trendInks } from "@/canvas/chartInks";
import { scaricaImmagine, serveScaricare } from "@/canvas/ImmagineSvg";
import { useTranslation } from "react-i18next";
import { api } from "@/api/client";
import { predefinito } from "@/coloriPredefiniti";
import type { AlarmEvent, BucketSample, Sample, TagQuality, TrendSeriesStyle } from "@/types";
import { useLinguaContenuti } from "@/i18n/linguaContenuti";
import { resolveMsg } from "@/i18n/projectI18n";
import { testoSistema } from "@/i18n/testiSistema";
import { useDitoTrattenuto } from "@/canvas/puntatore";
import { TrendSeriesMenu } from "@/canvas/TrendSeriesMenu";
import { panelParts } from "@/canvas/panelTime";
import { formatReading, formatValue as fmtValue } from "@/canvas/trendMeasures";
import { trendGrid, trendOwnAxis, TREND_ZERO_COLOR } from "@/canvas/trendGrid";
import {
  HOLD_MS, IDLE, LIVE_VIEW, applyView, BUTTON_TOP_PX, buttonSide, isLive, legendFits, panDeltaMs, plotTop, step, viewRange,
  type GestureContext, type GestureEffect, type GestureEvent, type GestureState, type Rect,
  type TrendView, type ViewOp,
} from "@/canvas/trendGesture";

/**
 * Multi-tag trend chart on a 2D canvas. Polls GET /api/history/:tag for each
 * series every `pollMs`, re-fits the axes, and redraws.
 *
 * Drawing:
 * - Background frame + grid (4 horizontal divisions).
 * - One line per series in its assigned colour.
 * - Y-axis labels on the right (5 ticks with numeric values).
 * - X-axis labels along the bottom (4 ticks as HH:MM:SS, local time).
 * - Top-left legend listing each tag with its colour swatch.
 * - On mouse hover: crosshair line + per-series value box at the nearest
 *   sample timestamp.
 *
 * Bool samples are coerced to 0/1; strings are parsed to f64 best-effort.
 * Y range: hard `[yMin, yMax]` if both > 0 (config), otherwise autofit.
 */

/** Il tetto al diradamento del polling (28-10-2026). Oltre un minuto un trend
 *  fermo sembra rotto, anche quando la finestra è di trenta giorni. */
const POLL_MAX_MS = 60_000;

/** Ogni quanto ha senso ricaricare un trend largo `larghezzaPx` che mostra
 *  `windowS` secondi (28-10-2026).
 *
 *  Il pavimento resta `pollMs`, che è la richiesta esplicita di chi ha
 *  configurato il widget. Il **soffitto** è il tempo che un pixel rappresenta:
 *  ricaricare più spesso di così ridisegna la stessa identica figura. Su una
 *  finestra di 24 ore larga 600 px un pixel vale 144 secondi, e il `pollMs`
 *  di 2 s chiedeva **settantadue volte** gli stessi dati.
 *
 *  Misurato il 28-10-2026 sul progetto aperto nel cloud: ~17 richieste
 *  `/api/history` al secondo da una sola scheda, alcune da 24 ore di storico,
 *  per sempre. Chrome tiene sei connessioni per host, e quelle raffiche se le
 *  mangiavano — cioè è anche una delle ragioni per cui i WebSocket faticavano.
 *  Piano: docs/archive/2026-10-28-cosa-sta-succedendo-nell-ide.md */
export function periodoPolling(pollMs: number, windowS: number, larghezzaPx: number): number {
  const msPerPixel = (windowS * 1000) / Math.max(120, larghezzaPx);
  return Math.round(Math.min(POLL_MAX_MS, Math.max(pollMs, msPerPixel)));
}

/** Shared with TrendExpanded.tsx so the two views never drift on which
 *  color a given series index gets. */
export const PALETTE = ["#3b82f6", "#22c55e", "#eab308", "#ef4444", "#a855f7", "#06b6d4"];

/** Il colore di un campo del trend quando il progetto non ne dichiara uno: la
 *  tabella condivisa (`coloriPredefiniti.ts`), la stessa che legge il pannello. */
const DEF_TREND = (campo: string): string => predefinito("trend", campo) ?? "#64748b";
/** La cornice del grafico segue `axis_color` se c'è; senza, un tono più scuro
 *  delle etichette (non è un campo: nel pannello non ha un suo selettore). */
const TREND_FRAME_DEFAULT = "#334155";

/** Resolves the display color for series `i`: explicit per-trace style wins,
 *  then `lineColor` for the first series (legacy), then the shared palette. */
export function resolveSeriesColor(i: number, lineColor?: string, seriesStyles?: TrendSeriesStyle[]): string {
  const styleColor = seriesStyles?.[i]?.color;
  if (styleColor) return styleColor;
  if (i === 0 && lineColor) return lineColor;
  return PALETTE[i % PALETTE.length];
}

const DASH_MAP: Record<NonNullable<TrendSeriesStyle["dash"]>, number[]> = {
  solid: [],
  dashed: [6, 3],
  dotted: [1, 3],
};

/** The text colour of the Bad-quality warning (test of the rc.29, 23-11-2026):
 *  neutral, because red belongs to alarms, and brighter than the #475569 of
 *  «waiting for samples», which on the WP630 was barely readable. Same value
 *  as `BAD_QUALITY_COLOR` in the LVGL `trend.rs`. */
export const BAD_QUALITY_COLOR = "#e2e8f0";
/** The measure markers (phase T4): the two of the pair, the others, and the
 *  shade of the interval between the pair. The panel (T5) takes the same. */
export const MARKER_COLOR = "#f59e0b";
export const MARKER_OTHER_COLOR = "#94a3b8";
export const MARKER_SPAN_FILL = "rgba(245, 158, 11, 0.08)";

/** The value a sample contributes to the chart, or null when it has none: not
 *  a number, or recorded with quality Bad (test of the rc.29, 23-11-2026). A
 *  Bad sample used to be drawn as a valid point — `ancora` repeats and extends
 *  it, so a Bad tag looked like a flat line at 0.0. Uncertain stays drawn. */
export function drawableNumber(p: Sample): number | null {
  if (p.quality === "Bad") return null;
  return sampleToNumber(p.value);
}

/** Whether trace `points` shows invalid data now. The live quality decides
 *  when it is known (it is what the operator would read on a value display:
 *  the trend in the page and the "Espandi" modal both pass it); without it —
 *  a tag not yet in the snapshot — the last raw sample does. Buckets carry no
 *  quality and count as Good. */
export function traceIsBad(points: Sample[] | undefined, live: TagQuality | undefined): boolean {
  if (live !== undefined) return live === "Bad";
  const last = points?.[points.length - 1];
  return last?.quality === "Bad";
}

/** True when at least one series has two samples the chart can draw: the
 *  «waiting» / «invalid data» message replaces the chart otherwise. Counted on
 *  drawable samples, not on all of them: an all-Bad series anchored by
 *  `ancora` has two samples and nothing to draw. */
export function hasDrawableData(series: Sample[][]): boolean {
  return series.some((s) => {
    let n = 0;
    for (const p of s) {
      if (drawableNumber(p) !== null && ++n >= 2) return true;
    }
    return false;
  });
}

/** Splits a series into contiguous runs of plottable {x,y} points, breaking
 *  wherever a sample can't be coerced to a number or is Bad (mirrors the old
 *  "pen lifts on null" stroke logic, now shared with fill). */
export function buildRuns(points: Sample[], xAt: (ts: number) => number, yAt: (v: number) => number): { x: number; y: number }[][] {
  const runs: { x: number; y: number }[][] = [];
  let current: { x: number; y: number }[] = [];
  for (const p of points) {
    const n = drawableNumber(p);
    if (n === null) {
      if (current.length) { runs.push(current); current = []; }
      continue;
    }
    current.push({ x: xAt(p.ts_ms), y: yAt(n) });
  }
  if (current.length) runs.push(current);
  return runs;
}

/** Traces `pts` onto the current path starting from a `moveTo` on the first
 *  point. `smooth`: cosmetic corner-rounding via midpoint quadratic curves —
 *  not resampling, doesn't alter recorded values. */
/** What the reading pass needs from the last background pass. */
type BaseFrame = {
  tMin: number;
  tSpan: number;
  /** The pan in progress when the background was drawn. */
  panMs: number | null;
  plotH: number;
  yAtFor: (idx: number) => (v: number) => number;
  /** The current value in the corner: it hides while a reading shows. */
  badge: { text: string; color: string } | null;
};

/** Sizes a canvas for `width`×`height` at `dpr` and clears it. The size is set
 *  only when it changes: setting it reallocates the canvas, on the GPU too. */
function fitCanvas(canvas: HTMLCanvasElement, ctx: CanvasRenderingContext2D, width: number, height: number, dpr: number) {
  const w = Math.round(width * dpr);
  const h = Math.round(height * dpr);
  if (canvas.width !== w) canvas.width = w;
  if (canvas.height !== h) canvas.height = h;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, w, h);
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
}

function tracePoints(ctx: CanvasRenderingContext2D, pts: { x: number; y: number }[], smooth: boolean) {
  ctx.moveTo(pts[0].x, pts[0].y);
  if (!smooth || pts.length < 3) {
    for (let i = 1; i < pts.length; i++) ctx.lineTo(pts[i].x, pts[i].y);
    return;
  }
  for (let i = 1; i < pts.length - 1; i++) {
    const midX = (pts[i].x + pts[i + 1].x) / 2;
    const midY = (pts[i].y + pts[i + 1].y) / 2;
    ctx.quadraticCurveTo(pts[i].x, pts[i].y, midX, midY);
  }
  const last = pts[pts.length - 1];
  ctx.lineTo(last.x, last.y);
}

interface TrendCanvasProps {
  /** Tag IDs to plot. First entry uses lineColor (if given) or the palette. */
  tags: string[];
  windowS: number;
  width: number;
  height: number;
  /** Colour for the first series. Other series fall back to the palette. */
  lineColor?: string;
  yMin?: number;
  yMax?: number;
  pollMs?: number;
  /** When true, the first poll request includes backfill=true to seed the chart
   *  with data from the OPC-UA server's historian (if the tag has an OPC-UA source). */
  opcuaBackfill?: boolean;
  /** What the trend shows (plan 2026-12-10, T2): the live window of `windowS`,
   *  the window moved with ◀/▶, a fixed range, and the zooms on top of them.
   *  When given, the caller owns it (the expanded view, with its presets): the
   *  canvas draws no ◀/▶ of its own and reports each change to `onViewChange`.
   *  When absent, the canvas keeps its own view. Only the live view polls. */
  view?: TrendView;
  onViewChange?: (v: TrendView) => void;
  /** Zoom with a drag, and pan with a drag inside a zoom. Off where the trend
   *  is only read (the trend sections of the phone). `onRangeSelect` or
   *  `onViewChange` turn it on too. */
  zoomable?: boolean;
  /** Indices of series to hide (0-based, parallel to tags). When provided,
   *  visibility is CONTROLLED by the caller: legend clicks report through
   *  `onLegendToggle` and this prop stays the single source of truth (the
   *  "Espandi" modal works this way, its toolbar has its own toggle buttons).
   *  When absent, the canvas keeps its own internal toggle state, seeded from
   *  `seriesStyles[].hidden` (the persisted initial visibility). */
  hiddenIndices?: Set<number>;
  /** Legend-click callback for controlled visibility (see hiddenIndices). */
  onLegendToggle?: (idx: number) => void;
  /** Per-trace style (width/dash/fill/smooth), parallel to tags. */
  seriesStyles?: TrendSeriesStyle[];
  /** Il corpo del testo del grafico (21-10-2026, scelta del maintainer «si
   *  unifica tutto su font_size»): numeri degli assi, etichette del tempo,
   *  legenda e riquadri di lettura. Il predefinito e' il letterale di prima.
   *  La cornice — messaggio «nessun dato», filigrana d'anteprima, lettere dei
   *  cursori — non lo segue: non e' testo dell'utente. */
  corpo?: number;
  /** Told of each new zoom, after the view took it. When the drag also has a
   *  meaningful vertical extent, `yLo`/`yHi` carry the selected value range on
   *  the SHARED scale (own-scale traces keep their autofit — zooming a
   *  per-trace axis has no single answer, so it's deliberately out of scope);
   *  undefined for a mostly-horizontal drag. */
  onRangeSelect?: (fromMs: number, toMs: number, yLo?: number, yHi?: number) => void;
  /** Seconds moved per ◀/▶ click. Defaults to 25% of windowS when omitted. */
  panStepS?: number;
  /** `trend_button_pct`: the side of the buttons in % of the shorter side
   *  (`buttonSide`, 28-48 px). It is also the finger margin on the pinned line. */
  buttonPct?: number;
  /** ⤢ at the right of the buttons: the page opens the expanded view. */
  onExpand?: () => void;
  /** Date/time display config for axis ticks + hover tooltip. Unset fields
   *  fall back to DEFAULT_DT_CONFIG. */
  dtDateOrder?: TrendDateTimeConfig["dateOrder"];
  dtSeparator?: TrendDateTimeConfig["separator"];
  dtTimeFormat?: TrendDateTimeConfig["timeFormat"];
  dtShowSeconds?: boolean;
  dtShowYear?: boolean;
  dtTwoLines?: boolean;
  dtAlwaysShowDate?: boolean;
  /** Dashed horizontal threshold lines on the shared Y scale (amber for warn,
   *  red for alarm) — same convention as the bar chart's bar_show_thresholds.
   *  Not drawn when every trace uses its own scale (thresholds are values on
   *  the shared axis; without it they have no geometric meaning). */
  showThresholds?: boolean;
  warnLow?: number;
  warnHigh?: number;
  alarmLow?: number;
  alarmHigh?: number;
  /** Vertical markers at each alarm activation inside the visible window
   *  (from GET /api/alarms/history). Every alarm of the project, not just
   *  ones bound to the plotted tags — the events journal doesn't carry the
   *  tag, and "what was going on when this fired" is exactly the question a
   *  trend with markers answers. */
  showAlarmMarkers?: boolean;
  /** F5.2x: scala Y logaritmica (solo scala condivisa, richiede dominio > 0). */
  logScale?: boolean;
  /** F5.2x: unità dell'asse Y condiviso (dal tag via F1), mostrata sul tick alto. */
  yUnit?: string;
  /** The measure markers of the expanded view (phase T4 of the trend plan):
   *  with `onMarkerAdd` a tap puts a marker and a tap on one removes it; the
   *  pinned values window is off. The list and the pair live in the parent
   *  (`trendMarkers.ts`). */
  markers?: { n: number; ts: number }[];
  /** The two markers of the measures, «from» and «to»: drawn brighter, with
   *  the interval between them shaded. */
  markerPair?: { from: number | null; to: number | null };
  onMarkerAdd?: (ts: number) => void;
  onMarkerRemove?: (n: number) => void;
  /** Nome per traccia in legenda/tooltip/cursori (fallback: l'id in tags). */
  seriesLabels?: string[];
  /** Per trace, the unit and the decimals of the tag for the readings: the
   *  values window and the current value (phase T3 of the trend plan). */
  seriesUnits?: (string | undefined)[];
  seriesDecimals?: (number | undefined)[];
  /** WYSIWYG editor (2026-08-23): una sola fetch al mount (niente polling);
   *  le serie senza campioni ricevono una sinusoide demo attenuata con
   *  watermark, così assi/scale/stili si vedono sempre. */
  editPreview?: boolean;
  /** Chart background color (replaces the hardcoded slate). */
  bgColor?: string;
  /** Background image URL, drawn above bgColor and below grid/traces.
   *  Loaded through an Image() cache — the 2D canvas has no declarative
   *  <image href> like SVG. */
  bgImage?: string;
  /** Frame + tick-label color (X and shared-Y axis). */
  axisColor?: string;
  /** Grid-lines color. */
  gridColor?: string;
  /** N3: `corner_radius` of the box. Absent or 0: the square box of before.
   *  The canvas is clipped to it and the frame follows it (twin of
   *  `Config::raggio` in `trend.rs`). */
  cornerRadius?: number;
  /** The grid of the bar chart, phase G1 (`trendGrid.ts`): `grid_style`,
   *  `grid_line_width`, `grid_major_every`, `zero_line`. Absent: the lines at
   *  the ticks, 1 px, solid, no zero line. */
  gridStyle?: string;
  gridLineWidth?: number;
  gridMajorEvery?: number;
  zeroLine?: boolean;
  /** Live quality of each trace, parallel to tags (test of the rc.29,
   *  23-11-2026). A Bad trace is marked in the legend and its current-value
   *  badge reads «Invalid data»; with nothing drawable the centre says so.
   *  Pass a stable array: it is a dependency of the draw pass. */
  liveQualities?: (TagQuality | undefined)[];
}

const SMALL_BTN: React.CSSProperties = {
  background: "#1e293b", border: "1px solid #334155",
  color: "#64748b", borderRadius: 3, cursor: "pointer",
  fontSize: 10, padding: "2px 5px", lineHeight: 1.4,
  opacity: 0.7,
};

/** A button of the trend with the side `side` (`buttonSide`): square, or
 *  wider for a text such as «⬇ CSV». The glyph is half the side. */
const sizedBtn = (side: number): React.CSSProperties => ({
  ...SMALL_BTN,
  minWidth: side, height: side, boxSizing: "border-box",
  fontSize: Math.round(side * 0.5), lineHeight: 1, padding: `0 ${Math.round(side * 0.2)}px`,
  display: "inline-flex", alignItems: "center", justifyContent: "center",
});

function sampleToNumber(v: Sample["value"]): number | null {
  if (typeof v === "number")  return Number.isFinite(v) ? v : null;
  if (typeof v === "boolean") return v ? 1 : 0;
  const n = Number(v);
  return Number.isFinite(n) ? n : null;
}

export interface TrendDateTimeConfig {
  dateOrder: "dmy" | "mdy" | "ymd";
  separator: "-" | "/" | ".";
  timeFormat: "24h" | "12h";
  showSeconds: boolean;
  showYear: boolean;
  twoLines: boolean;
  alwaysShowDate: boolean;
}

export const DEFAULT_DT_CONFIG: TrendDateTimeConfig = {
  dateOrder: "dmy",
  separator: "/",
  timeFormat: "24h",
  showSeconds: false,
  showYear: false,
  twoLines: true,
  alwaysShowDate: false,
};

/** Date shown only once the visible range spans more than 24h (unless
 * `alwaysShowDate` forces it) — hovering/reading across a multi-day trend
 * without a date is meaningless (the range can easily cross midnight after
 * the runtime has been up for days), but a same-day trend doesn't need one.
 * Returns one line, or two (`line2` = time) when `twoLines` is set and a
 * date is actually being shown — a single line always covers "time only". */
/** Sinusoidi demo per l'anteprima editor: le serie vuote ricevono una curva
 *  d'esempio (fase/periodo diversi per indice) così assi, scale, colori e
 *  stili configurati si vedono anche senza storico. */
function withDemoFallback(data: Sample[][], fromMs: number, toMs: number): Sample[][] {
  return data.map((serie, idx) => {
    if (serie.length > 0) return serie;
    const N = 60;
    const out: Sample[] = [];
    const mid = 50 + idx * 8;
    const amp = 28 - idx * 4;
    for (let i = 0; i <= N; i++) {
      const ts = fromMs + ((toMs - fromMs) * i) / N;
      const v = mid + amp * Math.sin((i / N) * Math.PI * (3 + idx) + idx * 1.3);
      out.push({ ts_ms: ts, value: Math.round(v * 10) / 10, quality: "Good" });
    }
    return out;
  });
}

function fmtDateTimeParts(ts: number, spanMs: number, cfg: TrendDateTimeConfig): { line1: string; line2?: string } {
  // The panel's time (`panelTime.ts`), as on the LVGL axes (`ora_locale`).
  const p = panelParts(ts);
  const pad = (n: number) => n.toString().padStart(2, "0");

  let hours = p.ore;
  let suffix = "";
  if (cfg.timeFormat === "12h") {
    suffix = hours >= 12 ? " PM" : " AM";
    hours = hours % 12 || 12;
  }
  const hourStr = cfg.timeFormat === "12h" ? hours.toString() : pad(hours);
  const secs = cfg.showSeconds ? `:${pad(p.secondi)}` : "";
  const timeStr = `${hourStr}:${pad(p.minuti)}${secs}${suffix}`;

  const showDate = cfg.alwaysShowDate || spanMs > 86_400_000;
  if (!showDate) return { line1: timeStr };

  const day = pad(p.giorno);
  const month = pad(p.mese);
  const year = p.anno.toString();
  // "ymd" without a year is meaningless — degrades to "mdy" (matches the
  // original compact format's field order when no year is requested).
  const order = cfg.showYear ? cfg.dateOrder : (cfg.dateOrder === "ymd" ? "mdy" : cfg.dateOrder);
  const fields =
    order === "ymd" ? [year, month, day] :
    order === "dmy" ? (cfg.showYear ? [day, month, year] : [day, month]) :
    (cfg.showYear ? [month, day, year] : [month, day]);
  const dateStr = fields.join(cfg.separator);

  return cfg.twoLines ? { line1: dateStr, line2: timeStr } : { line1: `${dateStr} ${timeStr}` };
}

/** Compact "how far back" label for the pan indicator, e.g. "45s", "12m", "2h05m". */
function fmtOffset(ms: number): string {
  const totalMin = Math.round(ms / 60000);
  if (totalMin < 1) return `${Math.round(ms / 1000)}s`;
  if (totalMin < 60) return `${totalMin}m`;
  const h = Math.floor(totalMin / 60);
  const m = totalMin % 60;
  return m === 0 ? `${h}h` : `${h}h${m.toString().padStart(2, "0")}m`;
}

export function TrendCanvas({
  tags,
  windowS,
  width,
  height,
  lineColor,
  yMin,
  yMax,
  pollMs = 2000,
  opcuaBackfill = false,
  view: controlledView,
  onViewChange,
  zoomable = false,
  hiddenIndices,
  onLegendToggle,
  seriesStyles,
  corpo = 10,
  onRangeSelect,
  panStepS,
  buttonPct,
  onExpand,
  dtDateOrder,
  dtSeparator,
  dtTimeFormat,
  dtShowSeconds,
  dtShowYear,
  dtTwoLines,
  dtAlwaysShowDate,
  showThresholds = false,
  warnLow,
  warnHigh,
  alarmLow,
  alarmHigh,
  showAlarmMarkers = false,
  logScale = false,
  yUnit,
  markers,
  markerPair,
  onMarkerAdd,
  onMarkerRemove,
  seriesLabels,
  seriesUnits,
  seriesDecimals,
  editPreview = false,
  bgColor,
  bgImage,
  axisColor,
  gridColor,
  gridStyle,
  gridLineWidth,
  gridMajorEvery,
  zeroLine,
  liveQualities,
  cornerRadius,
}: TrendCanvasProps) {
  const { t } = useTranslation();
  const lingua = useLinguaContenuti();
  const dtConfig: TrendDateTimeConfig = {
    dateOrder: dtDateOrder ?? DEFAULT_DT_CONFIG.dateOrder,
    separator: dtSeparator ?? DEFAULT_DT_CONFIG.separator,
    timeFormat: dtTimeFormat ?? DEFAULT_DT_CONFIG.timeFormat,
    showSeconds: dtShowSeconds ?? DEFAULT_DT_CONFIG.showSeconds,
    showYear: dtShowYear ?? DEFAULT_DT_CONFIG.showYear,
    twoLines: dtTwoLines ?? DEFAULT_DT_CONFIG.twoLines,
    alwaysShowDate: dtAlwaysShowDate ?? DEFAULT_DT_CONFIG.alwaysShowDate,
  };
  // N2: the inks of the texts follow the background of the trend.
  const inkLight = surfaceIsLight(bgColor ?? DEF_TREND("bg_color"), useContext(DarkPage));
  const ink = trendInks(inkLight);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  // The finger stays on the chart (29-11-2026, collaudo on the TC620): without
  // this, Chromium took a drag on a touch panel for a page scroll, the page
  // swipe changed page, and the gesture was cancelled.
  useDitoTrattenuto(canvasRef, !editPreview);
  // The pointer that holds the drag, so the gesture survives a redraw and a
  // finger that leaves the canvas (pointer capture).
  const dragPointerRef = useRef<number | null>(null);
  // The gesture: one state machine with the LVGL panel (`canvas/trendGesture.ts`,
  // plan 2026-12-10, T1). Dragging reads the values, holding still for half a
  // second then dragging selects a zoom, a tap pins the values window.
  const gestureRef = useRef<GestureState>(IDLE);
  const holdTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const stopHoldTimer = () => { if (holdTimerRef.current) { clearTimeout(holdTimerRef.current); holdTimerRef.current = null; } };
  useEffect(() => stopHoldTimer, []);
  // The plot area of the last draw: where a tap pins, and where a pin is clamped.
  const plotRectRef = useRef<Rect>({ x: 0, y: 0, w: 0, h: 0 });
  const [series, setSeries] = useState<Sample[][]>(() => tags.map(() => []));
  // F5.2: banda min/max per serie quando i dati arrivano aggregati a bucket
  // (finestre lunghe). Vuoto = dati raw, nessuna banda.
  const [envelopes, setEnvelopes] = useState<Map<number, BucketSample[]>>(new Map());
  const [alarmEvents, setAlarmEvents] = useState<AlarmEvent[]>([]);
  // Background image cache: one Image() per URL, a tick to redraw on load.
  const bgImgRef = useRef<{ url: string; img: HTMLImageElement | null }>({ url: "", img: null });
  const [bgImgTick, setBgImgTick] = useState(0);
  // The passing reading: the finger that reads, or the mouse hover.
  const [hoverX, setHoverX] = useState<number | null>(null);
  // The pinned values window (10-12-2026, the maintainer: «se premo in un punto
  // si mostra la finestra e rimane in quel punto»): a time, so it moves with
  // the data. The ref is for the event handlers, which run before a render.
  const [pinTs, setPinTsState] = useState<number | null>(null);
  const pinTsRef = useRef<number | null>(null);
  const setPinTs = (ts: number | null) => { pinTsRef.current = ts; setPinTsState(ts); };
  const [dragStartX, setDragStartX] = useState<number | null>(null);
  // The markers for the event handlers: a tap may come before a render.
  const markersMode = onMarkerAdd !== undefined;
  const markersRef = useRef(markers ?? []);
  markersRef.current = markers ?? [];
  const [dragCurX, setDragCurX] = useState<number | null>(null);

  // Uncontrolled trace visibility (compact widget): seeded once from the
  // persisted `seriesStyles[].hidden`, then toggled by legend clicks. When
  // the caller passes `hiddenIndices` (controlled, e.g. the Espandi modal),
  // this state is bypassed entirely.
  const [localHidden, setLocalHidden] = useState<Set<number>>(
    () => new Set((seriesStyles ?? []).flatMap((s, i) => (s?.hidden ? [i] : [])))
  );
  const effHidden = hiddenIndices ?? localHidden;
  // Legend entry hit boxes, rebuilt on every draw (canvas has no DOM to click).
  const legendBoxesRef = useRef<{ x0: number; x1: number; y0: number; y1: number; idx: number }[]>([]);
  const [overLegend, setOverLegend] = useState(false);
  // A legend too long for its row (`legendFits`) is one button that opens the
  // list of the traces (test of the 15-12-2026: 13 traces, the first in view).
  const [legendAsMenu, setLegendAsMenu] = useState(false);
  const [seriesMenuOpen, setSeriesMenuOpen] = useState(false);
  const closeSeriesMenu = useRef(() => setSeriesMenuOpen(false)).current;
  const seriesMenuBtnRef = useRef<HTMLButtonElement | null>(null);
  const buttonsRowRef = useRef<HTMLDivElement | null>(null);
  const badTraceRef = useRef<boolean[]>([]);
  // Vertical drag extent — refs, not state: they only matter at mouse-up (the
  // selection box redraws are already driven by dragCurX's state updates).
  const dragStartYRef = useRef(0);
  const dragCurYRef = useRef(0);
  /** The box takes the values too (`withY` of the machine): without it the
   *  box is as tall as the plot, as the zoom will be. */
  const dragWithYRef = useRef(false);
  // The X of the drag too, for the pointer-up (29-11-2026): a pointer-up that
  // came before the render of the last move read the old state, and the drag
  // became a tap. The states drive the drawing, the refs the gesture.
  const dragStartXRef = useRef<number | null>(null);
  const dragCurXRef = useRef<number | null>(null);
  // Shared-scale mapping captured at the last draw, so mouse-up can invert
  // screen-Y → value without re-deriving the whole domain outside the effect.
  const sharedScaleRef = useRef<{ yLo: number; yHi: number; plotH: number; padTop: number; hasShared: boolean } | null>(null);

  // The view (plan 2026-12-10, T2): the caller's, or the canvas's own. The ref
  // is for the event handlers, which can run before a render.
  const windowMs = windowS * 1000;
  const [ownView, setOwnView] = useState<TrendView>(LIVE_VIEW);
  const view = controlledView ?? ownView;
  const viewRef = useRef<TrendView>(view);
  viewRef.current = view;
  const changeView = (op: ViewOp) => {
    const next = applyView(viewRef.current, op, windowMs, Date.now());
    if (next === viewRef.current) return;
    viewRef.current = next;
    if (onViewChange) onViewChange(next); else setOwnView(next);
  };
  const live = isLive(view);
  // The range of the view without the pan in progress: a new one fetches.
  const committed = viewRange(view, windowMs, 0);
  const rangeKey = live ? "live" : `${committed.fromMs}:${committed.toMs}`;
  // The pan in progress, in ms: drawn at once, fetched at the release.
  const [panPreviewMs, setPanPreviewMsState] = useState<number | null>(null);
  const panPreviewRef = useRef<number | null>(null);
  const setPanPreviewMs = (ms: number | null) => { panPreviewRef.current = ms; setPanPreviewMsState(ms); };
  const canZoom = zoomable || onRangeSelect !== undefined || onViewChange !== undefined;
  const topZoom = view.zooms[view.zooms.length - 1];
  const effYMin = topZoom?.yLo ?? yMin;
  const effYMax = topZoom?.yHi ?? yMax;
  // ◀/▶ of the canvas: only on its own view and without a zoom (the expanded
  // view has them in its toolbar; inside a zoom a drag pans).
  const panEnabled = controlledView === undefined && view.zooms.length === 0;
  /** The side of the buttons: it grows with the trend, for a finger
   *  (collaudo of the dev.42, 11-12-2026; LVGL `pulsanti` the same). */
  const btnSide = buttonSide(width, height, buttonPct);
  const btn = sizedBtn(btnSide);
  const backMs = view.base.kind === "back" ? view.base.backMs : 0;
  const panStep = Math.round((panStepS ?? windowS * 0.25) * 1000);

  const colors = useMemo(
    () => tags.map((_, i) => resolveSeriesColor(i, lineColor, seriesStyles)),
    [tags, lineColor, seriesStyles]
  );

  // Indices of traces with their own dedicated Y-axis (drawn as extra labeled
  // columns on the left instead of sharing the single right-hand axis).
  // Hidden traces don't reserve a column — nothing to label if it's not drawn.
  const ownScaleIndices = useMemo(
    () => tags.map((_, i) => i).filter((i) => seriesStyles?.[i]?.own_scale && !effHidden.has(i)),
    [tags, seriesStyles, effHidden]
  );

  useEffect(() => {
    setSeries(tags.map(() => []));
    if (controlledView === undefined) setOwnView(LIVE_VIEW);
    setPinTs(null);
  }, [tags.join(",")]);

  // A view in the past (moved, fixed or zoomed): fetch once when the range
  // changes. The live view: poll.
  useEffect(() => {
    if (tags.length === 0 || tags.every((t) => !t)) return;
    let cancelled = false;

    const fetch = async (fMs: number, tMs: number, backfill: boolean) => {
      try {
        // F5.2: sopra i 15 minuti di finestra i dati arrivano aggregati
        // (~un bucket per pixel) — prima un trend su 30 giorni scaricava
        // TUTTI i campioni. La linea segue la media, la banda min/max
        // preserva i picchi.
        const spanMs = tMs - fMs;
        const useBuckets = spanMs > 15 * 60_000;
        if (useBuckets) {
          const bucketMs = Math.max(1000, Math.round(spanMs / Math.max(200, width - 60)));
          const data = await Promise.all(
            tags.map((t) =>
              t
                ? api.getHistoryBuckets(t, { fromMs: fMs, toMs: tMs, bucketMs, backfill: backfill || undefined, ancora: true })
                : Promise.resolve([] as BucketSample[])
            )
          );
          if (!cancelled) {
            setSeries(data.map((buckets) => buckets.map((b) => ({
              ts_ms: b.ts_ms + bucketMs / 2, value: b.avg, quality: "Good" as const,
            }))));
            setEnvelopes(new Map(data.map((buckets, i) => [i, buckets])));
          }
        } else {
          const data = await Promise.all(
            tags.map((t) =>
              t
                ? api.getHistory(t, { fromMs: fMs, toMs: tMs, backfill: backfill || undefined, ancora: true })
                : Promise.resolve([] as Sample[])
            )
          );
          if (!cancelled) {
            setSeries(editPreview ? withDemoFallback(data, fMs, tMs) : data);
            setEnvelopes(new Map());
          }
        }
      } catch {
        // Runtime offline or tag missing — keep last data. In anteprima
        // editor, senza runtime, si disegnano comunque le sinusoidi demo.
        if (editPreview && !cancelled) {
          setSeries(withDemoFallback(tags.map(() => []), fMs, tMs));
          setEnvelopes(new Map());
        }
      }
      if (showAlarmMarkers) {
        try {
          const events = await api.getAlarmHistory({ from_ms: fMs, to_ms: tMs, limit: 200 });
          if (!cancelled) setAlarmEvents(events);
        } catch {
          // Journal unavailable (e.g. no store) — markers just don't appear.
        }
      }
    };

    if (!live) {
      fetch(committed.fromMs, committed.toMs, false);
      return () => { cancelled = true; };
    }

    let firstTick = true;
    const tick = async () => {
      const { tMin, tSpan } = getXDomain();
      const backfill = firstTick && opcuaBackfill;
      firstTick = false;
      await fetch(tMin, tMin + tSpan, backfill);
    };
    tick();
    if (editPreview) {
      // WYSIWYG editor: una fetch sola, mai polling durante l'editing.
      return () => { cancelled = true; };
    }
    // A scheda nascosta non si chiede niente: nessuno sta guardando, e la
    // scheda in secondo piano mangiava banda e connessioni come quella davanti.
    // Al ritorno si ricarica subito, così il grafico non è vecchio.
    const tickSeVisibile = () => { if (!document.hidden) void tick(); };
    const alRitorno = () => { if (!document.hidden) void tick(); };
    document.addEventListener("visibilitychange", alRitorno);
    const id = setInterval(tickSeVisibile, periodoPolling(pollMs, windowS, width));
    return () => {
      cancelled = true;
      clearInterval(id);
      document.removeEventListener("visibilitychange", alRitorno);
    };
  }, [tags.join(","), windowS, pollMs, width, opcuaBackfill, rangeKey, showAlarmMarkers, editPreview]);

  // Layout constants for the plot area
  // The row of buttons at the top right (↶ ⟲ «⬇ CSV» ⤢): the plot starts
  // under it, so «⬇ CSV» does not cover the top number of the axis (plan
  // 2026-12-13-quattro-semi-in-una-sessione, part 1). The row counts from the
  // first configured tag, not from the first data, so the plot does not jump.
  const buttonsRow = !!onExpand || tags.some(Boolean);
  const { top: PAD_TOP, legendY: LEGEND_Y } = plotTop(tags.length > 1, buttonsRow, btnSide, corpo);
  const PAD_BOTTOM = 18 + (panEnabled ? 14 : 0); // room for the ◀/▶ pan buttons
  const PAD_LEFT_BASE = 6;
  const OWN_SCALE_COL_W = 40;
  // One extra labeled column per own-scale trace, stacked to the left of the
  // plot — the shared axis keeps its usual spot on the right.
  const PAD_LEFT   = PAD_LEFT_BASE + ownScaleIndices.length * OWN_SCALE_COL_W;
  const PAD_RIGHT  = 48;
  const plotW = width - PAD_LEFT - PAD_RIGHT;

  // X domain (same math as the draw effect below) — exposed at component
  // scope so the drag-to-zoom handler can convert screen-x → timestamp
  // without duplicating/desyncing the logic. The view gives the range; a pan
  // in progress moves it before the release.
  const getXDomain = () => {
    const now = Date.now();
    let v = viewRef.current;
    if (panPreviewRef.current !== null) v = applyView(v, { op: "pan", deltaMs: panPreviewRef.current }, windowMs, now);
    const r = viewRange(v, windowMs, now);
    return { tMin: r.fromMs, tSpan: Math.max(1, r.toMs - r.fromMs) };
  };

  // The canvas is drawn in its own nominal `width`/`height` coordinate space
  // (PAD_LEFT, plotW, xAt(...) are all in that space), but when the synoptic
  // page is rendered at a zoom/fitScale other than 100% (auto-fit, editor
  // zoom), the canvas's on-screen box (getBoundingClientRect) is smaller or
  // larger than that nominal size. Without rescaling, raw client-pixel deltas
  // get plugged into the nominal-space math, and the drag box/crosshair drift
  // away from the actual cursor as soon as the page isn't at exactly 100%.
  const toCanvasX = (e: { clientX: number; currentTarget: HTMLCanvasElement }) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const scale = rect.width > 0 ? width / rect.width : 1;
    return (e.clientX - rect.left) * scale;
  };
  const toCanvasY = (e: { clientY: number; currentTarget: HTMLCanvasElement }) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const scale = rect.height > 0 ? height / rect.height : 1;
    return (e.clientY - rect.top) * scale;
  };

  const hitLegend = (x: number, y: number): number | null => {
    for (const b of legendBoxesRef.current) {
      if (x >= b.x0 && x <= b.x1 && y >= b.y0 && y <= b.y1) return b.idx;
    }
    return null;
  };

  const xToTs = (x: number) => {
    const { tMin, tSpan } = getXDomain();
    return tMin + ((x - PAD_LEFT) / plotW) * tSpan;
  };
  const tsToX = (ts: number) => {
    const { tMin, tSpan } = getXDomain();
    return PAD_LEFT + ((ts - tMin) / tSpan) * plotW;
  };

  const toggleLegend = (idx: number) => {
    if (onLegendToggle) {
      onLegendToggle(idx);
    } else {
      setLocalHidden((prev) => {
        const next = new Set(prev);
        if (next.has(idx)) next.delete(idx); else next.add(idx);
        return next;
      });
    }
  };

  const setSelectBox = (box: { x0: number; y0: number; x1: number; y1: number; withY: boolean } | null) => {
    dragWithYRef.current = box?.withY ?? false;
    dragStartXRef.current = box?.x0 ?? null;
    dragCurXRef.current = box?.x1 ?? null;
    if (box) { dragStartYRef.current = box.y0; dragCurYRef.current = box.y1; }
    setDragStartX(box?.x0 ?? null);
    setDragCurX(box?.x1 ?? null);
  };

  const zoomTo = (x0: number, y0: number, x1: number, y1: number, withY: boolean) => {
    if (!canZoom) return;
    const a = Math.round(xToTs(x0));
    const b = Math.round(xToTs(x1));
    // Y zoom applies to the shared scale only (own-scale traces keep their
    // autofit): the selection box's vertical extent is inverted through the
    // shared mapping captured at the last draw. A mostly-horizontal drag
    // keeps the time-only zoom.
    let selYLo: number | undefined;
    let selYHi: number | undefined;
    const shared = sharedScaleRef.current;
    if (withY && shared && shared.hasShared) {
      const invY = (py: number) =>
        shared.yLo + ((shared.padTop + shared.plotH - py) / shared.plotH) * (shared.yHi - shared.yLo);
      const v1 = invY(y0);
      const v2 = invY(y1);
      selYLo = Math.min(v1, v2);
      selYHi = Math.max(v1, v2);
    }
    const range = { fromMs: Math.min(a, b), toMs: Math.max(a, b), yLo: selYLo, yHi: selYHi };
    changeView({ op: "zoom", range });
    onRangeSelect?.(range.fromMs, range.toMs, selYLo, selYHi);
  };

  // The span of the view without the pan in progress: the pixels of a pan
  // become milliseconds of it.
  const panMs = (dx: number) => {
    const r = viewRange(viewRef.current, windowMs, Date.now());
    return panDeltaMs(dx, plotRectRef.current.w, r.toMs - r.fromMs);
  };

  const applyEffects = (effects: GestureEffect[]) => {
    for (const f of effects) {
      switch (f.type) {
        case "read": setHoverX(f.x); break;
        case "readEnd": setHoverX(null); break;
        case "selectBox": setSelectBox(f); break;
        case "selectEnd": setSelectBox(null); break;
        case "zoom": zoomTo(f.x0, f.y0, f.x1, f.y1, f.withY); break;
        case "pin": setPinTs(xToTs(f.x)); setHoverX(null); break;
        case "unpin": setPinTs(null); break;
        case "legend": toggleLegend(f.index); break;
        // The markers of the expanded view (T4): the parent keeps the list.
        case "marker": onMarkerAdd?.(xToTs(f.x)); break;
        case "markerRemove": {
          const m = markersRef.current[f.index];
          if (m) onMarkerRemove?.(m.n);
          break;
        }
        // The pan inside a zoom (T2): drawn at once, fetched at the release.
        case "panPreview": setPanPreviewMs(panMs(f.dx)); break;
        case "panCommit": {
          const d = panMs(f.dx);
          setPanPreviewMs(null);
          changeView({ op: "pan", deltaMs: d });
          break;
        }
        case "panCancel": setPanPreviewMs(null); break;
        // Buttons are DOM buttons here.
        default: break;
      }
    }
  };

  const gestureContext = (): GestureContext => {
    const plot = plotRectRef.current;
    const pin = pinTsRef.current;
    const pinX = pin === null ? null : tsToX(pin);
    return {
      plot,
      legend: legendBoxesRef.current.map((b) => ({ rect: { x: b.x0, y: b.y0, w: b.x1 - b.x0, h: b.y1 - b.y0 }, index: b.idx })),
      buttons: [],
      pinX: pinX !== null && pinX >= plot.x && pinX <= plot.x + plot.w ? pinX : null,
      markerXs: markersMode ? markersRef.current.map((m) => tsToX(m.ts)) : [],
      markersMode,
      zoomed: viewRef.current.zooms.length > 0,
      panEnabled: canZoom,
      // A finger hits the pinned line within the side of the buttons
      // (collaudo of the dev.42, 11-12-2026); the mouse keeps 10 px.
      fingerMarginPx: btnSide,
    };
  };

  const dispatch = (e: GestureEvent) => {
    const r = step(gestureRef.current, e, gestureContext());
    gestureRef.current = r.state;
    applyEffects(r.effects);
  };

  // The pan between two background passes, in ms of the range start: the
  // same `now` on the two sides, so only the pan counts.
  const panShiftMs = (fromPan: number | null, toPan: number | null) => {
    if ((fromPan ?? 0) === (toPan ?? 0)) return 0;
    const now = Date.now();
    const start = (p: number | null) =>
      viewRange(p === null ? viewRef.current : applyView(viewRef.current, { op: "pan", deltaMs: p }, windowMs, now), windowMs, now).fromMs;
    return start(toPan) - start(fromPan);
  };

  // The background of the chart is drawn once, on a canvas out of the page
  // (plan 2026-12-12, the panel slow on the charts): a move of the finger or of
  // the mouse draws only the reading over a copy of it. Before, every move
  // redrew every trace and band: about 12 500 segments in a 24 h expanded view,
  // sent to the GPU process of the panel at each move.
  const baseRef = useRef<HTMLCanvasElement | null>(null);
  const frameRef = useRef<BaseFrame | null>(null);

  // What the background depends on. The reading pass runs on these too, after
  // the background pass of the same render.
  const baseDeps = [series, envelopes, width, height, colors, effYMin, effYMax, tags.join(","), windowS, view, effHidden, seriesStyles, dtDateOrder, dtSeparator, dtTimeFormat, dtShowSeconds, dtShowYear, dtTwoLines, dtAlwaysShowDate, showThresholds, warnLow, warnHigh, alarmLow, alarmHigh, showAlarmMarkers, alarmEvents, bgColor, bgImage, bgImgTick, axisColor, gridColor, gridStyle, gridLineWidth, gridMajorEvery, zeroLine, logScale, yUnit, markersMode, markers?.map((m) => `${m.n}@${m.ts}`).join(","), markerPair?.from, markerPair?.to, seriesLabels, seriesUnits?.join("|"), seriesDecimals?.join("|"), editPreview, liveQualities, lingua, t, corpo, PAD_TOP, LEGEND_Y, inkLight, cornerRadius];

  // Background pass: runs when the data, the view or a style change.
  useEffect(() => {
    if (!canvasRef.current) return;
    const base = (baseRef.current ??= document.createElement("canvas"));
    const ctx = base.getContext("2d");
    if (!ctx) return;
    fitCanvas(base, ctx, width, height, window.devicePixelRatio || 1);

    // Background + frame
    ctx.fillStyle = bgColor ?? DEF_TREND("bg_color");
    ctx.fillRect(0, 0, width, height);
    if (bgImage) {
      if (bgImgRef.current.url !== bgImage) {
        // New URL: start loading, redraw when ready (the tick in the deps).
        const img = new Image();
        img.onload = () => { bgImgRef.current = { url: bgImage, img }; setBgImgTick((t) => t + 1); };
        img.onerror = () => { bgImgRef.current = { url: bgImage, img: null }; };
        bgImgRef.current = { url: bgImage, img: null };
        // Nel cloud un'immagine del progetto si scarica con la sessione
        // (`ImmagineSvg.tsx`): un `Image()` non manda l'Authorization.
        if (serveScaricare(bgImage)) void scaricaImmagine(bgImage).then((u) => { if (u) img.src = u; });
        else img.src = bgImage;
      } else if (bgImgRef.current.img) {
        ctx.drawImage(bgImgRef.current.img, 0, 0, width, height);
      }
    }
    ctx.strokeStyle = axisColor ?? TREND_FRAME_DEFAULT;
    ctx.lineWidth = 1;
    const raggio = Math.max(0, cornerRadius ?? 0);
    if (raggio > 0 && typeof ctx.roundRect === "function") {
      // N3: the frame follows the rounded corners (`percorso_tondo` on LVGL).
      ctx.beginPath();
      ctx.roundRect(0.5, 0.5, width - 1, height - 1, Math.max(0, raggio - 0.5));
      ctx.stroke();
    } else {
      ctx.strokeRect(0.5, 0.5, width - 1, height - 1);
    }

    // I font del grafico, dal corpo. Col 10 di prima escono le stringhe di
    // prima, carattere per carattere; quello della lettura sta nel suo passo.
    const fontAsse = `${corpo}px ui-monospace, monospace`;
    const fontLegenda = `${corpo}px system-ui, sans-serif, 'HMI Emoji'`;

    // Which traces show invalid data now (test of the rc.29, 23-11-2026): the
    // live quality, not the history — buckets carry no quality, and `ancora`
    // prolongs a Bad sample to now.
    // A window in the past (historical, or panned back) is judged by its own
    // samples, not by how the tag is now (review of the rc.30).
    const inThePast = !live;
    const badTrace = tags.map((_, i) => traceIsBad(series[i], inThePast ? undefined : liveQualities?.[i]));
    const badText = testoSistema("trend_bad_quality", lingua.lang);

    const hasAnyData = hasDrawableData(series);
    if (!hasAnyData) {
      const noTag = tags.length === 0 || tags.every((tag) => !tag);
      const bad = !noTag && badTrace.some(Boolean);
      ctx.fillStyle = bad ? ink.badQuality : "#475569";
      ctx.font = "11px system-ui, sans-serif, 'HMI Emoji'";
      ctx.textAlign = "center";
      // Testo di sistema (30-09-2026): lo scrive il motore dentro la pagina,
      // quindi nella lingua dei contenuti — lo stesso che scrive il pannello LVGL.
      const msg = noTag
        ? testoSistema("trend_nessun_tag", lingua.lang)
        : bad ? badText : testoSistema("trend_in_attesa", lingua.lang);
      ctx.fillText(msg, width / 2, height / 2);
      frameRef.current = null;
      return;
    }

    // X domain: the view, with the pan in progress.
    const { tMin, tSpan } = getXDomain();

    // Y domain: shared scale, computed only from series NOT using their own
    // axis (own-scale traces are excluded so a 0-12 trace can't get squashed
    // by a 230 one sharing the same range, or vice versa).
    let vMin = Number.POSITIVE_INFINITY;
    let vMax = Number.NEGATIVE_INFINITY;
    // Bad samples are not drawn, so they don't stretch the scale either.
    series.forEach((s, idx) => {
      if (ownScaleIndices.includes(idx) || effHidden.has(idx)) return;
      for (const p of s) {
        const n = drawableNumber(p);
        if (n !== null) {
          if (n < vMin) vMin = n;
          if (n > vMax) vMax = n;
        }
      }
    });
    // F5.2: la banda min/max entra nel dominio, o i picchi uscirebbero dal plot.
    envelopes.forEach((buckets, idx) => {
      if (ownScaleIndices.includes(idx) || effHidden.has(idx)) return;
      for (const b of buckets) {
        if (b.min < vMin) vMin = b.min;
        if (b.max > vMax) vMax = b.max;
      }
    });
    const autoFit = !(effYMin !== undefined && effYMax !== undefined && (effYMin !== 0 || effYMax !== 0));
    let yLo = autoFit ? vMin : effYMin!;
    let yHi = autoFit ? vMax : effYMax!;
    if (!Number.isFinite(yLo) || !Number.isFinite(yHi)) { yLo = 0; yHi = 1; }
    if (yLo === yHi) { yLo -= 0.5; yHi += 0.5; }
    const hasSharedSeries = tags.some((_, idx) => !ownScaleIndices.includes(idx) && !effHidden.has(idx));
    // F5.2x: scala log sulla sola scala condivisa; richiede dominio positivo
    // (con lo <= 0 si resta in lineare — un log di zero non esiste).
    const useLog = logScale && yLo > 0 && yHi > yLo;
    // Phase G1 (trendGrid.ts): round numbers. A scale from the values moves
    // out to a multiple of the step; a fixed scale or a Y zoom stays exact.
    const grid = trendGrid({
      lo: yLo, hi: yHi, exact: !autoFit, log: useLog, shared: hasSharedSeries,
      gridStyle, gridWidth: gridLineWidth, gridMajorEvery, zeroLine,
    });
    if (hasSharedSeries && !useLog) { yLo = grid.lo; yHi = grid.hi; }
    const ySpan = Math.max(1e-9, yHi - yLo);

    // Independent domain per own-scale trace: autofit on that trace's own
    // samples only (no y_min/y_max override for these yet — always autofit),
    // with round numbers on its own column since phase G1.
    const ownDomains = new Map<number, { lo: number; hi: number; span: number; ticks: ReturnType<typeof trendOwnAxis>["ticks"] }>();
    for (const idx of ownScaleIndices) {
      let lo = Number.POSITIVE_INFINITY;
      let hi = Number.NEGATIVE_INFINITY;
      for (const p of series[idx] ?? []) {
        const n = drawableNumber(p);
        if (n !== null) {
          if (n < lo) lo = n;
          if (n > hi) hi = n;
        }
      }
      for (const b of envelopes.get(idx) ?? []) {
        if (b.min < lo) lo = b.min;
        if (b.max > hi) hi = b.max;
      }
      if (!Number.isFinite(lo) || !Number.isFinite(hi)) { lo = 0; hi = 1; }
      if (lo === hi) { lo -= 0.5; hi += 0.5; }
      const own = trendOwnAxis(lo, hi);
      ownDomains.set(idx, { lo: own.lo, hi: own.hi, span: Math.max(1e-9, own.hi - own.lo), ticks: own.ticks });
    }

    // X-axis labels may need a second line (date above time) — reserve the
    // extra height only when a date is actually going to be shown this draw
    // (same tSpan-based decision fmtDateTimeParts makes internally).
    const xAxisShowsDate = dtConfig.alwaysShowDate || tSpan > 86_400_000;
    const xAxisLineH = 11;
    const effBottom = PAD_BOTTOM + (xAxisShowsDate && dtConfig.twoLines ? xAxisLineH : 0);

    const plotH = height - PAD_TOP - effBottom;
    const xAt = (ts: number) => PAD_LEFT + ((ts - tMin) / tSpan) * plotW;
    const lLo = useLog ? Math.log10(yLo) : 0;
    const lSpan = useLog ? Math.max(1e-9, Math.log10(yHi) - lLo) : 0;
    const yAt = (v: number) => useLog
      ? PAD_TOP + plotH - ((Math.log10(Math.max(v, yLo)) - lLo) / lSpan) * plotH
      : PAD_TOP + plotH - ((v - yLo) / ySpan) * plotH;
    // Expose the shared mapping to the mouse-up handler (Y zoom inversion) —
    // l'inversione è lineare, quindi con la scala log lo zoom Y è disattivato.
    sharedScaleRef.current = { yLo, yHi, plotH, padTop: PAD_TOP, hasShared: hasSharedSeries && !useLog };
    plotRectRef.current = { x: PAD_LEFT, y: PAD_TOP, w: plotW, h: plotH };
    // Per-series Y mapper: an own-scale trace maps through its own domain,
    // everything else shares `yAt` above.
    const yAtFor = (idx: number) => {
      const dom = ownDomains.get(idx);
      if (!dom) return yAt;
      return (v: number) => PAD_TOP + plotH - ((v - dom.lo) / dom.span) * plotH;
    };

    // ── Grid (phase G1, trendGrid.ts) ──
    // The horizontal lines on the round numbers, the vertical ones on the 4
    // divisions of the time; a minor line has the grid colour at 50 %.
    ctx.strokeStyle = gridColor ?? DEF_TREND("grid_color");
    ctx.lineWidth = grid.width;
    ctx.setLineDash(grid.dash);
    for (const l of grid.horizontal) {
      const y = PAD_TOP + plotH * (1 - l.f);
      ctx.globalAlpha = l.minor ? 0.5 : 1;
      ctx.beginPath();
      ctx.moveTo(PAD_LEFT, y);
      ctx.lineTo(PAD_LEFT + plotW, y);
      ctx.stroke();
    }
    for (const l of grid.vertical) {
      const x = PAD_LEFT + plotW * l.f;
      ctx.globalAlpha = l.minor ? 0.5 : 1;
      ctx.beginPath();
      ctx.moveTo(x, PAD_TOP);
      ctx.lineTo(x, PAD_TOP + plotH);
      ctx.stroke();
    }
    ctx.globalAlpha = 1;
    ctx.setLineDash([]);
    if (grid.zero !== null) {
      const y = PAD_TOP + plotH * (1 - grid.zero);
      ctx.strokeStyle = TREND_ZERO_COLOR;
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(PAD_LEFT, y);
      ctx.lineTo(PAD_LEFT + plotW, y);
      ctx.stroke();
    }

    // ── Y axis labels (right edge, shared scale) ──
    // Skipped when every trace has its own scale — a shared axis nobody uses
    // would just be a confusing, meaningless 0-1 range. The unit goes with
    // the top number. The log scale has no text from trendGrid: fmtValue.
    if (hasSharedSeries) {
      ctx.fillStyle = axisColor ?? (inkLight ? ink.axisLabels : DEF_TREND("axis_color"));
      ctx.font = fontAsse;
      ctx.textAlign = "left";
      ctx.textBaseline = "middle";
      const top = grid.ticks.length - 1;
      grid.ticks.forEach((tk, k) => {
        const y = PAD_TOP + plotH * (1 - tk.f);
        const suffix = k === top && yUnit ? ` ${yUnit}` : "";
        ctx.fillText((tk.text ?? fmtValue(tk.value)) + suffix, PAD_LEFT + plotW + 4, y);
      });
    }

    // ── Y axis labels (left edge, one column per own-scale trace) ──
    // The round numbers of each trace's own domain, at their own heights.
    // Colored to match the trace's line so it's clear which axis belongs to
    // which.
    ctx.font = fontAsse;
    ctx.textAlign = "right";
    ctx.textBaseline = "middle";
    ownScaleIndices.forEach((idx, col) => {
      const dom = ownDomains.get(idx);
      if (!dom) return;
      ctx.fillStyle = colors[idx];
      const xRight = PAD_LEFT_BASE + (col + 1) * OWN_SCALE_COL_W - 4;
      for (const tk of dom.ticks) {
        ctx.fillText(tk.text ?? fmtValue(tk.value), xRight, PAD_TOP + plotH * (1 - tk.f));
      }
    });

    // ── X axis labels (bottom) ──
    // fillStyle set explicitly: the per-trace own-scale columns above leave
    // the context tinted with the last trace's color, and inheriting it here
    // painted the time labels in that color (regression from the own-scale
    // work, caught during the style pass).
    ctx.fillStyle = axisColor ?? (inkLight ? ink.axisLabels : DEF_TREND("axis_color"));
    ctx.textBaseline = "top";
    for (let i = 0; i <= 4; i++) {
      const ts = tMin + (tSpan * i) / 4;
      const x = PAD_LEFT + (plotW * i) / 4;
      // Skip leftmost label if too close to edge
      const align = i === 0 ? "left" : i === 4 ? "right" : "center";
      ctx.textAlign = align as CanvasTextAlign;
      const parts = fmtDateTimeParts(ts, tSpan, dtConfig);
      ctx.fillText(parts.line1, x, PAD_TOP + plotH + 3);
      if (parts.line2) ctx.fillText(parts.line2, x, PAD_TOP + plotH + 3 + xAxisLineH);
    }

    // Everything that belongs to the plot is clipped to it, as on the LVGL
    // panel (trend.rs, the plot mask): a sample just outside the window must
    // not draw over the axes. A pan moves only the pixels of the plot, so a
    // piece left in the margins would stay still under the finger (test of
    // the dev.47 on the TC620, 12-12-2026).
    ctx.save();
    ctx.beginPath();
    ctx.rect(PAD_LEFT, PAD_TOP, plotW, plotH);
    ctx.clip();

    // ── Warn/alarm threshold lines (shared scale only) ──
    // Same colors/dash as the bar chart's bar_show_thresholds. Drawn before
    // the series so the traces stay readable on top of them. Skipped when no
    // trace uses the shared scale: the values would have no axis to belong to.
    if (showThresholds && hasSharedSeries) {
      const thresholdDefs: { v: number | undefined; color: string }[] = [
        { v: warnLow,   color: "#f59e0b" },
        { v: warnHigh,  color: "#f59e0b" },
        { v: alarmLow,  color: "#ef4444" },
        { v: alarmHigh, color: "#ef4444" },
      ];
      ctx.lineWidth = 1;
      ctx.setLineDash([5, 4]);
      for (const t of thresholdDefs) {
        if (t.v === undefined) continue;
        const y = yAt(t.v);
        if (y < PAD_TOP || y > PAD_TOP + plotH) continue; // fuori dal range visibile
        ctx.strokeStyle = t.color;
        ctx.beginPath();
        ctx.moveTo(PAD_LEFT, y);
        ctx.lineTo(PAD_LEFT + plotW, y);
        ctx.stroke();
      }
      ctx.setLineDash([]);
    }

    // ── F5.2: banda min/max (solo dati aggregati) ──
    envelopes.forEach((buckets, idx) => {
      if (buckets.length < 2 || effHidden.has(idx)) return;
      const yFn = yAtFor(idx);
      ctx.fillStyle = colors[idx];
      ctx.globalAlpha = 0.16;
      ctx.beginPath();
      buckets.forEach((b, i) => {
        const x = xAt(b.ts_ms);
        if (i === 0) ctx.moveTo(x, yFn(b.max)); else ctx.lineTo(x, yFn(b.max));
      });
      for (let i = buckets.length - 1; i >= 0; i--) {
        ctx.lineTo(xAt(buckets[i].ts_ms), yFn(buckets[i].min));
      }
      ctx.closePath();
      ctx.fill();
      ctx.globalAlpha = 1;
    });

    // ── Lines (one per series) ──
    series.forEach((points, idx) => {
      if (points.length < 1) return;
      if (effHidden.has(idx)) return;
      const style = seriesStyles?.[idx];
      const color = colors[idx];
      const smooth = style?.smooth ?? false;
      const runs = buildRuns(points, xAt, yAtFor(idx));

      // Area fill under the curve, one closed path per contiguous run —
      // closed down to the plot baseline (yAt(yLo) === PAD_TOP + plotH).
      if (style?.fill) {
        ctx.fillStyle = color;
        ctx.globalAlpha = style.fill_opacity ?? 0.15;
        for (const run of runs) {
          if (run.length < 2) continue;
          ctx.beginPath();
          tracePoints(ctx, run, smooth);
          ctx.lineTo(run[run.length - 1].x, PAD_TOP + plotH);
          ctx.lineTo(run[0].x, PAD_TOP + plotH);
          ctx.closePath();
          ctx.fill();
        }
        ctx.globalAlpha = 1;
      }

      ctx.strokeStyle = color;
      ctx.lineWidth = style?.width ?? 1.5;
      ctx.lineJoin = "round";
      ctx.setLineDash(DASH_MAP[style?.dash ?? "solid"]);
      for (const run of runs) {
        if (run.length < 1) continue;
        ctx.beginPath();
        if (run.length === 1) {
          ctx.moveTo(run[0].x, run[0].y);
          ctx.lineTo(run[0].x, run[0].y);
        } else {
          tracePoints(ctx, run, smooth);
        }
        ctx.stroke();
      }
      ctx.setLineDash([]);
    });

    // ── Alarm activation markers ──
    // Thin dashed verticals + a triangle badge at the top edge, colored by
    // severity. Drawn above the traces: an alarm is an annotation the eye
    // should find, not background decoration.
    if (showAlarmMarkers && alarmEvents.length > 0) {
      const sevColor: Record<string, string> = { Info: "#3b82f6", Warning: "#f59e0b", Critical: "#ef4444" };
      for (const ev of alarmEvents) {
        const ts = ev.ts_activated_ms;
        if (ts < tMin || ts > tMin + tSpan) continue;
        const x = xAt(ts);
        const color = sevColor[ev.severity] ?? "#f59e0b";
        ctx.strokeStyle = color;
        ctx.globalAlpha = 0.55;
        ctx.lineWidth = 1;
        ctx.setLineDash([2, 3]);
        ctx.beginPath();
        ctx.moveTo(x, PAD_TOP);
        ctx.lineTo(x, PAD_TOP + plotH);
        ctx.stroke();
        ctx.setLineDash([]);
        ctx.globalAlpha = 1;
        ctx.fillStyle = color;
        ctx.beginPath();
        ctx.moveTo(x - 4, PAD_TOP);
        ctx.lineTo(x + 4, PAD_TOP);
        ctx.lineTo(x, PAD_TOP + 6);
        ctx.closePath();
        ctx.fill();
      }
    }
    ctx.restore();

    // ── Legend (top-left, when >1 series) ──
    // Each entry's bounding box is recorded so clicks can toggle the trace
    // (canvas text isn't clickable DOM — hit-testing is manual).
    legendBoxesRef.current = [];
    badTraceRef.current = badTrace;
    let legendShown = tags.length > 1;
    if (legendShown) {
      ctx.font = fontLegenda;
      // The row goes from the left edge to the buttons (DOM, measured).
      const rowW = buttonsRowRef.current?.offsetWidth ?? 0;
      const available = width - (PAD_LEFT + 2) - (rowW > 0 ? rowW + 4 + 8 : 4);
      const widths = tags.flatMap((tg, idx) => {
        if (!tg) return [];
        const w = ctx.measureText(seriesLabels?.[idx] ?? tg).width;
        return [badTrace[idx] ? w + 4 + ctx.measureText(`(${badText})`).width : w];
      });
      legendShown = legendFits(widths, available);
    }
    const asMenu = tags.length > 1 && !legendShown;
    setLegendAsMenu((v) => (v === asMenu ? v : asMenu));
    if (legendShown) {
      ctx.textBaseline = "middle";
      ctx.textAlign = "left";
      let cx = PAD_LEFT + 2;
      const cy = LEGEND_Y;
      tags.forEach((t, idx) => {
        if (!t) return;
        const name = seriesLabels?.[idx] ?? t;
        const hidden = effHidden.has(idx);
        ctx.fillStyle = hidden ? ink.legendHiddenSwatch : colors[idx];
        ctx.fillRect(cx, cy - 4, 8, 8);
        ctx.fillStyle = hidden ? ink.legendHiddenText : ink.legendText;
        ctx.fillText(name, cx + 12, cy);
        let w = ctx.measureText(name).width;
        // A Bad trace says so next to its name; the other traces keep their
        // colours (test of the rc.29, 23-11-2026).
        if (badTrace[idx]) {
          const mark = `(${badText})`;
          ctx.fillStyle = ink.badQuality;
          ctx.fillText(mark, cx + 12 + w + 4, cy);
          w += 4 + ctx.measureText(mark).width;
        }
        legendBoxesRef.current.push({ x0: cx, x1: cx + 12 + w, y0: cy - 7, y1: cy + 7, idx });
        cx += 12 + w + 12;
      });
    }

    // WYSIWYG: watermark anteprima (i dati potrebbero essere sinusoidi demo)
    if (editPreview) {
      ctx.fillStyle = ink.watermark;
      ctx.font = "italic 10px sans-serif";
      ctx.textAlign = "right";
      ctx.textBaseline = "bottom";
      ctx.fillText("anteprima", PAD_LEFT + plotW - 4, PAD_TOP + plotH - 4);
    }

    // ── The measure markers of the expanded view (phase T4) ──
    // The two markers of the pair are amber, the others grey; the interval of
    // the measures is shaded. The values are in the table under the chart.
    if (markersMode && markers && markers.length > 0) {
      const a = markers.find((m) => m.n === markerPair?.from);
      const b = markers.find((m) => m.n === markerPair?.to);
      if (a && b && a.n !== b.n) {
        const x0 = Math.max(PAD_LEFT, Math.min(xAt(a.ts), xAt(b.ts)));
        const x1 = Math.min(PAD_LEFT + plotW, Math.max(xAt(a.ts), xAt(b.ts)));
        if (x1 > x0) {
          ctx.fillStyle = MARKER_SPAN_FILL;
          ctx.fillRect(x0, PAD_TOP, x1 - x0, plotH);
        }
      }
      ctx.font = `bold ${corpo}px ui-monospace, monospace`;
      ctx.textAlign = "center";
      ctx.textBaseline = "top";
      for (const m of markers) {
        const x = xAt(m.ts);
        if (x < PAD_LEFT || x > PAD_LEFT + plotW) continue;
        const color = m.n === a?.n || m.n === b?.n ? MARKER_COLOR : MARKER_OTHER_COLOR;
        ctx.strokeStyle = color;
        ctx.lineWidth = 1;
        ctx.setLineDash([5, 3]);
        ctx.beginPath();
        ctx.moveTo(x, PAD_TOP);
        ctx.lineTo(x, PAD_TOP + plotH);
        ctx.stroke();
        ctx.setLineDash([]);
        const label = `M${m.n}`;
        const w = ctx.measureText(label).width + 6;
        ctx.fillStyle = "rgba(15, 23, 42, 0.88)";
        ctx.fillRect(x - w / 2, PAD_TOP + 1, w, corpo + 4);
        ctx.fillStyle = color;
        ctx.fillText(label, x, PAD_TOP + 3);
      }
      ctx.textBaseline = "alphabetic";
    }

    // ── Current-value badge (top-right corner of plot area), drawn by the
    // reading pass: it hides while a reading shows. A Bad trace shows the
    // warning in place of its number (test of the rc.29, 23-11-2026): with
    // buckets the line is still drawn, and this is the sign.
    let badge: BaseFrame["badge"] = null;
    {
      const last = series.map((s) => s[s.length - 1]).filter(Boolean);
      const lastN = last.length === 1 ? drawableNumber(last[0]) : null;
      if (tags.length === 1 && (badTrace[0] || lastN !== null)) {
        badge = badTrace[0]
          ? { text: badText, color: ink.badQuality }
          : { text: formatReading(lastN!, seriesDecimals?.[0], seriesUnits?.[0]), color: ink.badge };
      }
    }
    frameRef.current = { tMin, tSpan, panMs: panPreviewRef.current, plotH, yAtFor, badge };
  }, baseDeps);

  // Reading pass: a copy of the background, then what follows the pointer —
  // the zoom box, the reading (passing or pinned) and the current value.
  useEffect(() => {
    const canvas = canvasRef.current;
    const base = baseRef.current;
    if (!canvas || !base) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const dpr = window.devicePixelRatio || 1;
    fitCanvas(canvas, ctx, width, height, dpr);
    const frame = frameRef.current;
    const plot = plotRectRef.current;
    // A pan in progress moves the pixels of the plot; the data and the time
    // labels come at the release, as on the LVGL panel (plan 2026-12-10, T2).
    const shiftMs = frame ? panShiftMs(frame.panMs, panPreviewMs) : 0;
    const shiftPx = frame && shiftMs !== 0 ? -(shiftMs / frame.tSpan) * plot.w : 0;
    ctx.drawImage(base, 0, 0, width, height);
    if (shiftPx !== 0) {
      ctx.save();
      ctx.beginPath();
      ctx.rect(plot.x, plot.y, plot.w, plot.h);
      ctx.clip();
      ctx.fillStyle = bgColor ?? DEF_TREND("bg_color");
      ctx.fillRect(plot.x, plot.y, plot.w, plot.h);
      ctx.drawImage(base, plot.x * dpr, plot.y * dpr, plot.w * dpr, plot.h * dpr, plot.x + shiftPx, plot.y, plot.w, plot.h);
      ctx.restore();
    }
    if (!frame) return;
    const tMin = frame.tMin + shiftMs;
    const { tSpan, plotH, yAtFor } = frame;
    const xAt = (ts: number) => PAD_LEFT + ((ts - tMin) / tSpan) * plotW;
    const fontLettura = `${corpo + 1}px ui-monospace, monospace`;

    // ── Drag-to-zoom selection rectangle (2D: time + shared-scale Y) ──
    if (dragStartX !== null && dragCurX !== null) {
      const x0 = Math.max(PAD_LEFT, Math.min(dragStartX, dragCurX));
      const x1 = Math.min(PAD_LEFT + plotW, Math.max(dragStartX, dragCurX));
      // The vertical extent collapses to the full plot height while the box
      // is not tall enough: the machine says so (`withY`), with the same rule
      // as the zoom at the release, so the preview never promises a Y zoom
      // that won't happen (for a finger: a quarter of the plot).
      const rawY0 = Math.min(dragStartYRef.current, dragCurYRef.current);
      const rawY1 = Math.max(dragStartYRef.current, dragCurYRef.current);
      const dyBigEnough = dragWithYRef.current;
      const y0 = dyBigEnough ? Math.max(PAD_TOP, rawY0) : PAD_TOP;
      const y1 = dyBigEnough ? Math.min(PAD_TOP + plotH, rawY1) : PAD_TOP + plotH;
      if (x1 > x0 && y1 > y0) {
        ctx.fillStyle = "rgba(59,130,246,0.18)";
        ctx.fillRect(x0, y0, x1 - x0, y1 - y0);
        ctx.strokeStyle = "#3b82f6";
        ctx.strokeRect(x0 + 0.5, y0 + 0.5, x1 - x0 - 1, y1 - y0 - 1);
      }
    }

    // ── Reading: crosshair + per-series values ──
    // The passing reading (finger or hover) wins; without it, the pinned
    // window, with a solid line so it reads as fixed.
    // In markers mode one marker alone shows the values at its time, as the
    // pinned window does; with two the measures panel takes over.
    const fixedTs = pinTs ?? (markersMode && markers && markers.length === 1 ? markers[0].ts : null);
    const pinX = fixedTs !== null ? xAt(fixedTs) : null;
    const readX = hoverX ?? pinX;
    const pinned = hoverX === null && pinX !== null;
    const readingShown = readX !== null && readX >= PAD_LEFT && readX <= PAD_LEFT + plotW;
    if (readingShown) {
      const hoverX = readX;
      // Vertical crosshair
      ctx.strokeStyle = pinned ? "#94a3b8" : "#475569";
      ctx.setLineDash(pinned ? [] : [3, 3]);
      ctx.beginPath();
      ctx.moveTo(hoverX, PAD_TOP);
      ctx.lineTo(hoverX, PAD_TOP + plotH);
      ctx.stroke();
      ctx.setLineDash([]);

      const tsAtHover = pinned ? fixedTs! : tMin + ((hoverX - PAD_LEFT) / plotW) * tSpan;

      // For each series, snap to the nearest sample
      const hits: { idx: number; tag: string; color: string; value: number; y: number }[] = [];
      series.forEach((points, idx) => {
        if (!points.length) return;
        if (effHidden.has(idx)) return;
        let best: Sample | null = null;
        let bestDt = Infinity;
        for (const p of points) {
          const dt = Math.abs(p.ts_ms - tsAtHover);
          if (dt < bestDt) { bestDt = dt; best = p; }
        }
        if (!best) return;
        // Over a Bad stretch the line is broken: no reading either.
        const n = drawableNumber(best);
        if (n === null) return;
        const y = yAtFor(idx)(n);
        hits.push({ idx, tag: seriesLabels?.[idx] ?? tags[idx] ?? "", color: colors[idx], value: n, y });
        // Dot on the sample
        ctx.fillStyle = colors[idx];
        ctx.beginPath();
        ctx.arc(xAt(best.ts_ms), y, 3, 0, Math.PI * 2);
        ctx.fill();
      });

      // Tooltip box
      if (hits.length > 0) {
        ctx.font = fontLettura;
        const tsParts = fmtDateTimeParts(tsAtHover, tSpan, dtConfig);
        const tsLines = tsParts.line2 ? [tsParts.line1, tsParts.line2] : [tsParts.line1];
        const sevColor: Record<string, string> = { Info: "#3b82f6", Warning: "#f59e0b", Critical: "#ef4444" };
        const nearbyAlarms = showAlarmMarkers
          ? alarmEvents.filter((ev) => Math.abs(xAt(ev.ts_activated_ms) - hoverX) < 5)
          : [];
        const entries: { text: string; color: string }[] = [
          ...tsLines.map((l) => ({ text: l, color: "#94a3b8" })),
          ...hits.map((h) => ({ text: `${h.tag}: ${formatReading(h.value, seriesDecimals?.[h.idx], seriesUnits?.[h.idx])}`, color: h.color })),
          // Il messaggio dell'evento può essere un token: il marker sul trend
          // è testo che l'operatore legge come ogni altro.
          ...nearbyAlarms.map((ev) => ({ text: `⚠ ${resolveMsg(ev.alarm_message, lingua.lang, lingua.table)}`, color: sevColor[ev.severity] ?? "#f59e0b" })),
        ];
        const lineH = 14;
        const boxW = Math.max(...entries.map((e) => ctx.measureText(e.text).width)) + 16;
        const boxH = entries.length * lineH + 8;
        // Place to the right of the cursor unless we'd clip
        let bx = hoverX + 8;
        if (bx + boxW > PAD_LEFT + plotW) bx = hoverX - boxW - 8;
        const by = Math.max(PAD_TOP + 2, Math.min(PAD_TOP + plotH - boxH - 2, PAD_TOP + 8));
        ctx.fillStyle = "#0f172aee";
        ctx.strokeStyle = "#334155";
        ctx.fillRect(bx, by, boxW, boxH);
        ctx.strokeRect(bx + 0.5, by + 0.5, boxW - 1, boxH - 1);
        ctx.textAlign = "left";
        ctx.textBaseline = "top";
        entries.forEach((entry, i) => {
          ctx.fillStyle = entry.color;
          ctx.fillText(entry.text, bx + 8, by + 4 + i * lineH);
        });
      }
    }

    // ── Current-value badge (top-right corner of plot area) ──
    if (!readingShown && frame.badge) {
      ctx.fillStyle = frame.badge.color;
      ctx.font = fontLettura;
      ctx.textAlign = "right";
      ctx.textBaseline = "top";
      ctx.fillText(frame.badge.text, PAD_LEFT + plotW - 4, PAD_TOP + 4);
    }
  }, [...baseDeps, hoverX, pinTs, dragStartX, dragCurX, panPreviewMs]);

  const hasSeries = series.some((s) => s.length > 0);
  const seriesEntries = tags.flatMap((tg, idx) => (tg ? [{
    index: idx,
    name: seriesLabels?.[idx] ?? tg,
    color: colors[idx],
    hidden: effHidden.has(idx),
    bad: badTraceRef.current[idx] ? testoSistema("trend_bad_quality", lingua.lang) : undefined,
  }] : []));

  return (
    <div style={{ position: "relative", width, height, display: "block" }} data-gesto-proprio="">
      <canvas
        ref={canvasRef}
        style={{ width, height, display: "block", touchAction: "none", cursor: overLegend ? "pointer" : onRangeSelect ? "crosshair" : "default",
          // N3: the rounded corners cut the canvas (clip_corner on LVGL).
          borderRadius: cornerRadius && cornerRadius > 0 ? cornerRadius : undefined }}
        // Pointer events, not mouse events (29-11-2026): mouse, finger and pen
        // with one code, as the slider (`canvas/puntatore.ts`). On a touch
        // panel a finger drag gave no mouse events: the drag-to-zoom did not
        // start, and the page swipe changed page under it.
        onPointerDown={(e) => {
          if (e.pointerType === "mouse" && e.button !== 0) return;
          e.stopPropagation();
          dragPointerRef.current = e.pointerId;
          try { e.currentTarget.setPointerCapture(e.pointerId); } catch { /* jsdom */ }
          const kind = e.pointerType === "mouse" ? "mouse" : "finger";
          const t0 = Date.now();
          dispatch({ type: "down", x: toCanvasX(e), y: toCanvasY(e), t: t0, kind, shift: e.shiftKey });
          // A finger held still for half a second selects a zoom, even
          // without moving: the machine hears the time from this timer.
          stopHoldTimer();
          if (kind === "finger") {
            holdTimerRef.current = setTimeout(() => {
              holdTimerRef.current = null;
              dispatch({ type: "tick", t: Math.max(Date.now(), t0 + HOLD_MS) });
            }, HOLD_MS);
          }
        }}
        onPointerMove={(e) => {
          const x = toCanvasX(e);
          const y = toCanvasY(e);
          if (dragPointerRef.current === e.pointerId) dispatch({ type: "move", x, y, t: Date.now() });
          // The mouse hover reads too, but not over a pinned window: the
          // window stays where it was pinned until the next click.
          if (e.pointerType === "mouse") setHoverX(pinTsRef.current === null ? x : null);
          setOverLegend(hitLegend(x, y) !== null);
        }}
        onPointerUp={(e) => {
          if (dragPointerRef.current !== e.pointerId) return;
          dragPointerRef.current = null;
          stopHoldTimer();
          dispatch({ type: "up", x: toCanvasX(e), y: toCanvasY(e), t: Date.now() });
        }}
        onPointerCancel={(e) => {
          if (dragPointerRef.current !== e.pointerId) return;
          dragPointerRef.current = null;
          stopHoldTimer();
          dispatch({ type: "cancel" });
        }}
        onPointerLeave={() => {
          // With the capture a drag in progress does not leave: only the hover goes.
          if (dragPointerRef.current !== null) return;
          setHoverX(null); setOverLegend(false);
        }}
      />
      {(hasSeries || onExpand) && (
        <div ref={buttonsRowRef} style={{ position: "absolute", top: BUTTON_TOP_PX, right: 4, display: "flex", gap: 4 }}>
          {/* ↶ goes back to the zoom before; ⟲ goes back to the live window,
              and clears ◀/▶ too (plan 2026-12-10, T2). */}
          {hasSeries && view.zooms.length > 0 && (
            <button
              title={t("trendCanvas.zoomBack")}
              onClick={() => changeView({ op: "zoomBack" })}
              style={btn}
              onMouseEnter={(e) => (e.currentTarget.style.opacity = "1")}
              onMouseLeave={(e) => (e.currentTarget.style.opacity = "0.7")}
            >
              ↶
            </button>
          )}
          {hasSeries && !live && (
            <button
              title={t("trendCanvas.resetView")}
              onClick={() => changeView({ op: "reset" })}
              style={btn}
              onMouseEnter={(e) => (e.currentTarget.style.opacity = "1")}
              onMouseLeave={(e) => (e.currentTarget.style.opacity = "0.7")}
            >
              ⟲
            </button>
          )}
          {hasSeries && (
            <button
              title={t("trendCanvas.downloadCsv")}
              onClick={() => {
                const { tMin, tSpan } = getXDomain();
                api.exportHistoryCsv(tags.filter(Boolean), tMin, tMin + tSpan);
              }}
              style={{ ...btn, fontSize: Math.round(btnSide * 0.4) }}
              onMouseEnter={(e) => (e.currentTarget.style.opacity = "1")}
              onMouseLeave={(e) => (e.currentTarget.style.opacity = "0.7")}
            >
              ⬇ CSV
            </button>
          )}
          {/* ⤢ in the same row, as on LVGL: until the dev.42 the page drew it
              in SVG over the corner, on top of «⬇ CSV». */}
          {onExpand && (
            <button
              title={t("canvas.espandiTrend")}
              onClick={(e) => { e.stopPropagation(); onExpand(); }}
              style={btn}
              onMouseEnter={(e) => (e.currentTarget.style.opacity = "1")}
              onMouseLeave={(e) => (e.currentTarget.style.opacity = "0.7")}
            >
              ⤢
            </button>
          )}
        </div>
      )}
      {legendAsMenu && (
        <button
          ref={seriesMenuBtnRef}
          data-testid="trend-series-menu-button"
          title={t("trendCanvas.seriesMenuTitle")}
          onClick={(e) => { e.stopPropagation(); setSeriesMenuOpen((o) => !o); }}
          style={{
            ...btn, position: "absolute", top: BUTTON_TOP_PX, left: PAD_LEFT + 2,
            fontSize: Math.round(btnSide * 0.4), color: "#cbd5e1", opacity: 1, whiteSpace: "nowrap",
          }}
        >
          {t("trendCanvas.seriesMenu", { shown: seriesEntries.filter((e) => !e.hidden).length, total: seriesEntries.length })} ▾
        </button>
      )}
      {legendAsMenu && seriesMenuOpen && (
        <TrendSeriesMenu
          anchor={seriesMenuBtnRef}
          entries={seriesEntries}
          onToggle={toggleLegend}
          onAll={() => seriesEntries.forEach((e) => { if (e.hidden) toggleLegend(e.index); })}
          onNone={() => seriesEntries.forEach((e) => { if (!e.hidden) toggleLegend(e.index); })}
          onClose={closeSeriesMenu}
          allText={t("trendCanvas.seriesAll")}
          noneText={t("trendCanvas.seriesNone")}
        />
      )}
      {panEnabled && (
        <>
          <button
            title={t("trendCanvas.panBack")}
            onClick={() => changeView({ op: "stepBack", stepMs: panStep })}
            style={{ ...btn, position: "absolute", bottom: 4, left: 4 }}
            onMouseEnter={(e) => (e.currentTarget.style.opacity = "1")}
            onMouseLeave={(e) => (e.currentTarget.style.opacity = "0.7")}
          >
            ◀
          </button>
          {backMs !== 0 && (
            <span
              style={{
                position: "absolute", bottom: 4, left: "50%", transform: "translateX(-50%)",
                color: "#64748b", fontSize: 10, background: "#1e293bcc",
                borderRadius: 3, padding: "0 5px", lineHeight: `${btnSide}px`, pointerEvents: "none",
              }}
            >
              -{fmtOffset(backMs)}
            </span>
          )}
          <button
            title={t("trendCanvas.panForward")}
            onClick={() => changeView({ op: "stepForward", stepMs: panStep })}
            disabled={backMs === 0}
            style={{
              ...btn, position: "absolute", bottom: 4, right: 4,
              color: backMs === 0 ? "#334155" : "#64748b",
              cursor: backMs === 0 ? "default" : "pointer",
              opacity: backMs === 0 ? 0.4 : 0.7,
            }}
            onMouseEnter={(e) => { if (backMs !== 0) e.currentTarget.style.opacity = "1"; }}
            onMouseLeave={(e) => { if (backMs !== 0) e.currentTarget.style.opacity = "0.7"; }}
          >
            ▶
          </button>
        </>
      )}
    </div>
  );
}
