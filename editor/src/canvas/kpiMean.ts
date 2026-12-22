// The line with the time-weighted mean under the value of a `kpi_tile`
// (`show_mean`, 29-11-2026). Twins of `kpi_window_label` and `kpi_mean_text`
// in `hmi-lvgl-viewer/src/lvgl_render.rs`: the two engines write the same text.

/** The short name of a window: «15 min», «1 h», «24 h». */
export function kpiWindowLabel(windowS: number): string {
  const s = Math.max(windowS, 60);
  if (s < 3600) return `${Math.round(s / 60)} min`;
  const h = s / 3600;
  return Number.isInteger(h) ? `${h} h` : `${h.toFixed(1)} h`;
}

/** «media 1 h: 21.3 °C». */
export function kpiMeanText(word: string, windowS: number, mean: number, decimals: number, unit?: string): string {
  const u = unit ? ` ${unit}` : "";
  return `${word} ${kpiWindowLabel(windowS)}: ${mean.toFixed(decimals)}${u}`;
}
