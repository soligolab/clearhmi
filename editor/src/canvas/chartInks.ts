// N2 of the project object style (docs/plans/2026-10-30-stile-grafico-di-progetto.md):
// the fixed light inks of the charts (trend, bar chart, energy) follow the
// surface under them. On a dark surface each ink is the literal of before,
// so a dark chart draws as before; on a light surface it takes a dark
// counterpart. `light` comes from `surfaceIsLight` of `theme.ts`.
//
// Twins on the LVGL panel: `inchiostri` in `trend.rs`, `barre.rs` and
// `energia.rs`; `pie_center_text_rgb` in `lvgl_render.rs`. The two engines
// choose the same colours for the same input.
import { objectSecondaryTextColor, objectTextColor, surfaceIsLight } from "@/theme";

/** The text in the hole of the donut: it sits on the hole, so the hole
 *  colour decides (`pie_hole_color` ?? `bg_color` ?? #0f172a). */
export function pieCenterText(hole: string, darkPage: boolean): string {
  return objectTextColor(hole, darkPage);
}

/** The legend of the pie: it sits on `bg_color`, or on the page without it. */
export function pieLegendText(background: string | undefined, darkPage: boolean): string {
  return objectSecondaryTextColor(background, darkPage);
}

/** The background the energy object paints (`SvgCanvas.tsx`) is light. */
export function energySurfaceIsLight(background: string | undefined, darkPage: boolean): boolean {
  return surfaceIsLight(background ?? "#1e293b", darkPage);
}

/** The inks of the trend (`TrendCanvas.tsx`). `axisLabels` is used only when
 *  the object has no `axis_color`. */
export function trendInks(light: boolean) {
  return light
    ? {
        badQuality: "#0f172a",
        legendText: "#0f172a",
        legendHiddenText: "#94a3b8",
        legendHiddenSwatch: "#cbd5e1",
        badge: "#475569",
        axisLabels: "#475569",
        watermark: "rgba(71, 85, 105, 0.35)",
      }
    : {
        badQuality: "#e2e8f0",
        legendText: "#cbd5e1",
        legendHiddenText: "#475569",
        legendHiddenSwatch: "#334155",
        badge: "#94a3b8",
        axisLabels: "#64748b",
        watermark: "rgba(148, 163, 184, 0.35)",
      };
}

/** The inks of the bar chart (`barChart/BarChart.tsx`) that sit on the
 *  background of the object. `tick` is used only without `axis_color`. */
export function barInks(light: boolean) {
  return light
    ? { value: "#0f172a", label: "#475569", tick: "#475569", hiddenText: "#94a3b8", hiddenSwatch: "#cbd5e1", unknownText: "#475569" }
    : { value: "#e2e8f0", label: "#94a3b8", tick: "#64748b", hiddenText: "#475569", hiddenSwatch: "#334155", unknownText: "#94a3b8" };
}

/** The inks of the energy object (`components/EnergyView.tsx`). The tiles
 *  are painted on the background of the object, so they follow it too. */
export function energyInks(light: boolean) {
  return light
    ? {
        text: "#0f172a",
        subtle: "#475569",
        tile: "#f1f5f9",
        tileBorder: "#cbd5e1",
        buttonText: "#334155",
        link: "#1d4ed8",
        houseDot: "#334155",
      }
    : {
        text: "#e2e8f0",
        subtle: "#94a3b8",
        tile: "#0f172a",
        tileBorder: "#334155",
        buttonText: "#cbd5e1",
        link: "#93c5fd",
        houseDot: "#e2e8f0",
      };
}
