// The presets of the gauge (13-12-2026, plan
// docs/plans/2026-12-13-gauge-anteprime-e-preset.md, part 3). A preset is
// only a way to write the fields: it is not saved in the project. The panel
// knows the preset by comparing the fields; a changed field gives «Custom».
//
// A preset is a form. It starts clean: it makes absent all the fields that it
// owns (the style, the drawing fields, the colours and the font), then writes
// its own, only where they differ from the default of its style. The scale,
// the thresholds, the zones, the texts, the tags and the sizes of the texts
// stay. The colour of the value arc (`fill`) is not in a form: it is the
// accent, a menu of its own beside the presets, and it stays when the form
// changes (decisions of the maintainer, 13-12-2026).
//
// A preset does not write a colour that depends on the tone of the page: the
// «auto» colours of the style follow a light and a dark page. It writes only
// colours that are good on the two tones.
import type { SynopticObject } from "@/types";
import { normalizzaColore, predefinito } from "@/coloriPredefiniti";
import { gaugeRadius } from "./Gauge";
import { GAUGE_STYLE_FIELDS, gaugeStyleDefaults, gaugeStyleName, type GaugeStyleDefaults, type GaugeStyleField, type GaugeStyleName } from "./gaugeStyle";

export interface GaugePreset {
  id: string;
  style: GaugeStyleName;
  /** The fields after the preset, other than the style. */
  fields: Partial<SynopticObject>;
}

// The order of the menu (a grid of three columns): the classics, the arcs,
// the rings, the instruments, ISA. 13-12-2026: 18 forms; the colour of the
// arc is not in a preset any more, it is the accent (`GAUGE_ACCENTS`).
export const GAUGE_PRESETS: readonly GaugePreset[] = [
  { id: "classic", style: "classic", fields: {} },
  { id: "classic_tapered", style: "classic", fields: { gauge_needle_shape: "tapered", gauge_needle_width: 5, gauge_hub_size: 8 } },
  {
    id: "dashboard", style: "classic",
    fields: {
      gauge_needle_shape: "tapered", gauge_needle_width: 4, gauge_needle_length: 95, gauge_hub_size: 10,
      gauge_ticks: 6, gauge_minor_ticks: 4, gauge_tick_length: 10,
    },
  },
  { id: "classic_semi", style: "classic", fields: { gauge_start_angle: -90, gauge_end_angle: 90 } },
  { id: "modern_arc", style: "arc", fields: { font_family: "sans" } },
  {
    id: "arc_needle", style: "arc",
    fields: { gauge_needle_shape: "tapered", gauge_needle_length: 90, stroke: "#f97316", font_family: "sans" },
  },
  { id: "arc_thick", style: "arc", fields: { gauge_track_thickness: 20, gauge_track_cap: "flat", font_family: "sans" } },
  { id: "arc_thin", style: "arc", fields: { gauge_track_thickness: 4, gauge_tick_labels: false, font_family: "sans" } },
  { id: "arc_semi", style: "arc", fields: { gauge_start_angle: -90, gauge_end_angle: 90, font_family: "sans" } },
  { id: "quarter", style: "arc", fields: { gauge_start_angle: -90, gauge_end_angle: 0, font_family: "sans" } },
  { id: "quiet_ring", style: "ring", fields: { gauge_track_thickness: 6, font_family: "sans" } },
  { id: "digital_ring", style: "ring", fields: { font_family: "mono" } },
  { id: "ring_kpi", style: "ring", fields: { gauge_track_thickness: 16, gauge_track_cap: "round", font_family: "sans" } },
  { id: "pressure_gauge", style: "instrument", fields: { font_family: "serif" } },
  {
    id: "instrument_dark", style: "instrument",
    fields: { gauge_dial_color: "#1e293b", gauge_bezel_color: "#64748b", font_family: "sans" },
  },
  {
    id: "instrument_light", style: "instrument",
    fields: {
      gauge_dial_color: "#ffffff", gauge_bezel_color: "#94a3b8", gauge_tick_color: "#475569", gauge_number_color: "#475569",
      font_family: "sans",
    },
  },
  { id: "speedo", style: "instrument", fields: { gauge_start_angle: -90, gauge_end_angle: 90, font_family: "sans" } },
  { id: "isa101", style: "isa", fields: { font_family: "sans" } },
];

/** The accents: the colour of the value arc (`fill`). No yellow, orange or
 *  red: they are the colours of the thresholds. The first is the default. */
export const GAUGE_ACCENTS: readonly { id: string; color: string }[] = [
  { id: "green", color: "#22c55e" },
  { id: "blue", color: "#3b82f6" },
  { id: "cyan", color: "#06b6d4" },
  { id: "teal", color: "#14b8a6" },
  { id: "indigo", color: "#6366f1" },
  { id: "violet", color: "#8b5cf6" },
  { id: "slate", color: "#64748b" },
];

/** The value of the menus when nothing in the list matches. */
export const GAUGE_ACCENT_CUSTOM = "custom";

/** The accent of `obj`: an absent `fill` is the colour of the project style
 *  (`styleFill`), else the default green. */
export function gaugeAccentOf(obj: SynopticObject, styleFill?: string): string {
  const c = normalizzaColore(obj.fill) ?? (obj.fill === undefined ? normalizzaColore(styleFill) ?? GAUGE_ACCENTS[0].color : undefined);
  const a = c ? GAUGE_ACCENTS.find((x) => x.color === c.toLowerCase()) : undefined;
  return a ? a.id : GAUGE_ACCENT_CUSTOM;
}

/** The patch of an accent: the colour of the value arc. The colour of the
 *  project style (`styleFill`) is written as absent, so that the arc follows
 *  the style (and its other tone of page). */
export function gaugeAccentPatch(id: string, styleFill?: string): Partial<SynopticObject> {
  const a = GAUGE_ACCENTS.find((x) => x.id === id);
  if (!a) return {};
  return { fill: normalizzaColore(styleFill)?.toLowerCase() === a.color ? undefined : a.color };
}

/** The value of the menu when no preset matches. */
export const GAUGE_PRESET_CUSTOM = "custom";

/** The colours and the font that a preset owns, with the drawing fields. Not
 *  `fill`: the colour of the arc is the accent, and a new form keeps it. */
const OWN_EXTRA = ["stroke", "color", "gauge_sp_color", "font_family"] as const;

/** All the fields that a preset owns: they are absent before it writes. */
export const GAUGE_PRESET_FIELDS: readonly (keyof SynopticObject)[] = [
  "gauge_style",
  ...(Object.keys(GAUGE_STYLE_FIELDS) as GaugeStyleField[]),
  ...OWN_EXTRA,
];

function same(a: unknown, b: unknown): boolean {
  if (typeof a === "number" && typeof b === "number") return Math.abs(a - b) < 1e-6;
  if (typeof a === "string" && typeof b === "string") return a.toLowerCase() === b.toLowerCase();
  return a === b;
}

/** The patch that applies `preset` to `obj`: every owned field, absent or
 *  with the value of the preset. A drawing field equal to the default of the
 *  style (on a dark and on a light page) stays absent, so the panel shows it
 *  in grey. `styleGauge` is the `gauge_style` of the project object style:
 *  an absent `gauge_style` draws it (else the classic), so the preset of that
 *  style leaves the field absent, and the others write theirs, the classic
 *  too. */
export function applyGaugePreset(obj: SynopticObject, preset: GaugePreset, styleGauge?: string): Partial<SynopticObject> {
  const patch: Record<string, unknown> = {};
  for (const f of GAUGE_PRESET_FIELDS) patch[f] = undefined;
  if (preset.style !== gaugeStyleName(styleGauge)) patch.gauge_style = preset.style;
  // The radius of the gauge after the preset: its style and its angles.
  const after = { ...obj, ...(patch as Partial<SynopticObject>), ...preset.fields, gauge_style: preset.style } as SynopticObject;
  const r = gaugeRadius(after);
  const defaults = [true, false].map((dark) => gaugeStyleDefaults(preset.style, r, dark));
  for (const [k, v] of Object.entries(preset.fields)) {
    const key = (GAUGE_STYLE_FIELDS as Record<string, keyof GaugeStyleDefaults>)[k];
    if (key && defaults.every((d) => same(d[key], v))) continue;
    patch[k] = v;
  }
  return patch as Partial<SynopticObject>;
}

/** A field as the gauge draws it: an absent colour is its default. The IDE
 *  writes the default colours in the objects when it loads a page
 *  (`fill`, `gauge_sp_color`): a preset must stay a preset after a reload. */
function drawn(f: string, v: unknown): unknown {
  if ((OWN_EXTRA as readonly string[]).includes(f)) {
    const c = v === undefined ? predefinito("gauge", f) : normalizzaColore(v) ?? v;
    return c ?? undefined;
  }
  return v;
}

/** The preset that `obj` has now, or `GAUGE_PRESET_CUSTOM`. The style is
 *  compared as the gauge draws it: an absent `gauge_style` is the one of the
 *  project object style (`styleGauge`). */
export function gaugePresetOf(obj: SynopticObject, styleGauge?: string): string {
  const o = obj as unknown as Record<string, unknown>;
  const drawnStyle = (v: unknown) => gaugeStyleName((v as string | undefined) ?? styleGauge);
  for (const p of GAUGE_PRESETS) {
    const patch = applyGaugePreset(obj, p, styleGauge) as Record<string, unknown>;
    if (GAUGE_PRESET_FIELDS.every((f) => (f === "gauge_style"
      ? drawnStyle(o[f]) === drawnStyle(patch[f])
      : same(drawn(f, o[f]), drawn(f, patch[f]))))) return p.id;
  }
  return GAUGE_PRESET_CUSTOM;
}
