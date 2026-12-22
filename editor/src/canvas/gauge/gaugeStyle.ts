// The default of each drawing field of the gauge, by style (phases 2 to 5 of
// docs/archive/2026-12-12-revisione-gauge.md). A field that is absent in the
// project takes the value of the style, and the properties panel shows it in
// grey: changing the style does not write anything in the file (the model of
// the slider, `aspettoStile`).
//
// Phase 3 adds the arc and the ring: the value large in the centre, no needle,
// the marks of the thresholds out of the track, the warning sign. Some of their
// colours are «auto»: they follow the luminance of the page background (dark
// or light page), as the text of the objects does (Q18). Phase 4 adds the
// instrument: a dial with a bezel, the bands of the thresholds in the scale,
// the ticks and the numbers inside, the value in a window under the hub, a
// tapered needle. Phase 5 adds ISA-101: flat and grey, a thin track, the
// normal range as a darker band, a pointer out of the scale, no saturated
// colour in the normal state; in warning and in alarm the pointer takes the
// colour of the threshold and the value has a box (outlined, then full). The
// twin is `hmi-core/src/gauge_style.rs`; both run the `styles` cases of
// `tests/fixtures/gauge-layout.json`.

export type GaugeStyleName = "classic" | "arc" | "ring" | "instrument" | "isa";
export type GaugeCapName = "round" | "flat";
export type GaugeNeedleShape = "line" | "tapered" | "triangle" | "none";
export type GaugeValuePosition = "below" | "center";
export type GaugeLabelPosition = "top" | "bottom";
/** How the thresholds show: ticks across the track (classic), ticks out of
 *  it with the setpoint as a triangle (arc, ring), bands of colour in the
 *  scale, from the threshold to the end (instrument), or grey ticks across
 *  the track with the normal range as a band (ISA). */
export type GaugeMarks = "across" | "outside" | "bands" | "isa";
/** The colour of the hub: the one of the needle, with a hole (classic), or the
 *  one of the bezel, without a hole (instrument). */
export type GaugeHubColor = "needle" | "bezel";

/** The styles, in the order of the panel. */
export const GAUGE_STYLES: readonly GaugeStyleName[] = ["classic", "arc", "ring", "instrument", "isa"];

export interface GaugeStyleDefaults {
  startAngle: number;
  endAngle: number;
  /** Px. */
  trackThickness: number;
  trackCap: GaugeCapName;
  /** Null: no track (the instrument). */
  trackColor: string | null;
  /** 0-100. */
  zoneOpacity: number;
  needleShape: GaugeNeedleShape;
  /** Px. */
  needleWidth: number;
  /** Percent of the radius. */
  needleLength: number;
  /** Px, the radius of the hub; 0: no hub. */
  hubSize: number;
  /** Minor ticks between two major ones. */
  minorTicks: number;
  /** Px; the minor ticks are half as long. */
  tickLength: number;
  /** Px. */
  tickWidth: number;
  tickColor: string;
  tickLabels: boolean;
  /** Null: no dial, no bezel. */
  dialColor: string | null;
  bezelColor: string | null;
  /** Px. */
  bezelWidth: number;
  valuePosition: GaugeValuePosition;
  labelPosition: GaugeLabelPosition;
  /** `gauge_ticks`: about how many numbered ticks. */
  ticks: number;
  // Not fields: what the style does.
  /** The unit and the label, without `color`. */
  textColor: string;
  /** The numbers of the scale, without `color`. */
  numberColor: string;
  marks: GaugeMarks;
  /** A triangle with «!» over the value, in warning and in alarm: the meaning
   *  is not only in the colour (ISA-101). */
  warnSign: boolean;
  /** The arc of the value, from the start of the scale to the value. */
  valueArc: boolean;
  /** The ticks, their numbers and the label inside the scale (instrument). */
  inside: boolean;
  /** Without `gauge_minor_ticks`: 1 minor tick when the step is 2·10ⁿ,
   *  otherwise 4 (instrument). */
  minorAuto: boolean;
  /** The fill of the window of the value under the hub; null: no window. */
  windowColor: string | null;
  hubColor: GaugeHubColor;
  /** The band of the normal range, inside the track (ISA); null: no band. */
  bandColor: string | null;
  /** In warning and in alarm the needle takes the colour of the threshold. */
  needleState: boolean;
  /** In warning a box outlined around the value, in alarm a full one (ISA). */
  valueBox: boolean;
}

/** The style of `gauge_style`: an unknown or absent text is the classic. */
export function gaugeStyleName(style: string | undefined): GaugeStyleName {
  return style === "arc" || style === "ring" || style === "instrument" || style === "isa" ? style : "classic";
}

/** A value at 0.1 px: the default of a size that follows the radius. */
function tenth(v: number): number {
  return Math.round(v * 10) / 10;
}

/** The defaults of a style for a gauge of radius `r`, on a dark or a light
 *  page. */
export function gaugeStyleDefaults(style: string | undefined, r: number, darkPage = true): GaugeStyleDefaults {
  const classic: GaugeStyleDefaults = {
    startAngle: -135,
    endAngle: 135,
    trackThickness: 10,
    trackCap: "round",
    trackColor: "#334155",
    zoneOpacity: 55,
    needleShape: "line",
    needleWidth: 2,
    needleLength: 82,
    hubSize: 6,
    minorTicks: 0,
    tickLength: 8,
    tickWidth: 1,
    tickColor: "#64748b",
    tickLabels: true,
    dialColor: null,
    bezelColor: null,
    bezelWidth: 0,
    valuePosition: "below",
    labelPosition: "top",
    ticks: 0,
    textColor: "#94a3b8",
    numberColor: "#64748b",
    marks: "across",
    warnSign: false,
    valueArc: true,
    inside: false,
    minorAuto: false,
    windowColor: null,
    hubColor: "needle",
    bandColor: null,
    needleState: false,
    valueBox: false,
  };
  const name = gaugeStyleName(style);
  if (name === "classic") return classic;
  const tone = (dark: string, light: string) => (darkPage ? dark : light);
  if (name === "instrument") {
    // The drawing of the table of the plan: the radius of the dial is about
    // 1.19 times the radius of the scale (the middle of the bands).
    return {
      ...classic,
      trackThickness: tenth(0.0833 * r),
      trackCap: "flat",
      trackColor: null,
      needleShape: "tapered",
      needleWidth: tenth(0.06 * r),
      needleLength: 102,
      hubSize: tenth(0.095 * r),
      minorTicks: 4,
      tickLength: tenth(0.19 * r),
      tickWidth: 1.5,
      tickColor: tone("#94a3b8", "#475569"),
      dialColor: tone("#1e293b", "#ffffff"),
      bezelColor: tone("#64748b", "#94a3b8"),
      bezelWidth: 2,
      ticks: 6,
      textColor: tone("#94a3b8", "#475569"),
      numberColor: tone("#94a3b8", "#475569"),
      marks: "bands",
      warnSign: true,
      valueArc: false,
      inside: true,
      minorAuto: true,
      windowColor: tone("#0f172a", "#e2e8f0"),
      hubColor: "bezel",
    };
  }
  if (name === "isa") {
    // The ISA-101 drawing of the table of the plan: a track of 2 px, the
    // pointer out of it, the value in the centre.
    return {
      ...classic,
      trackThickness: 2,
      trackCap: "flat",
      trackColor: tone("#64748b", "#9ca3af"),
      needleShape: "triangle",
      needleWidth: 2.5,
      hubSize: 0,
      tickColor: tone("#94a3b8", "#475569"),
      valuePosition: "center",
      labelPosition: "bottom",
      textColor: tone("#94a3b8", "#475569"),
      numberColor: tone("#94a3b8", "#475569"),
      marks: "isa",
      warnSign: true,
      valueArc: false,
      bandColor: tone("#334155", "#d1d5db"),
      needleState: true,
      valueBox: true,
    };
  }
  const modern: GaugeStyleDefaults = {
    ...classic,
    startAngle: -120,
    endAngle: 120,
    trackThickness: tenth(0.24 * r),
    trackColor: darkPage ? "#1e293b" : "#cbd5e1",
    needleShape: "none",
    hubSize: 0,
    tickColor: darkPage ? "#94a3b8" : "#475569",
    valuePosition: "center",
    labelPosition: "bottom",
    textColor: darkPage ? "#94a3b8" : "#475569",
    numberColor: darkPage ? "#94a3b8" : "#475569",
    marks: "outside",
    warnSign: true,
  };
  if (name === "arc") return modern;
  // The ring: a full turn, so min and max would be at the same place.
  return { ...modern, startAngle: 0, endAngle: 360, trackThickness: tenth(0.2 * r), trackCap: "flat", tickLabels: false };
}

export interface GaugeGeometry {
  cx: number;
  cy: number;
  r: number;
}

/** The centre and the radius of the scale in a box of w × h. `labelTop` and
 *  `labelBottom` are the heights of the band of a label at that side (0: no
 *  label there). The classic does not look at them: it is the web gauge of
 *  before. The arc keeps a label at the bottom in the gap between its ends;
 *  the ring keeps the label out of its circle. */
export function gaugeGeometry(style: string | undefined, w: number, h: number, labelTop = 0, labelBottom = 0): GaugeGeometry {
  const name = gaugeStyleName(style);
  const cx = w / 2;
  if (name === "classic") return { cx, cy: h * 0.62, r: Math.min(w * 0.38, h * 0.52) };
  // The instrument: a dial of radius 0.44·min(w, h), the scale at 0.84 of it.
  if (name === "instrument") return { cx, cy: h * 0.52, r: Math.max(1, 0.3696 * Math.min(w, h)) };
  // ISA: the scale of the table of the plan, with the label at the bottom of
  // the box, in the gap between the ends.
  if (name === "isa") return { cx, cy: h * 0.56, r: Math.max(1, Math.min(w * 0.38, h * 0.42)) };
  if (name === "arc") {
    const areaH = Math.max(1, h - labelTop);
    return { cx, cy: labelTop + areaH * 0.58, r: Math.max(1, Math.min(w * 0.38, areaH * 0.44)) };
  }
  const areaH = Math.max(1, h - labelTop - labelBottom);
  return { cx, cy: labelTop + areaH / 2, r: Math.max(1, Math.min(w * 0.36, h * 0.36, (areaH / 2 - 2) / 1.1)) };
}

/** The drawing fields of the project and their key in the defaults. */
export const GAUGE_STYLE_FIELDS = {
  gauge_start_angle: "startAngle",
  gauge_end_angle: "endAngle",
  gauge_track_thickness: "trackThickness",
  gauge_track_cap: "trackCap",
  gauge_track_color: "trackColor",
  gauge_zone_opacity: "zoneOpacity",
  gauge_needle_shape: "needleShape",
  gauge_needle_width: "needleWidth",
  gauge_needle_length: "needleLength",
  gauge_hub_size: "hubSize",
  gauge_minor_ticks: "minorTicks",
  gauge_tick_length: "tickLength",
  gauge_tick_width: "tickWidth",
  gauge_tick_color: "tickColor",
  gauge_number_color: "numberColor",
  gauge_tick_labels: "tickLabels",
  gauge_dial_color: "dialColor",
  gauge_bezel_color: "bezelColor",
  gauge_bezel_width: "bezelWidth",
  gauge_value_position: "valuePosition",
  gauge_label_position: "labelPosition",
  gauge_ticks: "ticks",
} as const satisfies Record<string, keyof GaugeStyleDefaults>;

export type GaugeStyleField = keyof typeof GAUGE_STYLE_FIELDS;

/** The fields to make absent when the style of a gauge changes from `from`.
 *  A field equal to the default of the old style (on a dark or a light page)
 *  was not chosen by hand: it is an angle that the IDE wrote in every gauge
 *  before phase 3, or the value of the style. It takes the default of the
 *  new style. `r` is the radius with the old style. */
export function gaugeStyleChangePatch(
  obj: Partial<Record<GaugeStyleField, unknown>>,
  from: string | undefined,
  r: number,
): Partial<Record<GaugeStyleField, undefined>> {
  const patch: Partial<Record<GaugeStyleField, undefined>> = {};
  for (const dark of [true, false]) {
    const d = gaugeStyleDefaults(from, r, dark);
    for (const [field, key] of Object.entries(GAUGE_STYLE_FIELDS) as [GaugeStyleField, keyof GaugeStyleDefaults][]) {
      const v = obj[field];
      const dv = d[key];
      if (v === undefined) continue;
      const same =
        typeof v === "number" && typeof dv === "number"
          ? Math.abs(v - dv) < 1e-6
          : typeof v === "string" && typeof dv === "string"
            ? v.toLowerCase() === dv.toLowerCase()
            : v === dv;
      if (same) patch[field] = undefined;
    }
  }
  return patch;
}
