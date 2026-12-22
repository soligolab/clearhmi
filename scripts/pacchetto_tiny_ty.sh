#!/usr/bin/env bash
#
# Il pacchetto di SWS per i Tiny TY (armv7, Ubuntu 22.04 armhf, niente podman):
# binari, pagine web, template, catalogo, font, RestrictedPython e
# l'installatore di deploy/tiny-ty/. Piano
# docs/archive/2026-10-30-sws-lvgl-sul-tiny-ty.md, passo 3.
#
# Uso:
#   ./scripts/pacchetto_tiny_ty.sh             # build armv7 + SPA + pacchetto
#   ./scripts/pacchetto_tiny_ty.sh --no-rust   # riusa dist/armv7/
#   ./scripts/pacchetto_tiny_ty.sh --no-spa    # riusa editor/dist/
#
# Esce in dist/clearhmi-<versione>-tiny-ty-armv7.tar.gz. Sul dispositivo:
#   scp -O dist/clearhmi-*-tiny-ty-armv7.tar.gz pixsys@<indirizzo>:/var/tmp/
#   ssh pixsys@<indirizzo> 'cd /var/tmp && tar xzf clearhmi-*-tiny-ty-armv7.tar.gz && sudo ./clearhmi-*-tiny-ty-armv7/install.sh'
# `-O`: tyx_panelcontrol spegne SFTP. /var/tmp: /tmp è di 32 MB e la home di
# pixsys, sull'immagine di Pixsys, è di root (ty570-1ad-p1.md, punti 1 e 16).
#
# Niente canale di aggiornamento ancora: un aggiornamento è un pacchetto nuovo
# installato sopra (passo 5 del piano, da decidere).

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(cd "$SCRIPT_DIR/.." && pwd)"
BUILD_RUST=1
BUILD_SPA=1
# RestrictedPython: la stessa soglia dell'immagine (Containerfile.base.aarch64).
RESTRICTED="RestrictedPython>=7.0"

for a in "$@"; do
    case "$a" in
        --no-rust) BUILD_RUST=0 ;;
        --no-spa)  BUILD_SPA=0 ;;
        -h|--help) sed -n '2,19p' "$0"; exit 0 ;;
        *) echo "argomento sconosciuto: $a" >&2; exit 2 ;;
    esac
done

# The product version is the `VERSION` file (22-11-2026): scripts/versione.sh.
"$REPO/scripts/versione.sh" --controlla >&2
VERSIONE="$("$REPO/scripts/versione.sh")"
NOME="clearhmi-${VERSIONE}-tiny-ty-armv7"
DIST="$REPO/dist"
STAGE="$DIST/$NOME"

[ "$BUILD_RUST" -eq 0 ] || "$REPO/scripts/build_armv7.sh"
for b in clearhmi-runtime clearhmi-lvgl-viewer; do
    [ -x "$DIST/armv7/$b" ] || { echo "ERRORE: manca dist/armv7/$b (lancia senza --no-rust)" >&2; exit 1; }
done

[ "$BUILD_SPA" -eq 0 ] || (cd "$REPO/editor" && pnpm build)
[ -f "$REPO/editor/dist/index.html" ] || { echo "ERRORE: manca editor/dist (lancia senza --no-spa)" >&2; exit 1; }

echo "==> $STAGE"
rm -rf "$STAGE"
mkdir -p "$STAGE/bin" "$STAGE/www" "$STAGE/templates" "$STAGE/catalogo" "$STAGE/fonts" "$STAGE/python"

install -m 755 "$DIST/armv7/clearhmi-runtime" "$DIST/armv7/clearhmi-lvgl-viewer" "$STAGE/bin/"
install -m 755 "$REPO/deploy/tiny-ty/clearhmi-runtime-launch.sh" \
    "$REPO/deploy/tiny-ty/clearhmi-lvgl-viewer-launch.sh" \
    "$REPO/deploy/tiny-ty/hmi-hw-access.sh" \
    "$REPO/deploy/tiny-ty/hmi-diagnostics" \
    "$REPO/deploy/tiny-ty/hmi-start" "$STAGE/bin/"
install -m 755 "$REPO/deploy/tiny-ty/install.sh" \
    "$REPO/deploy/tiny-ty/prepara-dispositivo.sh" \
    "$REPO/deploy/tiny-ty/remove-panelcontrol.sh" "$STAGE/"
install -m 644 "$REPO/deploy/tiny-ty/clearhmi-runtime.service" \
    "$REPO/deploy/tiny-ty/clearhmi-lvgl-viewer.service" \
    "$REPO/deploy/tiny-ty/clearhmi-usb-power.service" \
    "$REPO/deploy/tiny-ty/clearhmi-setup-watch.service" \
    "$REPO/deploy/tiny-ty/99-hmi-tiny-ty.rules" \
    "$REPO/deploy/tiny-ty/50-hmi-control-panel.pkla" \
    "$REPO/deploy/tiny-ty/50-hmi-control-panel.rules" "$STAGE/"

cp -r "$REPO/editor/dist/." "$STAGE/www/"
cp -r "$REPO/examples/templates/." "$STAGE/templates/"
cp -r "$REPO/catalogo/." "$STAGE/catalogo/"

# I font che apt non porta, come nell'immagine (build_container.sh): emoji,
# segmenti e matrice di punti, con le loro licenze. I DejaVu sono di sistema.
FONTS="$REPO/runtime/crates/hmi-lvgl-viewer/assets/fonts"
install -m 644 "$FONTS/NotoEmoji-Regular.ttf" "$FONTS"/DSEG*.ttf \
    "$FONTS/DotGothic16-Regular.ttf" "$FONTS"/*.txt "$STAGE/fonts/"

# La ruota pura Python, scelta per l'interprete del Tiny TY (3.10), non per
# quello di questa macchina.
python3 -m pip download --quiet --only-binary=:all: --no-deps \
    --python-version 3.10 --platform any "$RESTRICTED" -d "$STAGE/python"

# The licence of SWS and, next to it, the third-party notices (17-12-2026):
# www/ has them too, but the root of the package is where a reader looks.
install -m 644 "$REPO/LICENSE" "$REPO/LICENSING.md" \
    "$REPO/editor/public/THIRD-PARTY-NOTICES.txt" "$STAGE/"
# The Wi-Fi firmware Pixsys' image lacks (see install.sh, «Firmware Wi-Fi»).
cp -r "$REPO/deploy/tiny-ty/firmware" "$STAGE/firmware"
echo "$VERSIONE ($(git -C "$REPO" rev-parse --short HEAD))" > "$STAGE/VERSIONE"

(cd "$DIST" && tar czf "$NOME.tar.gz" "$NOME")
rm -rf "$STAGE"
echo "==> dist/$NOME.tar.gz ($(du -h "$DIST/$NOME.tar.gz" | cut -f1))"
