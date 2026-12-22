# Third-party assets and licenses

This directory documents all external assets bundled with ClearHMI that originate
from third-party projects. Every file here corresponds to one upstream library
and lists: source URL, version/commit pinned, license, and which ClearHMI files
contain that library's content.

## Quick reference

| Library | License | ClearHMI path | Doc |
|---------|---------|----------|-----|
| Material Design Icons (Pictogrammers) | Apache 2.0 | `sws-editor/public/images/mdi/` | [mdi.md](mdi.md) |
| Equinor Engineering Symbols | MIT | `sws-editor/public/images/equinor/` | [equinor.md](equinor.md) |
| Tabler Icons | MIT | `sws-editor/public/images/tabler/`, `sws-editor/src/editor/iconeIde.ts` | [tabler.md](tabler.md) |
| Electrical Symbol Library (basverdoes) | CC0 1.0 | `sws-editor/public/images/electrical/` | [electrical.md](electrical.md) |
| DejaVu fonts | Bitstream Vera | `sws-editor/public/fonts/DejaVu*`, panel: `fonts-dejavu-core` | [fonts.md](fonts.md) |
| DSEG7 / DSEG14 Classic (keshikan) | OFL 1.1 (RFN «DSEG») | `sws-editor/public/fonts/DSEG*`, `sws-runtime/crates/sws-lvgl-viewer/assets/fonts/DSEG*` | [fonts.md](fonts.md) |
| DotGothic16 | OFL 1.1 | `sws-editor/public/fonts/DotGothic16*`, `sws-runtime/crates/sws-lvgl-viewer/assets/fonts/DotGothic16*` | [fonts.md](fonts.md) |
| Noto Emoji | OFL 1.1 | `sws-editor/public/fonts/NotoEmoji*`, `sws-runtime/crates/sws-lvgl-viewer/assets/fonts/NotoEmoji*` | [fonts.md](fonts.md) |
| IBM Plex Sans / Mono (`@fontsource`) | OFL 1.1 | npm `@fontsource/ibm-plex-*` → `dist/assets/`, texts in `sws-editor/public/fonts/IBMPlex*-OFL.txt` | [fonts.md](fonts.md) |
| Realtek rtlwifi firmware (Tiny TY package only) | Realtek redistribution licence (binary only) | `deploy/tiny-ty/firmware/` | `deploy/tiny-ty/firmware/LICENCE.rtlwifi_firmware.txt` |

### Only on the public manual

The public manual (`sws.soligo.net/manuale/`) is a static site built by
`scripts/manuale/genera_sito.sh`. It is not a copy of ClearHMI, so its components are
in the subfolder `manuale/`, out of `THIRD-PARTY-NOTICES.txt`. Their licence texts
travel in the site, next to the files (`assets/sws/`).

| Library | License | Site path | Doc |
|---------|---------|-----------|-----|
| Mermaid 11.17.2 (downloaded at build time, integrity checked) | MIT | `assets/sws/mermaid.min.js` | [manuale/mermaid.md](manuale/mermaid.md) |
| IBM Plex Sans / Mono (`@fontsource`, the files of the IDE) | OFL 1.1 | `assets/sws/ibm-plex-*.woff2` | [fonts.md](fonts.md) |

For the vendored process-engineering *symbols* used by the Symbol widget
(not the Image widget), see `sws-editor/public/symbols/ATTRIBUTION.md`.

## Adding new third-party content

1. Confirm the license is permissive (MIT, Apache 2.0, CC0, CC-BY 4.0, BSD,
   and OFL 1.1 for fonts). The licence guard enforces the list (below).
   Reject CC-BY-NC, CC-BY-ND, GPL, AGPL, and "free for personal use" terms.
   Why GPL and AGPL too: from 2.26.0 ClearHMI is dual licensed, AGPL-3.0 or a
   commercial license (`LICENSING.md`). A copyleft asset would fit the AGPL
   copy but block the commercial one; a permissive asset fits both.
2. Create a `third-party/<library>.md` file following the structure of the
   existing ones. The notices generator reads its table: `Project`,
   `Repository`, `SPDX identifier` and `License file` are required, and the
   `## Copyright notice` section gives the copyright line.
3. Copy the license text to `third-party/licenses/<SPDX-ID>.txt` if not
   already present.
4. Add a row to the table above.
5. A font goes in `sws-editor/public/fonts/` and/or
   `sws-runtime/crates/sws-lvgl-viewer/assets/fonts/` with its licence text next
   to it, and gets a row in `scripts/check_font.sh` (`LICENZE`). A font with a
   Reserved Font Name is used unmodified. See [fonts.md](fonts.md).
6. Regenerate the notices file (below). It carries the licence texts and the
   attributions (Apache 2.0 NOTICE files, CC-BY author credits) to every copy
   of ClearHMI: panel image, Tiny TY package, cloud and local IDE.

## The notices file (`THIRD-PARTY-NOTICES.txt`)

`scripts/licenze_terze_parti.py` writes `sws-editor/public/THIRD-PARTY-NOTICES.txt`
from the Rust crates (`cargo tree` on the three shipped targets), the npm
packages (`pnpm licenses list --prod`), the `*.md` files of this folder, the
fonts and the firmware. ClearHMI's own crates are not in it.

Where it travels (17-12-2026):

| Copy of ClearHMI | Where the file is | Who puts it there |
|---|---|---|
| Every installation with the web interface (panel, cloud, local IDE) | `/THIRD-PARTY-NOTICES.txt`, no login, on 7443 and 7444 | Vite copies `public/` into `dist/` |
| Container image (amd64, arm64) | `/usr/share/hmi/licenza/`, next to `LICENSE` and `LICENSING.md` | `scripts/build_container.sh`, `scripts/build_container_x86_64.sh` |
| Tiny TY package | the root of the package, next to `LICENSE` | `scripts/pacchetto_tiny_ty.sh` |
| `build_deploy.sh` packages (runtime, editor) | the root of the package, next to `LICENSE` | `make_package` in `scripts/build_deploy.sh` |

The file starts with a UTF-8 BOM. The server sends it as `text/plain` with no
charset, and the BOM makes browsers read the accents of the Italian header
right. The tests in `sws-runtime/crates/sws-web/src/router.rs`
(`third_party_notices_are_public`) prove it on both ports and on the cloud
gateway. Do not remove the BOM.

Links to the file: the account menu of the IDE and of the console
(«Licenze di terze parti», above the build signature), the card «E i
componenti di terze parti?» of the home page and its footer.

Regenerate it after every `cargo update`, `pnpm update`, new dependency or
change in this folder:

    (cd sws-runtime && cargo fetch --locked)
    python3 -I scripts/licenze_terze_parti.py --scrivi

The output has no date and no version: the same lock files give the same
bytes on every machine. If a crate source is missing on this machine, the
script stops and asks for `cargo fetch --locked`.

A package without a licence file gets the standard text from `licenses/`
and its authors as copyright holders. Exceptions are named in the script:
`CRATE_EXTRA_TEXTS` (C libraries compiled inside a crate: LVGL, SDL),
`CRATE_HEADER_TEXTS` (code by other authors inside LVGL whose licence is only
in a source header: the TLSF allocator, printf, the QR code generator),
`CRATE_FONT_TEXTS` (LVGL's built-in font: Montserrat and Font Awesome glyphs,
OFL-1.1) and `NPM_HEADER_TEXTS` (`qrcode-generator`, whose licence is in its
header). When LVGL is updated or `lv_conf.h` turns on another LVGL library or
built-in font, check these lists.

**MPL-2.0** (`async-opcua`, `serialport`) is allowed: the notices give the
source link of each MPL crate. A change to an MPL crate (a patch in
`patches/`) must be published as source, under MPL-2.0, with the release that
contains it.

## The licence guard (`scripts/check_licenze.sh`)

The guard runs in `scripts/check_static.sh`, offline, in about 7 seconds. It
calls `python3 -I scripts/licenze_terze_parti.py --controlla`, which goes red
in two cases:

- **A licence is not allowed.** The lists are in the script:
  - `ALLOWED`, for every component: MIT, MIT-0, Apache-2.0, BSD-2-Clause,
    BSD-3-Clause, 0BSD, ISC, Zlib, Unicode-3.0, Unicode-DFS-2016, BSL-1.0,
    Unlicense, CDLA-Permissive-2.0 and MPL-2.0;
  - `ASSET_ONLY`, for fonts, icons and images (and the `@fontsource` npm
    packages): OFL-1.1, CC0-1.0, CC-BY-4.0, Bitstream-Vera. CC0 is not a code
    licence: it gives no patent licence;
  - `ALLOWED_EXCEPTIONS` for `WITH`: LLVM-exception;
  - `NAMED_EXCEPTIONS`, by component name and exact licence: the Realtek
    rtlwifi firmware (binary-only redistribution, Tiny TY package only).

  GPL, AGPL, LGPL and every licence not listed pass only inside an OR with an
  allowed licence (`MIT OR GPL-3.0-only` passes, `GPL-3.0-only` does not). A
  component with no SPDX licence is refused. ClearHMI's own crates (the workspace
  members, `AGPL-3.0-only OR LicenseRef-SWS-Commercial`) are left out; a
  workspace member with another licence stops the script.
- **The notices file is out of date.** The guard regenerates the file and
  compares the bytes. It goes red after every change to `Cargo.lock`,
  `pnpm-lock.yaml` or this folder, until somebody runs `--scrivi`. This is
  wanted: regenerate the file in the same commit as the dependency change.
  An editor that removes the BOM or the final newline also makes it red.

Try one expression without the inputs:

    python3 -I scripts/licenze_terze_parti.py --valuta 'MIT OR GPL-3.0-only'
    python3 -I scripts/licenze_terze_parti.py --valuta OFL-1.1 --tipo asset

A new licence in the lists is a decision of the maintainer, not a fix to make
the guard green. The guard also runs the tests of the script
(`tests/python/test_licenze_terze_parti.py`) and its own
(`tests/shell/licenze.sh`): nothing else runs them. It also checks that the
four build scripts of the table above copy the file, and that
`scripts/build_dev.sh` and `scripts/build_rc.sh` run the guard before they build
(log in `tmp/build-<version>-licenze.log`): an image never ships a notices file
the lock files no longer give.
