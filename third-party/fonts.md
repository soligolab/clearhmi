# Fonts

ClearHMI ships nine font families. The list of the synoptic fonts is
`tests/fixtures/font.json`; the same files go to the browser and to the LVGL panel.
Every font file has its licence text next to it, in the browser and on the panel.
`scripts/check_font.sh` checks this (17-12-2026).

| Font | License (SPDX) | Reserved Font Name | Browser | Panel | Licence text |
|------|----------------|--------------------|---------|-------|--------------|
| DejaVu Sans, Sans Mono, Serif | `Bitstream-Vera` (DejaVu changes: public domain) | the words «Bitstream» and «Vera» | `sws-editor/public/fonts/DejaVu*.woff2` | Ubuntu package `fonts-dejavu-core` | `DejaVu-LICENSE.txt`; on the panel `/usr/share/doc/fonts-dejavu-core/copyright` |
| DSEG7 Classic, DSEG14 Classic v0.46 | `OFL-1.1` | «DSEG» | `sws-editor/public/fonts/DSEG*.ttf` | `sws-runtime/crates/sws-lvgl-viewer/assets/fonts/DSEG*.ttf` | `DSEG-LICENSE.txt` |
| DotGothic16 | `OFL-1.1` | none | `sws-editor/public/fonts/DotGothic16-Regular.woff2` | `.../assets/fonts/DotGothic16-Regular.ttf` | `DotGothic16-OFL.txt` |
| Noto Emoji (outline) | `OFL-1.1` | none | `sws-editor/public/fonts/NotoEmoji-Regular.ttf` | `.../assets/fonts/NotoEmoji-Regular.ttf` | `NotoEmoji-OFL.txt` |
| IBM Plex Sans, IBM Plex Mono (`@fontsource` 5.x) | `OFL-1.1` | none in the `@fontsource` copy (see below) | `dist/assets/ibm-plex-*.woff2` (hashed name) | not used | `IBMPlexSans-OFL.txt`, `IBMPlexMono-OFL.txt` in `public/fonts`; in `dist/assets` with a hash (`IBMPlexSans-OFL-<hash>.txt`) |

The generic OFL-1.1 text is in [licenses/OFL-1.1.txt](licenses/OFL-1.1.txt). The
per-font files add the copyright line of each font.

The LVGL C library (crate `lvgl-sys`) also compiles in its built-in font
`lv_font_montserrat_14` (`LV_FONT_MONTSERRAT_14 1` in `lv_conf.h`): Montserrat with
Font Awesome 5 Free glyphs, as bitmaps, both `OFL-1.1`. It is not a font file of
ClearHMI: the notices file (`THIRD-PARTY-NOTICES.txt`) lists it under `lvgl-sys`, with
the two copyright lines and the OFL text (`CRATE_FONT_TEXTS` in
`scripts/licenze_terze_parti.py`).

## Modifications

- **DSEG**: none. The licence reserves the name «DSEG», and a reduced or converted
  copy is a Modified Version that cannot keep it. So the browser serves the
  original `.ttf` files of the panel, byte for byte (`cmp` in `check_font.sh`).
- **DotGothic16**: reduced with `pyftsubset` to Latin, punctuation and technical
  symbols (ranges in `sws-runtime/crates/sws-lvgl-viewer/assets/fonts/README.md`).
  No Reserved Font Name: allowed (checked 17-12-2026).
- **Noto Emoji**: the variable `NotoEmoji[wght].ttf` of google/fonts, unchanged.
- **DejaVu**: converted to woff2 for the browser. The Bitstream Vera licence allows
  changes when the name does not contain «Bitstream» or «Vera».
- **IBM Plex**: Latin woff2 subsets of `@fontsource`, unchanged by ClearHMI. The
  `@fontsource` LICENSE has no Reserved Font Name; the upstream IBM repository
  reserves «Plex». This point is on the list for the lawyer (`docs/legale/LEGGIMI.md`).

## Where the texts travel

- Browser (cloud, panel, Tiny TY): `sws-editor/public/fonts/*.txt` → `dist/fonts/`;
  the Vite plugin `plexLicences` in `sws-editor/vite.config.ts` also writes the
  two Plex texts into `dist/assets/`, next to the hashed woff2 files. There they
  get a hash too: the runtime tells browsers to keep `/assets/` for one year, and
  a fixed name would keep an old text after an update.
- Public manual (`sws.soligo.net/manuale/`, 18-12-2026): `scripts/manuale/genera_sito.sh`
  copies the IBM Plex woff2 files that `scripts/manuale/tema/assets/sws/sws.css` names
  from `sws-editor/node_modules/@fontsource`, and the two Plex texts of
  `sws-editor/public/fonts`, into `assets/sws/` of the site. The manual is not a copy
  of ClearHMI: the table above does not list it.
- Panel image and Tiny TY package: `scripts/build_container.sh`,
  `scripts/build_container_x86_64.sh` and `scripts/pacchetto_tiny_ty.sh` copy
  `assets/fonts/*.txt` into `/etc/hmi/fonts` with the fonts.
