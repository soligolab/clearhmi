// The gauge in SVG, from the layout shared with the LVGL panel
// (`gaugeLayout.ts`, twin `hmi-core/src/gauge_layout.rs`; phases 1 and 2 of
// docs/archive/2026-12-12-revisione-gauge.md). `SvgCanvas.tsx` keeps the frame:
// the selection, the mouse, the transparent hit rect, the background, the
// rotation and the quality dot. The flips are in the layout, so that the
// texts do not turn upside down.
//
// The same drawing in edit mode and in the viewer (UI rule 1): the content
// does not take the mouse (`pointerEvents: "none"`). With
// `transition_duration_ms` the needle and the value arc move to a new value
// (`useGaugeNeedle`); the panel does the same (`GaugeVivo` in LVGL).
import { useContext, useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import type { SynopticObject, TagState } from "@/types";
import { coloreEffettivo, normalizzaColore } from "@/coloriPredefiniti";
import { maiRicevuto } from "@/canvas/maiRicevuto";
import { measureSynopticText } from "@/canvas/textWidth";
import { DarkPage } from "@/canvas/pageTone";
import { cssFamiglia } from "@/font/famiglie";
import { gaugeAxis, gaugeEase, gaugeGeometryOf, gaugeLayout, stepIsTwo, type GaugeInput, type GaugeLayout } from "./gaugeLayout";
import { GAUGE_STYLES, type GaugeStyleDefaults, type GaugeCapName, type GaugeLabelPosition, type GaugeNeedleShape, type GaugeValuePosition } from "./gaugeStyle";

const NONE: CSSProperties = { pointerEvents: "none" };

/** The number of a tag, or null when it was never received or is not a
 *  number. An empty text is not 0. Twin of `numero_gauge` in the LVGL
 *  `lvgl_render.rs`. */
export function gaugeNumberOf(tv: TagState | undefined): number | null {
  if (!tv || maiRicevuto(tv)) return null;
  const raw: unknown = tv.value;
  if (typeof raw === "boolean") return raw ? 1 : 0;
  if (typeof raw === "number") return Number.isFinite(raw) ? raw : null;
  if (typeof raw === "string" && raw.trim() !== "") {
    const v = Number(raw.trim());
    return Number.isFinite(v) ? v : null;
  }
  return null;
}

/** A value of a list, or undefined (the style) for another text: the twin
 *  `from_field` of `gauge_style.rs` does the same. */
function oneOf<T extends string>(v: unknown, allowed: readonly T[]): T | undefined {
  return typeof v === "string" && (allowed as readonly string[]).includes(v) ? (v as T) : undefined;
}

/** A number of the object, or undefined (the style). */
function numberOf(v: unknown): number | undefined {
  return typeof v === "number" && Number.isFinite(v) ? v : undefined;
}

const CAPS: readonly GaugeCapName[] = ["round", "flat"];
const NEEDLES: readonly GaugeNeedleShape[] = ["line", "tapered", "triangle", "none"];
const VALUE_POSITIONS: readonly GaugeValuePosition[] = ["below", "center"];
const LABEL_POSITIONS: readonly GaugeLabelPosition[] = ["top", "bottom"];

/** The radius of the scale of a gauge of the project: the defaults of a
 *  style can depend on it. */
export function gaugeRadius(obj: SynopticObject): number {
  return gaugeGeometryOf(gaugeInput(obj, {})).r;
}

/** The minor ticks that a gauge draws without `gauge_minor_ticks`: the
 *  number of the style, or, in the instrument, 1 for a step of 2·10ⁿ and 4
 *  for the others (as `gaugeLayout` does). */
export function gaugeMinorDefault(obj: SynopticObject, gs: GaugeStyleDefaults): number {
  const ticks = Math.round(obj.gauge_ticks ?? gs.ticks);
  const lo = Math.min(obj.min ?? 0, obj.max ?? 100);
  const hi = Math.max(obj.min ?? 0, obj.max ?? 100);
  if (!gs.minorAuto || !(ticks > 1) || hi === lo) return gs.minorTicks;
  return stepIsTwo(gaugeAxis(lo, hi, ticks).step) ? 1 : 4;
}

/** The input of the layout for a gauge of the project, on a dark or a light
 *  page (`DarkPage`). */
export function gaugeInput(obj: SynopticObject, tagValues: Record<string, TagState | undefined>, darkPage = true): GaugeInput {
  return {
    style: oneOf(obj.gauge_style, GAUGE_STYLES),
    darkPage,
    w: obj.width ?? 160,
    h: obj.height ?? 140,
    min: obj.min ?? 0,
    max: obj.max ?? 100,
    value: gaugeNumberOf(obj.tag ? tagValues[obj.tag] : undefined),
    setpoint: obj.gauge_sp_tag ? gaugeNumberOf(tagValues[obj.gauge_sp_tag]) : null,
    startAngle: obj.gauge_start_angle,
    endAngle: obj.gauge_end_angle,
    flipH: obj.flip_h === true,
    flipV: obj.flip_v === true,
    ticks: obj.gauge_ticks,
    zones: obj.gauge_zones,
    warnLow: obj.warn_low,
    warnHigh: obj.warn_high,
    alarmLow: obj.alarm_low,
    alarmHigh: obj.alarm_high,
    fill: obj.fill,
    needleColor: coloreEffettivo(obj, "stroke"),
    spColor: obj.gauge_sp_color,
    color: obj.color,
    valueColor: coloreEffettivo(obj, "color"),
    decimals: obj.decimals,
    unit: obj.unit,
    label: obj.label,
    showValue: obj.show_value,
    fontSize: obj.font_size,
    unitFontSize: obj.unit_font_size,
    labelFontSize: obj.label_font_size,
    trackThickness: numberOf(obj.gauge_track_thickness),
    trackCap: oneOf(obj.gauge_track_cap, CAPS),
    trackColor: normalizzaColore(obj.gauge_track_color),
    zoneOpacity: numberOf(obj.gauge_zone_opacity),
    needleShape: oneOf(obj.gauge_needle_shape, NEEDLES),
    needleWidth: numberOf(obj.gauge_needle_width),
    needleLength: numberOf(obj.gauge_needle_length),
    hubSize: numberOf(obj.gauge_hub_size),
    minorTicks: numberOf(obj.gauge_minor_ticks),
    tickLength: numberOf(obj.gauge_tick_length),
    tickWidth: numberOf(obj.gauge_tick_width),
    tickColor: normalizzaColore(obj.gauge_tick_color),
    numberColor: normalizzaColore(obj.gauge_number_color),
    tickLabels: typeof obj.gauge_tick_labels === "boolean" ? obj.gauge_tick_labels : undefined,
    dialColor: normalizzaColore(obj.gauge_dial_color),
    bezelColor: normalizzaColore(obj.gauge_bezel_color),
    bezelWidth: numberOf(obj.gauge_bezel_width),
    valuePosition: oneOf(obj.gauge_value_position, VALUE_POSITIONS),
    labelPosition: oneOf(obj.gauge_label_position, LABEL_POSITIONS),
  };
}

function reducedMotion(): boolean {
  return typeof window !== "undefined" && window.matchMedia?.("(prefers-reduced-motion: reduce)").matches === true;
}

/** Where the needle is drawn: it moves to a new `value` in `ms`, fast at the
 *  start and slow at the end (`gaugeEase`). A value that changes while the
 *  needle moves starts a new movement from where the needle is. Without
 *  `ms`, with a value not known or with `prefers-reduced-motion`, the needle
 *  jumps. */
export function useGaugeNeedle(value: number | null, ms: number | undefined): number | null {
  const [moving, setMoving] = useState<number | null>(null);
  const drawn = useRef<number | null>(value);
  // A layout effect: the first position of the movement is set before the
  // browser paints, so the needle does not show the new value for a frame.
  useLayoutEffect(() => {
    const from = drawn.current;
    drawn.current = value;
    const duration = ms ?? 0;
    if (value === null || from === null || from === value || !(duration > 0) || reducedMotion()) {
      setMoving(null);
      return;
    }
    drawn.current = from;
    setMoving(from);
    // The start is the first frame, not `performance.now()`: the time that
    // `requestAnimationFrame` gives can come before (see the slider).
    let start: number | null = null;
    let raf = 0;
    const step = (t: number) => {
      start ??= t;
      const k = gaugeEase((t - start) / duration);
      const v = from + (value - from) * k;
      drawn.current = v;
      if (k < 1) {
        setMoving(v);
        raf = requestAnimationFrame(step);
      } else {
        setMoving(null);
      }
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, [value, ms]);
  return moving ?? value;
}

/** An SVG arc, clockwise from `start` to `end` (degrees from north). A full
 *  circle is two halves: SVG does not draw an arc whose two ends are the same
 *  point. */
export function arcD(cx: number, cy: number, r: number, start: number, end: number): string {
  const p = (a: number) => {
    const rad = ((a - 90) * Math.PI) / 180;
    return `${(cx + r * Math.cos(rad)).toFixed(2)} ${(cy + r * Math.sin(rad)).toFixed(2)}`;
  };
  const sweep = end - start;
  if (sweep >= 359.999) {
    const mid = start + 180;
    return `M ${p(start)} A ${r} ${r} 0 0 1 ${p(mid)} A ${r} ${r} 0 0 1 ${p(start + 360)}`;
  }
  return `M ${p(start)} A ${r} ${r} 0 ${sweep > 180 ? 1 : 0} 1 ${p(end)}`;
}

/** The shapes and the texts of a layout, at the corner (x, y). `motion` is
 *  the transition of the object: the colour of the value arc and of the
 *  setpoint changes slowly. `fontFamily` (13-12-2026): the CSS family of the
 *  texts; absent, the texts take the font of the page. */
export function GaugeDrawing({ layout, x, y, motion, fontFamily }: {
  layout: GaugeLayout; x: number; y: number; motion?: CSSProperties; fontFamily?: string;
}) {
  return (
    <g transform={`translate(${x} ${y})`} style={NONE} fontFamily={fontFamily}>
      {layout.shapes.map((s, k) => {
        switch (s.kind) {
          case "arc":
            return (
              <path key={k} d={arcD(s.cx, s.cy, s.r, s.start, s.end)} fill="none" stroke={s.color}
                strokeWidth={s.width} strokeLinecap={s.cap} opacity={s.opacity === 1 ? undefined : s.opacity}
                style={s.role === "value" ? { ...NONE, ...motion } : NONE} />
            );
          case "line":
            return (
              <line key={k} x1={s.x1} y1={s.y1} x2={s.x2} y2={s.y2} stroke={s.color} strokeWidth={s.width}
                strokeLinecap={s.cap} style={s.role === "setpoint" ? { ...NONE, ...motion } : NONE} />
            );
          case "circle":
            return <circle key={k} cx={s.cx} cy={s.cy} r={s.r} fill={s.color} style={NONE} />;
          case "polygon":
            return <polygon key={k} points={s.points.join(" ")} fill={s.color} style={NONE} />;
          case "rect":
            return (
              <rect key={k} x={s.x} y={s.y} width={s.w} height={s.h} rx={s.rx} fill={s.color} stroke={s.stroke}
                strokeWidth={s.strokeWidth} style={{ ...NONE, ...motion }} />
            );
        }
      })}
      {layout.texts.map((t, k) => (
        <text key={`t${k}`} x={t.x} y={t.y} textAnchor={t.anchor} fill={t.color} fontSize={t.size}
          fontWeight={t.bold ? 700 : undefined} style={NONE} data-role={t.role}>
          {t.text}
        </text>
      ))}
    </g>
  );
}

/** The gauge of a project object, from its tags. */
export function Gauge({ obj, tagValues, motion }: {
  obj: SynopticObject;
  tagValues: Record<string, TagState | undefined>;
  motion?: CSSProperties;
}) {
  const input = gaugeInput(obj, tagValues, useContext(DarkPage));
  const needleValue = useGaugeNeedle(input.value, obj.transition_duration_ms);
  const family = cssFamiglia(obj.font_family);
  const layout = gaugeLayout({ ...input, needleValue }, (t, s) => measureSynopticText(t, s, family));
  return <GaugeDrawing layout={layout} x={obj.x} y={obj.y} motion={motion} fontFamily={family} />;
}
