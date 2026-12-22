// The tone of the page background for the objects that draw with a fixed
// pair of colours, one for a dark page and one for a light page (the «auto»
// colours of the gauge styles, phase 3 of
// docs/archive/2026-12-12-revisione-gauge.md). `SvgCanvas` sets it on the page;
// the nested renderers (faceplates, grid cells) get it too. The text of the
// objects uses the CSS custom property `--synoptic-text` instead, because it
// is a colour and not a choice. Twin: `colori_predefiniti::dark_page` of the
// LVGL panel.
import { createContext } from "react";

/** True: the page background is dark, or it is not known. */
export const DarkPage = createContext(true);
