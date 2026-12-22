// The typeface of the IDE (10-12-2026, plan
// docs/archive/2026-12-06-aspetto-grafico-unificato.md, phase 2b): IBM Plex Sans
// and IBM Plex Mono, from the design canvas.
//
// The files come from the npm packages @fontsource/ibm-plex-sans and
// @fontsource/ibm-plex-mono (OFL-1.1) and go into the bundle: a panel or an IDE
// on a closed network cannot reach a font service. Only the Latin woff2 files of
// the weights the IDE uses are bundled. They are added with the FontFace API,
// not with the CSS of the packages: that CSS also points at the old woff files,
// and the IDE has no CSS files. Vite puts the files in dist/assets with a hash;
// the plugin plexLicences of vite.config.ts puts their OFL texts next to them.
//
// Only the IDE uses this typeface. The synoptics keep the fonts of
// public/fonts/font.css, which are the fonts of the LVGL panel (WYSIWYG), and
// the viewer of the panel does not load this module.

import sans400 from "@fontsource/ibm-plex-sans/files/ibm-plex-sans-latin-400-normal.woff2?url";
import sans500 from "@fontsource/ibm-plex-sans/files/ibm-plex-sans-latin-500-normal.woff2?url";
import sans600 from "@fontsource/ibm-plex-sans/files/ibm-plex-sans-latin-600-normal.woff2?url";
import sans700 from "@fontsource/ibm-plex-sans/files/ibm-plex-sans-latin-700-normal.woff2?url";
import mono400 from "@fontsource/ibm-plex-mono/files/ibm-plex-mono-latin-400-normal.woff2?url";
import mono500 from "@fontsource/ibm-plex-mono/files/ibm-plex-mono-latin-500-normal.woff2?url";

/** The font stack of the IDE. «HMI Emoji» stays last, as in every stack of the
 *  app: the Chromium of the panel has no emoji font. */
export const FONT_IDE = "'IBM Plex Sans', system-ui, sans-serif, 'HMI Emoji'";
/** The monospace stack of the IDE: versions, addresses, measures, code. */
export const FONT_IDE_MONO = "'IBM Plex Mono', ui-monospace, monospace, 'HMI Emoji'";

const FACES: [family: string, url: string, weight: string][] = [
  ["IBM Plex Sans", sans400, "400"],
  ["IBM Plex Sans", sans500, "500"],
  ["IBM Plex Sans", sans600, "600"],
  ["IBM Plex Sans", sans700, "700"],
  ["IBM Plex Mono", mono400, "400"],
  ["IBM Plex Mono", mono500, "500"],
];

let added = false;

/** Adds the faces to the document. The browser downloads a file only when a
 *  text uses that weight. Safe to call more than once. */
export function addIdeFonts(): void {
  if (added || typeof document === "undefined" || typeof FontFace === "undefined") return;
  added = true;
  for (const [family, url, weight] of FACES) {
    document.fonts.add(new FontFace(family, `url(${url}) format("woff2")`, { weight, style: "normal", display: "swap" }));
  }
}
