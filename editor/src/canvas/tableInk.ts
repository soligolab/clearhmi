// N2 of the project object style (docs/plans/2026-10-30-stile-grafico-di-progetto.md):
// the inner inks of the table-like objects (`table`, `data_log`,
// `alarm_history`, `recipe_panel`) follow the luminance of the surface the
// object paints, not a fixed dark look. On a dark surface the values are the
// literals of before, so a dark page draws as today.
//
// Twin: `inks` in `hmi-lvgl-viewer/src/tabella.rs`. Both engines are checked
// against `tests/fixtures/inchiostri-tabella.json`.
import { surfaceIsLight } from "@/theme";

/** The inks of a table, named as the neutrals of `DataTable.tsx`. */
export interface TableInk {
  /** The surface is light: the dark-ink set. */
  light: boolean;
  /** Header background, filter box, row separator, buttons. */
  surface: string;
  /** Borders. */
  surface2: string;
  /** Filter row background. */
  bg: string;
  /** Primary text (the value, the text typed in a filter). */
  text: string;
  /** Header text. */
  textMuted: string;
  /** Empty-state text, details. */
  textSubtle: string;
  /** Cell text. */
  text2: string;
}

const DARK_SURFACE_INK: TableInk = {
  light: false,
  surface: "#1e293b", surface2: "#334155", bg: "#0f172a",
  text: "#e2e8f0", textMuted: "#94a3b8", textSubtle: "#94a3b8", text2: "#cbd5e1",
};

const LIGHT_SURFACE_INK: TableInk = {
  light: true,
  surface: "#e2e8f0", surface2: "#cbd5e1", bg: "#f1f5f9",
  text: "#0f172a", textMuted: "#475569", textSubtle: "#475569", text2: "#334155",
};

/** The inks for a light (`true`) or dark surface. */
export function tableInk(light: boolean): TableInk {
  return light ? LIGHT_SURFACE_INK : DARK_SURFACE_INK;
}

/** The inks for the surface an object paints: `background` is the colour
 *  really painted (its field, or the default of the renderer); a colour that
 *  does not read (transparent, absent) leaves the choice to the page tone. */
export function tableInkOn(background: string | undefined, darkPage: boolean): TableInk {
  return tableInk(surfaceIsLight(background, darkPage));
}
