// The automatic colours of the bar chart (phase B6 of the plan
// docs/plans/2026-12-10-grafici-trend-e-barre.md). The button «Colori
// automatici» of the properties panel writes in each series a colour of one
// of two palettes of 8 tints, tested for the contrast with a light or a dark
// background. Editor only: the colours go in the file, and the two engines
// read them as any other colour. `PALETTE` of the trend does not change.
import { readableOn } from "@/theme";

/** For a light background. */
export const AUTO_COLORS_LIGHT = [
  "#257de0", "#f47230", "#00b894", "#f2a600", "#ee7fac", "#008a17", "#6a4ce2", "#ec4647",
] as const;

/** For a dark background. */
export const AUTO_COLORS_DARK = [
  "#338ced", "#e76624", "#00a888", "#d28e05", "#e24d8b", "#0aac23", "#9887ef", "#eb6263",
] as const;

/** The palette for this background: the dark one when the text that reads
 *  best on it is the light one (`readableOn`, the WCAG contrast). */
export function autoPalette(bg: string): readonly string[] {
  return readableOn(bg) === readableOn("#000000") ? AUTO_COLORS_DARK : AUTO_COLORS_LIGHT;
}

/** One colour per series, the palette again after 8 series: two neighbours
 *  never have the same colour. */
export function autoSeriesColors(bg: string, n: number): string[] {
  const p = autoPalette(bg);
  return Array.from({ length: n }, (_, i) => p[i % p.length]);
}
