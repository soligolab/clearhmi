import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { TrendCanvas, resolveSeriesColor, type TrendDateTimeConfig } from "./TrendCanvas";
import { api } from "@/api/client";
import type { TagQuality, TrendSeriesStyle } from "@/types";
import { panelFieldToMs, panelParts } from "@/canvas/panelTime";
import { LIVE_VIEW, applyView, viewRange, type TrendView } from "@/canvas/trendGesture";
import {
  EMPTY_MARKERS, addMarker, choosePair, limitMarkers, maxMarkers as clampMaxMarkers, removeMarker, type MarkerState,
} from "@/canvas/trendMarkers";
import { TrendMeasuresPanel } from "@/canvas/TrendMeasuresPanel";

interface TrendExpandedProps {
  tags: string[];
  windowS: number;
  lineColor?: string;
  yMin?: number;
  yMax?: number;
  pollMs?: number;
  opcuaBackfill?: boolean;
  seriesStyles?: TrendSeriesStyle[];
  /** Il corpo del testo del grafico (21-10-2026): la finestra a tutto schermo
   *  disegna lo stesso grafico, quindi lo stesso corpo. Senza, alzandolo sul
   *  riquadro il testo tornava a 10 appena lo si espandeva. */
  corpo?: number;
  dtDateOrder?: TrendDateTimeConfig["dateOrder"];
  dtSeparator?: TrendDateTimeConfig["separator"];
  dtTimeFormat?: TrendDateTimeConfig["timeFormat"];
  dtShowSeconds?: boolean;
  dtShowYear?: boolean;
  dtTwoLines?: boolean;
  dtAlwaysShowDate?: boolean;
  showThresholds?: boolean;
  warnLow?: number;
  warnHigh?: number;
  alarmLow?: number;
  alarmHigh?: number;
  showAlarmMarkers?: boolean;
  logScale?: boolean;
  yUnit?: string;
  seriesLabels?: string[];
  /** Per trace, the unit and the decimals of the tag for the readings (T3). */
  seriesUnits?: (string | undefined)[];
  seriesDecimals?: (number | undefined)[];
  bgColor?: string;
  bgImage?: string;
  axisColor?: string;
  gridColor?: string;
  /** The grid fields of phase G1, passed to TrendCanvas. */
  gridStyle?: string;
  gridLineWidth?: number;
  gridMajorEvery?: number;
  zeroLine?: boolean;
  /** `trend_button_pct` of the trend: the buttons of the big canvas grow too. */
  buttonPct?: number;
  /** The live quality of each trace, as the trend in the page has it: a Bad
   *  tag says «Dato non valido» here too, in every range (rc.30). */
  liveQualities?: (TagQuality | undefined)[];
  /** `trend_max_markers`: the most measure markers at a time (2..6, default 2). */
  maxMarkers?: number;
  onClose: () => void;
}

type RangePreset = "live" | "1h" | "8h" | "24h" | "7d" | "all" | "custom";

// "all" has no fixed span — its range is resolved from the earliest recorded
// sample (see the effect below), not from `seconds`.
// `label` è il testo così com'è; una `labelKey` lo sostituisce con la voce del catalogo.
const PRESETS: { id: RangePreset; label: string; labelKey?: string; seconds: number | null }[] = [
  { id: "live", label: "Live",  seconds: null },
  { id: "1h",   label: "1h",   seconds: 3600 },
  { id: "8h",   label: "8h",   seconds: 28800 },
  { id: "24h",  label: "24h",  seconds: 86400 },
  { id: "7d",   label: "7d",   seconds: 604800 },
  { id: "all",  label: "all",  labelKey: "trendExpanded.presetAll", seconds: null },
];

export function TrendExpandedModal({
  tags,
  windowS,
  lineColor,
  yMin,
  yMax,
  pollMs,
  opcuaBackfill,
  seriesStyles,
  corpo,
  dtDateOrder,
  dtSeparator,
  dtTimeFormat,
  dtShowSeconds,
  dtShowYear,
  dtTwoLines,
  dtAlwaysShowDate,
  showThresholds,
  warnLow,
  warnHigh,
  alarmLow,
  alarmHigh,
  showAlarmMarkers,
  logScale,
  yUnit,
  seriesLabels,
  seriesUnits,
  seriesDecimals,
  bgColor,
  bgImage,
  axisColor,
  gridColor,
  gridStyle,
  gridLineWidth,
  gridMajorEvery,
  zeroLine,
  buttonPct,
  liveQualities,
  maxMarkers,
  onClose,
}: TrendExpandedProps) {
  const { t } = useTranslation();
  const [preset, setPreset] = useState<RangePreset>("live");
  // What the canvas shows (plan 2026-12-10, T2): the preset gives the window;
  // the view gives the base (live, moved with ◀/▶, or the fixed range of «all»
  // and of «from … to») and the zooms, with ↶ and ⟲ in the canvas.
  const [view, setView] = useState<TrendView>(LIVE_VIEW);
  // Seeded from the persisted per-trace `hidden` flags; toggled at runtime by
  // both the toolbar buttons and legend clicks (single source of truth here).
  const [hiddenIndices, setHiddenIndices] = useState<Set<number>>(
    () => new Set((seriesStyles ?? []).flatMap((s, i) => (s?.hidden ? [i] : [])))
  );
  const [canvasSize, setCanvasSize] = useState({ w: 800, h: 420 });
  // F5.2: selettore data/ora assoluto ("dal … al …") — pseudo-preset custom.
  const [pickerOpen, setPickerOpen] = useState(false);
  // The measure markers (phase T4): a tap on the chart puts one; they take
  // the place of the pinned values window and of the old cursors A/B.
  const [markers, setMarkers] = useState<MarkerState>(EMPTY_MARKERS);
  const markerMax = clampMaxMarkers(maxMarkers);
  const [pickFrom, setPickFrom] = useState("");
  const [pickTo, setPickTo] = useState("");
  const containerRef = useRef<HTMLDivElement>(null);

  // "Tutto": resolved once per selection from the earliest sample across all
  // series (via GET /api/history/:tag/stats), not a fixed span like the other
  // presets — so it needs an async lookup instead of pure now-anchored math.
  // Until it arrives the view stays live.
  const [allLoading, setAllLoading] = useState(false);

  useEffect(() => {
    if (preset !== "all") return;
    let cancelled = false;
    setAllLoading(true);
    Promise.all(tags.filter(Boolean).map((tag) => api.getHistoryStats(tag).catch(() => null)))
      .then((stats) => {
        if (cancelled) return;
        const firstTimestamps = stats
          .map((s) => s?.first_ts)
          .filter((v): v is number => v != null);
        const now = Date.now();
        const fromMs = firstTimestamps.length > 0 ? Math.min(...firstTimestamps) : now;
        setView(applyView(LIVE_VIEW, { op: "fixed", fromMs, toMs: now }, 0, now));
      })
      .finally(() => { if (!cancelled) setAllLoading(false); });
    return () => { cancelled = true; };
  }, [preset, tags.join(",")]);

  // A smaller maximum from the panel of properties drops the oldest markers.
  useEffect(() => { setMarkers((s) => limitMarkers(s, markerMax)); }, [markerMax]);

  // Resize observer to fill modal body.
  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => {
      setCanvasSize({ w: el.clientWidth, h: el.clientHeight });
    });
    ro.observe(el);
    setCanvasSize({ w: el.clientWidth, h: el.clientHeight });
    return () => ro.disconnect();
  }, []);

  // Close on Escape.
  useEffect(() => {
    const handler = (e: KeyboardEvent) => { if (e.key === "Escape") onClose(); };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [onClose]);

  const activePreset = PRESETS.find((p) => p.id === preset);
  const isAll = preset === "all";
  // The window of the canvas: the preset's, or the project's for «Live».
  const canvasWindowS = activePreset?.seconds ?? windowS;
  const canvasWindowMs = canvasWindowS * 1000;
  // What the canvas shows now: the CSV and the «from … to» start from it.
  const shown = viewRange(view, canvasWindowMs, Date.now());

  // ◀/▶ move the window, not a zoom and not a fixed range.
  const backDisabled = view.zooms.length > 0 || view.base.kind === "fixed";
  const forwardDisabled = backDisabled || view.base.kind !== "back";
  const panStep = Math.round(canvasWindowMs * 0.25);

  const panBack = useCallback(() => {
    setView((v) => applyView(v, { op: "stepBack", stepMs: panStep }, canvasWindowMs, Date.now()));
  }, [panStep, canvasWindowMs]);

  const panForward = useCallback(() => {
    setView((v) => applyView(v, { op: "stepForward", stepMs: panStep }, canvasWindowMs, Date.now()));
  }, [panStep, canvasWindowMs]);

  // A change from the canvas: a zoom, ↶, ⟲ or a pan. ⟲ leaves «all» and
  // «from … to», so the presets say «Live» again.
  const onViewChange = (v: TrendView) => {
    setView(v);
    if (v.base.kind !== "fixed" && (preset === "all" || preset === "custom")) setPreset("live");
  };

  const toggleSeries = (idx: number) => {
    setHiddenIndices((prev) => {
      const next = new Set(prev);
      if (next.has(idx)) next.delete(idx); else next.add(idx);
      return next;
    });
  };

  const colors = tags.map((_, i) => resolveSeriesColor(i, lineColor, seriesStyles));

  return (
    <div
      style={{
        position: "fixed", inset: 0, zIndex: 9999,
        background: "rgba(0,0,0,0.75)",
        display: "flex", alignItems: "center", justifyContent: "center",
      }}
      onClick={(e) => { if (e.target === e.currentTarget) onClose(); }}
    >
      <div
        style={{
          background: "#0f172a", border: "1px solid #334155", borderRadius: 8,
          display: "flex", flexDirection: "column",
          width: "min(92vw, 1100px)", height: "min(88vh, 680px)",
          overflow: "hidden",
        }}
      >
        {/* ── Toolbar ── */}
        <div style={{
          display: "flex", alignItems: "center", gap: 6,
          padding: "6px 10px", borderBottom: "1px solid #1e293b",
          flexShrink: 0,
        }}>
          {/* Range presets */}
          <div style={{ display: "flex", gap: 3 }}>
            {PRESETS.map((p) => (
              <button
                key={p.id}
                onClick={() => { setPreset(p.id); setView(LIVE_VIEW); }}
                style={{
                  padding: "2px 8px", fontSize: 11, borderRadius: 4, cursor: "pointer",
                  border: "1px solid",
                  borderColor: preset === p.id ? "#3b82f6" : "#334155",
                  background: preset === p.id ? "#1e3a5f" : "#1e293b",
                  color: preset === p.id ? "#93c5fd" : "#64748b",
                }}
              >
                {p.labelKey ? t(p.labelKey) : p.label}
              </button>
            ))}
            {(preset === "custom" || view.zooms.length > 0) && (
              <span style={{
                padding: "2px 8px", fontSize: 11, borderRadius: 4,
                border: "1px solid #3b82f6", background: "#1e3a5f", color: "#93c5fd",
              }}>
                {t("trendExpanded.selection")}
              </span>
            )}
          </div>

          {/* Pan buttons (disabled with a zoom or a fixed range) */}
          <button
            onClick={panBack}
            disabled={backDisabled}
            title={t("trendExpanded.back")}
            style={{
              padding: "2px 8px", fontSize: 12, borderRadius: 4, cursor: backDisabled ? "default" : "pointer",
              border: "1px solid #334155", background: "#1e293b",
              color: backDisabled ? "#334155" : "#94a3b8",
            }}
          >◀</button>
          <button
            onClick={panForward}
            disabled={forwardDisabled}
            title={t("trendExpanded.forward")}
            style={{
              padding: "2px 8px", fontSize: 12, borderRadius: 4,
              cursor: forwardDisabled ? "default" : "pointer",
              border: "1px solid #334155", background: "#1e293b",
              color: forwardDisabled ? "#334155" : "#94a3b8",
            }}
          >▶</button>

          {/* The traces are toggled in the canvas: the legend, or its button
              that opens the list when the legend is too long (15-12-2026). */}

          {isAll && allLoading && (
            <span style={{ fontSize: 11, color: "#64748b", marginLeft: 6 }}>{t("trendExpanded.loading")}</span>
          )}

          {/* F5.2: range assoluto + export CSV della finestra visibile */}
          <button
            onClick={() => {
              // The fields write the panel's time (`panelTime.ts`), as the axes.
              const toLocal = (ms: number) => {
                const p = panelParts(ms);
                const due = (n: number) => String(n).padStart(2, "0");
                return `${p.anno}-${due(p.mese)}-${due(p.giorno)}T${due(p.ore)}:${due(p.minuti)}`;
              };
              setPickFrom(toLocal(shown.fromMs)); setPickTo(toLocal(shown.toMs));
              setPickerOpen((o) => !o);
            }}
            title={t("trendExpanded.absoluteRangeTitle")}
            style={{
              padding: "2px 8px", fontSize: 12, borderRadius: 4, cursor: "pointer",
              border: "1px solid #334155", background: pickerOpen ? "#1e3a5f" : "#1e293b",
              color: pickerOpen ? "#93c5fd" : "#94a3b8", marginLeft: 8,
            }}
          >📅</button>
          <button
            onClick={() => {
              api.exportHistoryCsv(tags.filter(Boolean), shown.fromMs, shown.toMs);
            }}
            title={t("trendExpanded.exportCsvTitle")}
            style={{
              padding: "2px 8px", fontSize: 12, borderRadius: 4, cursor: "pointer",
              border: "1px solid #334155", background: "#1e293b", color: "#94a3b8",
            }}
          >⬇ CSV</button>
          <button
            onClick={() => {
              const canvas = containerRef.current?.querySelector("canvas");
              if (!canvas) return;
              const a = document.createElement("a");
              a.href = canvas.toDataURL("image/png");
              a.download = `trend-${new Date().toISOString().slice(0, 19).replace(/[:T]/g, "-")}.png`;
              a.click();
            }}
            title={t("trendExpanded.exportPngTitle")}
            style={{
              padding: "2px 8px", fontSize: 12, borderRadius: 4, cursor: "pointer",
              border: "1px solid #334155", background: "#1e293b", color: "#94a3b8",
            }}
          >⬇ PNG</button>
          <div style={{ flex: 1 }} />
          <button
            onClick={onClose}
            style={{
              padding: "2px 8px", fontSize: 13, borderRadius: 4, cursor: "pointer",
              border: "1px solid #334155", background: "#1e293b", color: "#94a3b8",
            }}
          >✕</button>
        </div>

        {/* ── F5.2: pannello intervallo assoluto ── */}
        {pickerOpen && (
          <div style={{ display: "flex", gap: 8, alignItems: "center", padding: "6px 10px",
                        borderBottom: "1px solid #1e293b", flexShrink: 0, fontSize: 12, color: "#94a3b8" }}>
            <span>{t("trendExpanded.from")}</span>
            <input type="datetime-local" value={pickFrom} onChange={(e) => setPickFrom(e.target.value)}
              style={{ background: "#1e293b", color: "#e2e8f0", border: "1px solid #334155", borderRadius: 4, padding: "2px 6px", fontSize: 12 }} />
            <span>{t("trendExpanded.to")}</span>
            <input type="datetime-local" value={pickTo} onChange={(e) => setPickTo(e.target.value)}
              style={{ background: "#1e293b", color: "#e2e8f0", border: "1px solid #334155", borderRadius: 4, padding: "2px 6px", fontSize: 12 }} />
            <button
              onClick={() => {
                const f = panelFieldToMs(pickFrom);
                const t2 = panelFieldToMs(pickTo);
                if (!Number.isFinite(f) || !Number.isFinite(t2) || t2 <= f) return;
                setView(applyView(LIVE_VIEW, { op: "fixed", fromMs: f, toMs: t2 }, 0, 0));
                setPreset("custom");
                setPickerOpen(false);
              }}
              style={{ padding: "2px 10px", fontSize: 12, borderRadius: 4, cursor: "pointer",
                       border: "1px solid #3b82f6", background: "#1e3a5f", color: "#93c5fd" }}
            >{t("trendExpanded.apply")}</button>
          </div>
        )}

        {/* ── Canvas area ── */}
        <div ref={containerRef} style={{ flex: 1, overflow: "hidden" }}>
          <TrendCanvas
            tags={tags}
            liveQualities={liveQualities}
            windowS={canvasWindowS}
            width={canvasSize.w}
            height={canvasSize.h}
            lineColor={lineColor}
            yMin={yMin}
            yMax={yMax}
            pollMs={pollMs}
            opcuaBackfill={opcuaBackfill}
            view={view}
            onViewChange={onViewChange}
            hiddenIndices={hiddenIndices}
            onLegendToggle={toggleSeries}
            seriesStyles={seriesStyles}
            corpo={corpo}
            dtDateOrder={dtDateOrder}
            dtSeparator={dtSeparator}
            dtTimeFormat={dtTimeFormat}
            dtShowSeconds={dtShowSeconds}
            dtShowYear={dtShowYear}
            dtTwoLines={dtTwoLines}
            dtAlwaysShowDate={dtAlwaysShowDate}
            showThresholds={showThresholds}
            warnLow={warnLow}
            warnHigh={warnHigh}
            alarmLow={alarmLow}
            alarmHigh={alarmHigh}
            showAlarmMarkers={showAlarmMarkers}
            logScale={logScale}
            yUnit={yUnit}
            seriesLabels={seriesLabels}
            seriesUnits={seriesUnits}
            seriesDecimals={seriesDecimals}
            markers={markers.markers}
            markerPair={markers}
            onMarkerAdd={(ts) => setMarkers((s) => addMarker(s, ts, markerMax))}
            onMarkerRemove={(n) => setMarkers((s) => removeMarker(s, n))}
            bgColor={bgColor}
            bgImage={bgImage}
            axisColor={axisColor}
            gridColor={gridColor}
            gridStyle={gridStyle}
            gridLineWidth={gridLineWidth}
            gridMajorEvery={gridMajorEvery}
            zeroLine={zeroLine}
            buttonPct={buttonPct}
          />
        </div>
        <TrendMeasuresPanel
          state={markers}
          max={markerMax}
          tags={tags}
          labels={seriesLabels}
          colors={colors}
          units={seriesUnits}
          decimals={seriesDecimals}
          hidden={hiddenIndices}
          onChoose={(side, n) => setMarkers((s) => choosePair(s, side, n))}
          onClear={() => setMarkers(EMPTY_MARKERS)}
        />
      </div>
    </div>
  );
}
