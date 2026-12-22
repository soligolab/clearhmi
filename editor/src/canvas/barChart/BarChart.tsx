// The bar chart of the web, drawn from the shared layout (`barLayout.ts`,
// phase B1 of the plan docs/plans/2026-12-10-grafici-trend-e-barre.md). The
// frame, the selection and the mouse stay in `SvgCanvas.tsx`; here only what
// is inside the frame. The LVGL panel draws the same layout (`barre.rs`).
//
// Phase B5: a tap on a legend entry hides or shows its bar, in the viewer
// only and without saving. The state lives here, one per chart on the page.
//
// Phase B6: the quality of each bar (`unknownSeries`), the colour of the
// negative values, the track. In the editor the quality shows only with
// «Anteprima effetti» (UI rule 1), as the Bad cells of a table.
import { useContext, useEffect, useState, type CSSProperties } from "react";
import { surfaceIsLight } from "@/theme";
import { DarkPage } from "@/canvas/pageTone";
import { barInks } from "@/canvas/chartInks";
import type { SynopticObject, TagState } from "@/types";
import { PALETTE } from "@/canvas/TrendCanvas";
import { maiRicevuto } from "@/canvas/maiRicevuto";
import { measureSynopticText } from "@/canvas/textWidth";
import { barLayout, type BarLayout, type BarLayoutInput, type BarText, type Line } from "./barLayout";

/** The colours of the chart. The panel has the same in `barre.rs`. */
export const BAR_COLORS = {
  axis: "#334155",
  grid: "#1e293b",
  tick: "#64748b",
  label: "#94a3b8",
  value: "#e2e8f0",
  onBar: "#0f172a",
  warn: "#f59e0b",
  alarm: "#ef4444",
  /** A hidden series (phase B5): its swatch and its texts in the legend. */
  hiddenSwatch: "#334155",
  hiddenText: "#475569",
  /** A value not known (phase B6): the bar, its dashed border and «?». */
  unknownFill: "#64748b",
  unknownStroke: "#94a3b8",
  unknownText: "#94a3b8",
} as const;

/** The track of a bar (`bar_track`, phase B6): the colour of the series at
 *  this opacity. The fill of a bar not known has the same. */
export const BAR_TRACK_OPACITY = 0.15;

/** The series whose value is not known (phase B6): Bad or never received
 *  (not with `bad_value_style: "none"`), or older than `stale_after_s`. A
 *  series without a tag, or with a tag that has no state, is drawn as before.
 *  A time of 0 is not known, so it is not old: as `stantio` on the panel
 *  (`effects.rs`). Twin of `serie_ignote` in `lvgl_render.rs`. */
export function unknownSeries(obj: SynopticObject, tagValues: Record<string, TagState | undefined>, nowMs: number): number[] {
  const out: number[] = [];
  const staleS = obj.stale_after_s;
  (obj.bar_series ?? []).forEach((s, i) => {
    const tv = s.tag ? tagValues[s.tag] : undefined;
    if (!tv) return;
    const bad = obj.bad_value_style !== "none" && (tv.quality === "Bad" || maiRicevuto(tv));
    const stale = typeof staleS === "number" && staleS > 0 && tv.timestamp_ms > 0 && nowMs - tv.timestamp_ms > staleS * 1000;
    if (bad || stale) out.push(i);
  });
  return out;
}

const clampGap = (g: number) => Math.min(0.9, Math.max(0, g));

/** The input of the layout from the object and the live values. A tag that
 *  is missing or not a number counts as 0. */
export function barLayoutInput(
  obj: SynopticObject,
  tagValues: Record<string, TagState | undefined>,
  hidden: number[] = [],
  bad: number[] = [],
): BarLayoutInput {
  const series = obj.bar_series ?? [];
  return {
    w: obj.width ?? 240,
    h: obj.height ?? 180,
    series: series.map((s) => ({ label: s.label, min: s.min, max: s.max })),
    values: series.map((s) => {
      const tv = s.tag ? tagValues[s.tag] : undefined;
      const v = tv ? Number(tv.value) : 0;
      return Number.isFinite(v) ? v : 0;
    }),
    horizontal: obj.bar_orientation === "horizontal",
    stacked: obj.bar_mode === "stacked",
    gap: clampGap(obj.bar_gap ?? 0.2),
    showValues: obj.bar_show_values !== false,
    showLabels: obj.bar_show_labels !== false,
    showThresholds: obj.bar_show_thresholds !== false,
    showLegend: obj.bar_show_legend === true,
    ticks: obj.bar_ticks ?? null,
    sharedScale: obj.bar_scale === "shared",
    gridStyle: obj.grid_style,
    gridWidth: obj.grid_line_width,
    gridMajorEvery: obj.grid_major_every,
    zeroLine: obj.zero_line !== false,
    decimals: obj.decimals ?? 1,
    unit: obj.unit ?? "",
    min: obj.min,
    max: obj.max,
    warnLow: obj.warn_low,
    warnHigh: obj.warn_high,
    alarmLow: obj.alarm_low,
    alarmHigh: obj.alarm_high,
    yTitle: obj.bar_y_label ?? "",
    // One field for all the text of the chart (21-10-2026): values, names and
    // the Y title use it as it is; ticks and legend one point less.
    fontSize: obj.font_size ?? 10,
    labelAngle: obj.bar_label_angle ?? 0,
    valuesVertical: obj.bar_values_vertical === true,
    legendPosition: obj.bar_legend_position ?? null,
    legendOrder: obj.bar_legend_order ?? null,
    legendColumns: obj.bar_legend_columns ?? null,
    legendValues: obj.bar_legend_values === true,
    hidden,
    bad,
    sort: obj.bar_sort ?? null,
    track: obj.bar_track === true,
  };
}

/** The layout of the chart in the browser: the texts measured with the font
 *  of the page, so that none is cut (phase B2). */
export function barChartLayout(
  obj: SynopticObject,
  tagValues: Record<string, TagState | undefined>,
  hidden: number[] = [],
  bad: number[] = [],
): BarLayout {
  return barLayout(barLayoutInput(obj, tagValues, hidden, bad), measureSynopticText);
}

/** The colour of each text role. N2: the texts on the background of the
 *  object follow it (`barInks`); the text on a bar keeps its dark ink. */
function textColors(light: boolean): Record<BarText["role"], string> {
  const ink = barInks(light);
  return {
    value: ink.value,
    onBar: BAR_COLORS.onBar,
    label: ink.label,
    tick: ink.tick,
    legend: ink.label,
    legendHidden: ink.hiddenText,
    unknown: ink.unknownText,
  };
}

interface BarChartProps {
  obj: SynopticObject;
  layout: BarLayout;
  /** The animation of the bars (`transition_duration_ms`). */
  barStyle?: CSSProperties;
  /** A tap on a legend entry (phase B5): absent, the entries do not react. */
  onLegendTap?: (index: number) => void;
}

/** What is inside the frame, at the position of the object. */
export function BarChartContent({ obj, layout, barStyle, onLegendTap }: BarChartProps) {
  const ox = obj.x;
  const oy = obj.y;
  const series = obj.bar_series ?? [];
  const line = (l: Line, stroke: string, key: string, dash?: string) => (
    <line key={key} x1={ox + l.x0} y1={oy + l.y0} x2={ox + l.x1} y2={oy + l.y1} stroke={stroke} strokeWidth={1}
      strokeDasharray={dash} style={dash ? { pointerEvents: "none" } : undefined} />
  );
  // The weight is normal on the bar too, as on the panel: the layout
  // measured the text with the normal weight (phase B2).
  // N2: the background the frame paints in `SvgCanvas.tsx` decides the inks.
  const light = surfaceIsLight(obj.bg_color ?? "#0f172a", useContext(DarkPage));
  const TEXT_COLOR = textColors(light);
  // `axis_color` colours the numbers of the ticks, `grid_color` the grid
  // (phase B3); the axis lines stay BAR_COLORS.axis.
  const tickColor = obj.axis_color ?? TEXT_COLOR.tick;
  // A turned text (phase B4) comes as its centre, like the Y title: it turns
  // around it.
  const text = (t: BarText, key?: string) => (
    <text key={key} x={ox + t.x} y={oy + t.y} textAnchor={t.anchor}
      dominantBaseline={t.angle ? "central" : undefined}
      transform={t.angle ? `rotate(${-t.angle} ${ox + t.x} ${oy + t.y})` : undefined}
      fill={t.role === "tick" ? tickColor : TEXT_COLOR[t.role]} fontSize={t.size}
      style={{ pointerEvents: "none" }}>{t.text}</text>
  );
  const color = (i: number) => series[i]?.color ?? PALETTE[i % PALETTE.length];
  // `negative_color` (phase B6): absent, the colour of the series.
  const negColor = (i: number) => series[i]?.negative_color ?? color(i);
  const gridDash = layout.gridDash.length > 0 ? layout.gridDash.join(",") : undefined;
  return (
    <>
      <g style={{ pointerEvents: "none" }} stroke={obj.grid_color ?? BAR_COLORS.grid} strokeWidth={layout.gridWidth}
        strokeDasharray={gridDash}>
        {layout.grid.map((g, i) => (
          <line key={`g${i}`} x1={ox + g.line.x0} y1={oy + g.line.y0} x2={ox + g.line.x1} y2={oy + g.line.y1}
            strokeOpacity={g.minor ? 0.5 : undefined} />
        ))}
      </g>
      {layout.axes.map((a, i) => line(a, BAR_COLORS.axis, `ax${i}`))}
      {layout.ticks.map((t, i) => text(t, `bt${i}`))}
      {layout.yTitle && (
        <text x={ox + layout.yTitle.x} y={oy + layout.yTitle.y} textAnchor="middle" dominantBaseline="central"
          fill={TEXT_COLOR.label} fontSize={layout.yTitle.size}
          transform={`rotate(-90 ${ox + layout.yTitle.x} ${oy + layout.yTitle.y})`}
          style={{ pointerEvents: "none" }}>
          {layout.yTitle.text}
        </text>
      )}
      {layout.bars.map((b) => (
        <g key={b.index}>
          {b.track && (
            <rect x={ox + b.track.x} y={oy + b.track.y} width={b.track.w} height={b.track.h} fill={color(b.index)}
              fillOpacity={BAR_TRACK_OPACITY} rx={b.radius || undefined} style={barStyle} />
          )}
          {b.bad ? (
            // Not known (phase B6): grey and dashed, the border inside the box.
            <rect data-bar-unknown={b.index} x={ox + b.rect.x + 0.5} y={oy + b.rect.y + 0.5}
              width={Math.max(0, b.rect.w - 1)} height={Math.max(0, b.rect.h - 1)}
              fill={BAR_COLORS.unknownFill} fillOpacity={BAR_TRACK_OPACITY} stroke={BAR_COLORS.unknownStroke}
              strokeWidth={1} strokeDasharray="4,3" rx={b.radius || undefined} style={barStyle} />
          ) : (
            <rect x={ox + b.rect.x} y={oy + b.rect.y} width={b.rect.w} height={b.rect.h}
              fill={b.negative ? negColor(b.index) : color(b.index)} rx={b.radius || undefined} style={barStyle} />
          )}
          {b.value && text(b.value)}
          {b.label && text(b.label)}
        </g>
      ))}
      {layout.unknownMark && text(layout.unknownMark, "bunknown")}
      {layout.thresholds.map((t, i) => line(t.line, t.kind === "warn" ? BAR_COLORS.warn : BAR_COLORS.alarm, `th${i}`, "4,2"))}
      {layout.legend.map((l) => (
        <g key={`bl${l.index}`} style={{ pointerEvents: "none" }}>
          <rect x={ox + l.swatch.x} y={oy + l.swatch.y} width={l.swatch.w} height={l.swatch.h} rx={1}
            fill={l.hidden ? barInks(light).hiddenSwatch : color(l.index)} />
          {l.text && text(l.text)}
          {l.value && text(l.value)}
        </g>
      ))}
      {onLegendTap && layout.legend.map((l) => (
        <rect key={`blh${l.index}`} data-legend-entry={l.index} x={ox + l.hit.x} y={oy + l.hit.y} width={l.hit.w} height={l.hit.h}
          fill="transparent" style={{ cursor: "pointer" }}
          onMouseDown={(e) => e.stopPropagation()}
          onClick={(e) => { e.stopPropagation(); onLegendTap(l.index); }} />
      ))}
      {layout.legendMore && text(layout.legendMore, "blmore")}
    </>
  );
}

/** The chart with its own legend state (phase B5): in the viewer a tap on
 *  an entry hides or shows its bar; in the editor the entries do not react.
 *  `effects`: the quality of each bar (phase B6), always in the viewer, in
 *  the editor only with «Anteprima effetti». With `stale_after_s` the chart
 *  has its own clock, one tick a second. */
export function BarChart({ obj, tagValues, interactive, effects, barStyle }: {
  obj: SynopticObject;
  tagValues: Record<string, TagState | undefined>;
  interactive: boolean;
  effects: boolean;
  barStyle?: CSSProperties;
}) {
  const [hidden, setHidden] = useState<number[]>([]);
  const [now, setNow] = useState(() => Date.now());
  const staleS = obj.stale_after_s;
  useEffect(() => {
    if (!effects || !(typeof staleS === "number" && staleS > 0)) return;
    const id = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(id);
  }, [effects, staleS]);
  const bad = effects ? unknownSeries(obj, tagValues, now) : [];
  const layout = barChartLayout(obj, tagValues, interactive ? hidden : [], bad);
  const toggle = (i: number) => setHidden((h) => (h.includes(i) ? h.filter((k) => k !== i) : [...h, i]));
  return <BarChartContent obj={obj} layout={layout} barStyle={barStyle} onLegendTap={interactive ? toggle : undefined} />;
}

export { barLayout };
