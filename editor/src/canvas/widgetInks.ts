// N2 of the project object style (docs/plans/2026-10-30-stile-grafico-di-progetto.md):
// the fixed light inks of `kpi_tile`, `setpoint`, `lang_selector` and
// `alarm_bell` follow the luminance of the surface the object really paints.
// On a dark surface each ink is the value of before, so a dark page draws as
// today; on a light surface it takes a dark counterpart.
//
// Twins on the LVGL panel: `kpi_tile_inks`, `setpoint_inks`,
// `lang_selector_inks` and `alarm_bell_text_rgb` in `lvgl_render.rs`. The two
// engines choose the same colours for the same input (on a dark surface each
// engine keeps its own colour of before).
import { objectSecondaryTextColor, objectTextColor, surfaceIsLight } from "@/theme";

/** The surface a `kpi_tile` paints: `bg_color` or the default of the table. */
export const KPI_TILE_SURFACE = "#1e293b";
/** The surface an `alarm_bell` button paints: `fill` or the default. */
export const ALARM_BELL_SURFACE = "#1e293b";
/** The surface of the `lang_selector` box on the web: `fill` or this. */
export const LANG_SELECTOR_SURFACE = "#334155";

/** The inks of a `kpi_tile` on `background` (`bg_color` ?? #1e293b). `value`
 *  is the value colour when no threshold and no `color` applies; `label` is
 *  also the colour of the mean line. */
export function kpiTileInks(background: string | undefined, darkPage: boolean) {
  const light = surfaceIsLight(background, darkPage);
  return {
    label: objectSecondaryTextColor(background, darkPage),
    value: objectTextColor(background, darkPage),
    unit: light ? "#475569" : "#64748b",
  };
}

/** The inks of a `setpoint` on `background` (its `bg_color`, or the page
 *  without it). On a dark surface of a dark page: the expressions of before,
 *  CSS custom properties included. On a dark `bg_color` of a light page the
 *  custom properties would give the page tone (`--synoptic-text` #0f172a on
 *  a dark field): there the literals of the LVGL twin. */
export function setpointInks(background: string | undefined, darkPage: boolean) {
  if (surfaceIsLight(background, darkPage)) {
    return {
      label: "#475569",
      current: "#475569",
      fieldBg: "#f1f5f9",
      fieldBorder: "#cbd5e1",
      fieldText: "#0f172a",
      keyBg: "#e2e8f0",
      keyText: "#0f172a",
    };
  }
  if (!darkPage) {
    return {
      label: "#94a3b8",
      current: "#64748b",
      fieldBg: "#0f172a",
      fieldBorder: "#334155",
      fieldText: "#e2e8f0",
      keyBg: "#334155",
      keyText: "#e2e8f0",
    };
  }
  return {
    label: "var(--brand-text-muted, #94a3b8)",
    current: "var(--brand-text-subtle, #64748b)",
    fieldBg: "var(--brand-bg, #0f172a)",
    fieldBorder: "var(--brand-surface-2, #334155)",
    fieldText: "var(--synoptic-text, var(--brand-text, #e2e8f0))",
    keyBg: "var(--brand-surface-2, #334155)",
    keyText: "var(--synoptic-text, var(--brand-text, #e2e8f0))",
  };
}

/** The text of a `lang_selector` on its box (`fill` ?? #334155). */
export function langSelectorText(fill: string | undefined, darkPage: boolean): string {
  return objectTextColor(fill ?? LANG_SELECTOR_SURFACE, darkPage);
}

/** The label of a `lang_button` (S3 of the object style). Its own surface is
 *  `fill`, or `bg_color` when the button is not the active language. A light
 *  own surface takes the dark ink; otherwise the inks of before (white when
 *  active, the page text when not). An own colour that does not read is not
 *  light, as on LVGL. Twin of `lang_button_inks` in `lvgl_render.rs`. */
export function langButtonText(fill: string | undefined, bgColor: string | undefined, active: boolean): string {
  const own = fill ?? (active ? undefined : bgColor);
  if (own !== undefined && surfaceIsLight(own, true)) return "#0f172a";
  if (active) return "#fff";
  return own !== undefined ? "#e2e8f0" : "var(--synoptic-text, #e2e8f0)";
}

/** The inks of the `alarm_bell` button on its `fill` (?? #1e293b): the
 *  text, and the silence chip when it is pressed. */
export function alarmBellInks(fill: string | undefined, darkPage: boolean) {
  return surfaceIsLight(fill ?? ALARM_BELL_SURFACE, darkPage)
    ? { text: "#0f172a", mutedBg: "#e2e8f0", mutedText: "#475569" }
    : { text: "#e2e8f0", mutedBg: "#334155", mutedText: "#64748b" };
}

/** The track a `progress_bar` paints: `bg_color` or the default of the table. */
export const PROGRESS_BAR_TRACK = "#1e293b";

/** The value written inside a `progress_bar` follows its track (S3 of the
 *  object style): the default dark track keeps the light ink of before, a
 *  light track (a style on a light page) takes the dark ink. Twin of
 *  `progress_bar_value_rgb` in `lvgl_render.rs`. */
export function progressBarValueText(bgColor: string | undefined): string {
  return objectTextColor(bgColor ?? PROGRESS_BAR_TRACK, true);
}

/** The text of a `clock` without `color`: the ink of its box when the box
 *  paints (`bg_color` as six-digit hex, as the panel parses it), else
 *  undefined and the page decides. Twin: `render_clock` in `lvgl_render.rs`. */
export function clockTextColor(bgColor: string | undefined, darkPage: boolean): string | undefined {
  return bgColor && /^#?[0-9a-f]{6}$/i.test(bgColor.trim()) ? objectTextColor(bgColor, darkPage) : undefined;
}
