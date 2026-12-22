#!/usr/bin/env bash
#
# Costruisce l'immagine container aarch64 del runtime SWS e — con --push — la
# pubblica sul registry, che è la strada normale per portarla sui dispositivi.
#
# L'immagine NON compila nulla: incarta il binario aarch64 già compilato e la SPA
# già buildata. Compilare Rust dentro un'immagine arm64 emulata richiederebbe
# ore (è quello che faceva il vecchio percorso QEMU: 51 minuti, e per giunta a
# opt-level 0 — vedi Q53).
#
# COME NASCE IL BINARIO (Q53, 2026-09-10): in un container di build x86_64 con
# la toolchain Ubuntu per arm64 (deploy/container/
# Containerfile.aarch64-cross.builder): cross-compilazione nativa, ottimizzata,
# in minuti, senza SDK Pixsys e senza QEMU, contro le stesse librerie
# (ubuntu:24.04, glibc 2.39, Python 3.12) dell'immagine finale. L'unica
# immagine aarch64: vale per i pannelli Pixsys e per qualunque board arm64.
#
# **È l'unico percorso.** Fino al 14-09-2026 ne convivevano altri due — `--sdk`
# con l'SDK Yocto Pixsys e la build QEMU emulata — tenuti «finché il cross-build
# non è provato sul campo». La prova è arrivata (WP630, 10-09: runtime su in
# 0,30 s all'1,2 % di un core), e con essa la fase due di Q53: tre percorsi che
# producono la stessa immagine sono tre modi di sbagliarsi, e uno solo dei tre
# era ottimizzato. Gli alias `-arm64-generic` restano pubblicati: i dispositivi
# installati con quel riferimento continuano ad aggiornarsi.
#
# La SPA è DENTRO l'immagine dal 2026-07-30: col registry i layer si
# deduplicano, quindi un frontend nuovo trasferisce ~0,4 MB e non l'immagine
# intera, e sul dispositivo non c'è un secondo artefatto da copiare.
#
# Due modi di consegnare l'immagine:
#
#   --push        → registry (default ghcr.io/soligolab/clearhmi-runtime), poi sul
#                   dispositivo `install-container.sh --pull`. Un aggiornamento
#                   scarica il solo layer cambiato.
#   (default)     → archivio dist/clearhmi-runtime-<versione>-aarch64-image.tar.gz
#                   da copiare via scp: il ripiego per un dispositivo senza
#                   rete verso il registry.
#
# Uso:
#   ./scripts/build_container.sh                    # cross-build in container + immagine + archivio
#   ./scripts/build_container.sh --push             # ...e pubblica sul registry
#   ./scripts/build_container.sh --no-save --push    # solo pubblicazione, nessun archivio
#   ./scripts/build_container.sh --no-rust          # riusa il binario aarch64 esistente
#   ./scripts/build_container.sh --no-spa           # riusa editor/dist così com'è
#   ./scripts/build_container.sh --registry REF     # altro repository di destinazione
#   ./scripts/build_container.sh --out DIR          # directory di output (default dist/)
#   ./scripts/build_container.sh --no-lvgl          # NON includere sws-lvgl-viewer
#
# L'immagine porta ENTRAMBI i runtime per default dal 2026-08-24 (decisione del
# maintainer): sui dispositivi si deve poter provare sia il runtime web sia
# quello LVGL, e pubblicarne una senza viewer costringerebbe a un secondo giro.
# L'ENTRYPOINT resta sws-runtime; il viewer si lancia come secondo container con
# `--entrypoint sws-lvgl-viewer`. `--no-lvgl` resta come uscita di sicurezza.
#
# Requisiti: podman e rete (ubuntu:24.04, ports.ubuntu.com, crates.io); pnpm
#            per la SPA (salvo --no-spa); emulazione QEMU per arm64 registrata
#            sull'host per il solo passo `apt-get` dell'immagine finale
#            (`ls /proc/sys/fs/binfmt_misc/qemu-aarch64`); con --push un
#            `podman login` già fatto.

set -euo pipefail
. "$(dirname "$0")/lib_old_names.sh"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(cd "$SCRIPT_DIR/.." && pwd)"
# shellcheck source=lib_build.sh
. "$SCRIPT_DIR/lib_build.sh"
# The memory limit of the build containers (lib_build.sh, podman_memoria).
mapfile -t MEMORIA < <(podman_memoria)
# The system image this build starts from, read now: a missing digest stops
# the build before the compilation, not after it.
BASE="$(base_ref arm64)" || exit 1

usage() {
    sed -n '2,59p' "${BASH_SOURCE[0]}" | sed 's/^#//; s/^ //'
}

BUILD_RUST=1
BUILD_SPA=1
SAVE=1
PUSH=0
WITH_LVGL=1
REGISTRY_DEFAULT="ghcr.io/soligolab/clearhmi-runtime"
REGISTRY="$REGISTRY_DEFAULT"
# Until 2.30 every tag is published under the old name too: the panels on 2.28
# and earlier follow ghcr.io/soligolab/sws-runtime (decision 3 of 20-12-2026,
# docs/plans/2026-12-20-rinomina-clearhmi.md). Step B5 removes it.
REGISTRY_BEFORE="ghcr.io/soligolab/sws-runtime"
OUT_DIR="$REPO/dist"
SPA_DIST="$REPO/editor/dist"
TARGET_TRIPLE="aarch64-unknown-linux-gnu"
BUILDER_IMAGE="sws-runtime-builder:aarch64-cross"
# Cartelle di lavoro del cross-build, dentro il repo e in .gitignore: cargo le
# tiene incrementali fra una build e l'altra (la prima è lunga, le altre no).
CROSS_TARGET="$REPO/runtime/target-container-aarch64-cross"
CROSS_TARGET_LVGL="$REPO/runtime/crates/hmi-lvgl-viewer/target-container-aarch64-cross"
CROSS_CARGO_HOME="$REPO/.cargo-container-aarch64-cross"

while [ $# -gt 0 ]; do
    case "$1" in
        -h|--help)   usage; exit 0 ;;
        --no-rust)   BUILD_RUST=0; shift ;;
        --no-spa)    BUILD_SPA=0;  shift ;;
        --no-save)   SAVE=0;       shift ;;
        --push)      PUSH=1;       shift ;;
        # Accettata e senza effetto: era il modo di chiederlo.
        --with-lvgl) WITH_LVGL=1;  shift ;;
        --no-lvgl)   WITH_LVGL=0;  shift ;;
        # Ritirata il 14-09-2026 (fase due di Q53): vedi l'intestazione.
        --sdk)
            echo "ERRORE: --sdk è stata rimossa il 14-09-2026 (fase due di Q53)." >&2
            echo "        Il binario aarch64 si cross-compila in un container Ubuntu:" >&2
            echo "        ottimizzato, in minuti, senza SDK Pixsys. Lancia senza flag." >&2
            echo "        La build nativa con l'SDK esiste ancora per i pacchetti non" >&2
            echo "        container: scripts/yocto/build.sh, docs/YOCTO_CROSSCOMPILE.md." >&2
            exit 1 ;;
        --registry)  REGISTRY="$2"; shift 2 ;;
        --out)       OUT_DIR="$2"; shift 2 ;;
        *) echo "Flag non riconosciuta: $1 (--help per l'elenco)" >&2; exit 1 ;;
    esac
done

# L'albero del cross-build è suo: separato da `runtime/target/`, che è
# quello delle build native dell'host. Mescolarli farebbe incartare un binario
# x86_64 credendolo aarch64.
# BIN and LVGL_BIN: set once the version is known, under the cargo profile it
# picks (`release/` or `dev-image/`).

# ── Controlli preliminari alla pubblicazione ──────────────────────────────────
# Tutti PRIMA della build: una cross-compilazione dura minuti, e scoprire alla
# fine che manca il login (o che l'albero è sporco) è tempo buttato.
GIT_SHA=""
if [ "$PUSH" -eq 1 ]; then
    # L'immagine porta un tag col commit da cui nasce. Con l'albero sporco quel
    # tag sarebbe una bugia: il contenuto pubblicato non corrisponderebbe a
    # nessun commit, e mesi dopo non ci sarebbe modo di sapere cosa contiene.
    if [ -n "$(cd "$REPO" && git status --porcelain 2>/dev/null)" ]; then
        echo "ERRORE: l'albero di lavoro ha modifiche non committate." >&2
        echo "        Il tag di provenienza dell'immagine indicherebbe un commit che non" >&2
        echo "        contiene ciò che stai pubblicando. Committa (o metti da parte) prima." >&2
        (cd "$REPO" && git status --short) >&2
        exit 1
    fi
    GIT_SHA=$(cd "$REPO" && git rev-parse --short HEAD)

    REGISTRY_HOST="${REGISTRY%%/*}"
    if ! podman login --get-login "$REGISTRY_HOST" >/dev/null 2>&1; then
        echo "ERRORE: nessun login su $REGISTRY_HOST." >&2
        echo "        podman login $REGISTRY_HOST -u <utente>" >&2
        echo "        (token con write:packages; incollalo al prompt, MAI in --password:" >&2
        echo "         finirebbe nella history della shell e nell'output di ps)" >&2
        echo "        Procedura completa: docs/DEPLOY_CONTAINER_AARCH64.md §Pubblicare." >&2
        exit 1
    fi
fi

# The product version is the `VERSION` file (22-11-2026), not Cargo.toml,
# which carries only the release number: see scripts/versione.sh.
"$REPO/scripts/versione.sh" --controlla >&2
VERSION="$("$REPO/scripts/versione.sh")"
# The cargo profile follows the version (22-11-2026): dev-image for a -dev, on
# all the cores; release for rc and release (scripts/lib_build.sh).
PROFILO="$(profilo_cargo "$VERSION")"
BIN="$CROSS_TARGET/$TARGET_TRIPLE/$PROFILO/clearhmi-runtime"
LVGL_BIN="$CROSS_TARGET_LVGL/$TARGET_TRIPLE/$PROFILO/clearhmi-lvgl-viewer"
IMPRONTA_FILE="$CROSS_TARGET/.impronta-$PROFILO"
if [ "$PUSH" -eq 1 ]; then controlla_pubblicazione "$VERSION"; fi
# Il suffisso di architettura è nel tag LOCALE, non solo in quelli del
# registry: senza, una build x86_64 si prende lo stesso nome e
# `podman run sws-runtime:<versione>` dà quella costruita per ultima.
# Capitato davvero il 2026-07-31, costruendo le due immagini di seguito.
IMAGE="clearhmi-runtime:${VERSION}-arm64"

echo "==> SWS runtime container image ${VERSION} (linux/arm64, cross-build)"

# ── 1. La SPA ─────────────────────────────────────────────────────────────────
# Outside the Rust block since 22-11-2026: with --no-rust it was skipped too,
# and the image went out with an old SPA (the defect the build seed found).
if [ "$BUILD_SPA" -eq 1 ]; then
    echo "==> [1b/4] pnpm build (SPA)"
    if [ ! -d "$REPO/editor/node_modules" ]; then
        (cd "$REPO/editor" && pnpm install)
    fi
    (cd "$REPO/editor" && pnpm build)
fi

# ── 1. Il binario aarch64 ─────────────────────────────────────────────────────
IMPRONTA="$(impronta_rust arm64 "$PROFILO" "$REPO/deploy/container/Containerfile.aarch64-cross.builder")"
if [ "$BUILD_RUST" -eq 1 ] && [ "${HMI_FORZA_RUST:-0}" != "1" ] && rust_aggiornato "$IMPRONTA_FILE" "$IMPRONTA" \
        && [ -f "$BIN" ] && { [ "$WITH_LVGL" -eq 0 ] || [ -f "$LVGL_BIN" ]; }; then
    # Same Rust as the last build that succeeded: the binaries are those. Since
    # part 1 the version is not compiled in, so a new -dev.N or -rc.N reuses them.
    echo "==> [1/4] Rust invariato dall'ultima build ($PROFILO, impronta $IMPRONTA): binari riusati"
    BUILD_RUST=0
fi
if [ "$BUILD_RUST" -eq 1 ]; then
    # Il builder: un'immagine x86_64 con gcc per aarch64 e le librerie :arm64 di
    # Ubuntu 24.04 in multiarch. Si ricostruisce solo se il Containerfile cambia
    # (podman usa la cache dei layer); la prima volta scarica qualche centinaio
    # di MB da ports.ubuntu.com.
    # `--platform linux/amd64` anche qui, oltre che nel FROM del Containerfile:
    # il tag locale `ubuntu:24.04` cambia architettura a ogni pull con
    # `--platform` diverso (l'immagine finale lo tira per arm64), e senza
    # dirlo podman costruirebbe il builder sulla base sbagliata — successo al
    # primo giro del maintainer, 2026-09-10. `--network host` come gli altri
    # builder: la rete bridge rootless a volte non risolve ports.ubuntu.com.
    echo "==> [1a/4] immagine builder $BUILDER_IMAGE (x86_64 → aarch64, toolchain Ubuntu)"
    nomina_stadio_sysroot "$REPO/deploy/container/Containerfile.aarch64-cross.builder" \
        "sws-runtime-builder:aarch64-sysroot" linux/amd64
    podman build --platform linux/amd64 --network host -t "$BUILDER_IMAGE" \
        -f "$REPO/deploy/container/Containerfile.aarch64-cross.builder" \
        "$REPO/deploy/container"

    # Stesso invito che fa la build nativa (scripts/yocto/build.sh): le patch
    # al codice LVGL vendorizzato devono essere applicate, perché cargo non si
    # accorge se qualcuno le toglie — vedi Q22.
    if [ "$WITH_LVGL" -eq 1 ]; then
        echo "==> [1c/4] verifica delle patch al codice vendorizzato"
        "$REPO/scripts/check_vendor_patches.sh" || {
            echo "ERRORE: patch al codice vendorizzato mancanti — build interrotta." >&2
            echo "        Riapplica con: ./scripts/check_vendor_patches.sh --apply" >&2
            exit 1
        }
    fi

    # Rootless va bene: qui non si esegue niente di arm64, si compila soltanto.
    # `--network host` per crates.io e per il DNS: la rete bridge di podman
    # rootless a volte non risolve, e una build che muore su un download non
    # dice niente di utile. `:Z` per gli host con SELinux, innocuo altrove.
    echo "==> [1d/4] cargo build --profile $PROFILO --target $TARGET_TRIPLE -p hmi-runtime (nel builder)"
    podman run --rm ${MEMORIA[@]+"${MEMORIA[@]}"} --network host \
        -v "$REPO":/src:Z \
        -w /src/runtime \
        -e CARGO_HOME=/src/.cargo-container-aarch64-cross \
        -e CARGO_TARGET_DIR=/src/runtime/target-container-aarch64-cross \
        "$BUILDER_IMAGE" \
        cargo build --profile "$PROFILO" --target "$TARGET_TRIPLE" -p hmi-runtime

    if [ "$WITH_LVGL" -eq 1 ]; then
        # Con la cartella del crate come working directory, non da --manifest-path:
        # il suo .cargo/config.toml imposta DEP_LV_CONFIG_PATH relativo alla cwd,
        # e cargo lo cerca risalendo da lì (stessa cosa in yocto/build.sh).
        echo "==> [1e/4] cargo build --profile $PROFILO --target $TARGET_TRIPLE (sws-lvgl-viewer, nel builder)"
        podman run --rm ${MEMORIA[@]+"${MEMORIA[@]}"} --network host \
            -v "$REPO":/src:Z \
            -w /src/runtime/crates/hmi-lvgl-viewer \
            -e CARGO_HOME=/src/.cargo-container-aarch64-cross \
            -e CARGO_TARGET_DIR=/src/runtime/crates/hmi-lvgl-viewer/target-container-aarch64-cross \
            "$BUILDER_IMAGE" \
            cargo build --profile "$PROFILO" --target "$TARGET_TRIPLE"
    fi
    segna_rust "$IMPRONTA_FILE" "$IMPRONTA"
else
    echo "==> [1/4] Rust non ricompilato"
fi

[ -f "$BIN" ]                || { echo "ERROR: missing $BIN" >&2; exit 1; }
[ -f "$SPA_DIST/index.html" ] || { echo "ERROR: missing SPA at $SPA_DIST (drop --no-spa)" >&2; exit 1; }
if [ "$WITH_LVGL" -eq 1 ]; then
    [ -f "$LVGL_BIN" ] || { echo "ERROR: missing $LVGL_BIN (usa --no-lvgl per costruire senza)" >&2; exit 1; }
fi

# Guard against the classic mistake of feeding the host binary to an arm64
# image: it would build fine and fail only at `podman run` on the device.
for b in "$BIN" $( [ "$WITH_LVGL" -eq 1 ] && echo "$LVGL_BIN" ); do
    if ! file "$b" | grep -q "ARM aarch64"; then
        echo "ERROR: $b is not an aarch64 binary:" >&2
        file "$b" >&2
        exit 1
    fi
done

# Il binario deve girare sulla base dell'immagine finale (ubuntu:24.04: glibc
# 2.39, Python 3.12): un simbolo più nuovo o una libpython diversa passerebbero
# la build e fallirebbero al primo `podman run` sul dispositivo. Il controllo
# è lo stesso di docs/DEPLOY_CONTAINER_AARCH64.md §«Perché ubuntu:24.04».
if command -v readelf >/dev/null 2>&1; then
    GLIBC_MAX="$(readelf -V "$BIN" | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1)"
    if [ -n "$GLIBC_MAX" ] && [ "$(printf '%s\n' "${GLIBC_MAX#GLIBC_}" 2.39 | sort -V | tail -1)" != "2.39" ]; then
        echo "ERROR: $BIN richiede $GLIBC_MAX, l'immagine (ubuntu:24.04) ha glibc 2.39." >&2
        exit 1
    fi
    if ! readelf -d "$BIN" | grep -q 'libpython3\.12'; then
        echo "ERROR: $BIN non linka libpython3.12 (readelf -d), l'immagine ha Python 3.12:" >&2
        readelf -d "$BIN" | grep NEEDED >&2
        exit 1
    fi
    echo "    binario: aarch64, glibc ≤ ${GLIBC_MAX:-?}, libpython3.12 — combacia con ubuntu:24.04"
fi

# ── 2. Stage the build context ────────────────────────────────────────────────
# A dedicated staging dir keeps the context at ~40 MB. Building from the repo
# root would tar up target/ and node_modules — gigabytes.
CTX="$OUT_DIR/container-context"
echo "==> [2/4] staging build context in $CTX"
rm -rf "$CTX"
mkdir -p "$CTX/bin" "$CTX/templates" "$CTX/catalogo" "$CTX/www" "$CTX/fonts"
install -m 755 "$BIN" "$CTX/bin/clearhmi-runtime"
# The old names, for the units written before the rename (until 2.30).
ln -s clearhmi-runtime "$CTX/bin/sws-runtime"
if [ "$WITH_LVGL" -eq 1 ]; then
    install -m 755 "$LVGL_BIN" "$CTX/bin/clearhmi-lvgl-viewer"
    ln -s clearhmi-lvgl-viewer "$CTX/bin/sws-lvgl-viewer"
    # Font emoji (T-71): non è un pacchetto apt come fonts-dejavu-core, va
    # vendorizzato — vedi lvgl_font.rs per il perché (contorni, non a colori).
    # fonts/ resta vuota con --no-lvgl: il COPY nel Containerfile deve avere
    # una cartella su cui atterrare in entrambi i casi.
    install -m 644 \
        "$REPO/runtime/crates/hmi-lvgl-viewer/assets/fonts/NotoEmoji-Regular.ttf" \
        "$CTX/fonts/NotoEmoji-Regular.ttf"
    # I font dell'elenco che apt non porta (18-10-2026, tests/fixtures/font.json):
    # segmenti e matrice di punti, con le loro licenze. I DejaVu arrivano da
    # fonts-dejavu-core.
    install -m 644 "$REPO"/runtime/crates/hmi-lvgl-viewer/assets/fonts/DSEG*.ttf \
        "$REPO"/runtime/crates/hmi-lvgl-viewer/assets/fonts/DotGothic16-Regular.ttf \
        "$REPO"/runtime/crates/hmi-lvgl-viewer/assets/fonts/*.txt "$CTX/fonts/"
fi
cp -r "$REPO/examples/templates/." "$CTX/templates/"
cp -r "$REPO/catalogo/." "$CTX/catalogo/"
cp "$REPO/deploy/container/ssh_known_hosts" "$CTX/ssh_known_hosts"
# La licenza nell'immagine (10-11-2026): Containerfile → /usr/share/hmi/licenza/.
# The third-party notices go next to it (17-12-2026): the SPA in www/ has them
# too, but an image without a browser must carry them in a fixed place.
mkdir -p "$CTX/licenza"
install -m 644 "$REPO/LICENSE" "$REPO/LICENSING.md" \
    "$REPO/editor/public/THIRD-PARTY-NOTICES.txt" "$CTX/licenza/"
cp -r "$SPA_DIST/." "$CTX/www/"
# I quadlet e l'installer viaggiano dentro l'immagine (02-10-2026, piano del
# quadlet che viaggia): dopo un `podman auto-update` il runtime sa qual è il
# quadlet giusto per la versione che gira, e lo sa riscrivere dal pannello.
mkdir -p "$CTX/quadlet"
install -m 644 "$REPO/deploy/container/clearhmi-runtime.container" "$REPO/deploy/container/clearhmi-lvgl-viewer.container" "$CTX/quadlet/"
# E dal 03-10-2026 lo script delle immagini: stato, pulizia e ritorno alla
# versione precedente dopo un aggiornamento (conferma_aggiornamento.rs).
install -m 755 "$REPO/deploy/container/install-container.sh" "$REPO/deploy/container/immagini.sh" "$REPO/deploy/container/fiducia-browser.sh" "$CTX/quadlet/"
install -m 644 "$REPO/deploy/container/clearhmi-trust.path" "$REPO/deploy/container/clearhmi-trust.service" "$CTX/quadlet/"
QUADLET="$(sed -n 's/^Description=.*\[quadlet \([0-9]*\)\].*/\1/p' "$REPO/deploy/container/clearhmi-runtime.container")"

# ── 3. Build the image ────────────────────────────────────────────────────────
# --format docker is required, not cosmetic: HEALTHCHECK has no place in the
# OCI image spec, so with the default (oci) podman drops it with a warning and
# `podman ps` would never report healthy.
# Il changelog viaggia **dentro** l'immagine (decisione 42, 28-09-2026): prima
# di aggiornare un pannello si vuole leggere cosa cambia, e il runtime lo legge
# dal registry come etichetta — pochi KB, nessun pull dell'immagine. Gli avvisi
# di compatibilità stanno in un'etichetta a parte perché sono ciò che non si
# deve perdere saltando versioni (decisione 43).
# Dal 28-09-2026 non la sezione del CHANGELOG (per chi sviluppa, illeggibile su
# un pannello) ma le Novità brevi di NOVITA.yaml, in italiano e inglese
# (decisioni 55-58). Una -rc porta quelle della release a cui arriverà.
NOVITA_IT="$(python3 "$REPO/scripts/novita.py" "$VERSION" it || true)"
NOVITA_EN="$(python3 "$REPO/scripts/novita.py" "$VERSION" en || true)"
COMPAT_IT="$(python3 "$REPO/scripts/novita.py" "$VERSION" it --compat || true)"
COMPAT_EN="$(python3 "$REPO/scripts/novita.py" "$VERSION" en --compat || true)"
if [ -z "$NOVITA_IT" ]; then
    echo "    avviso: NOVITA.yaml non ha le Novità di $VERSION — l'immagine non le porterà" >&2
fi

echo "    base: $BASE"
echo "==> [3/4] podman build --platform linux/arm64 -t $IMAGE"
podman build --platform linux/arm64 --format docker \
    --build-arg "BASE=$BASE" \
    --build-arg "HMI_VERSION=$VERSION" \
    --build-arg "HMI_NOVITA_IT=$NOVITA_IT" \
    --build-arg "HMI_NOVITA_EN=$NOVITA_EN" \
    --build-arg "HMI_COMPAT_IT=$COMPAT_IT" \
    --build-arg "HMI_COMPAT_EN=$COMPAT_EN" \
    --build-arg "HMI_QUADLET=$QUADLET" \
    -t "$IMAGE" \
    -f "$REPO/deploy/container/Containerfile.aarch64" \
    "$CTX"
rm -rf "$CTX"

# ── 4a. Pubblicazione sul registry ────────────────────────────────────────────
# Due tag per la stessa immagine: uno mobile che i dispositivi seguono, uno
# immutabile che dice da quale commit nasce. Senza il secondo, fra sei mesi
# "cosa c'è sul dispositivo" non ha risposta.
#
# Il suffisso -arm64 è deliberato: questa NON è una manifest list multi-arch, e
# un tag nudo farebbe fallire un pull su x86 con un errore incomprensibile
# ("no matching manifest"), invece di dire che quell'immagine è solo per arm64.
if [ "$PUSH" -eq 1 ]; then
    TAG_VERSION="${REGISTRY}:${VERSION}-arm64"
    TAG_COMMIT="${REGISTRY}:${GIT_SHA}-arm64"
    # Terzo tag, mobile: è il default di `install-container.sh --pull`, così un
    # dispositivo prende l'ultima pubblicata senza che qualcuno debba ricordarsi
    # di aggiornare un numero dentro lo script a ogni release.
    TAG_LATEST="${REGISTRY}:latest-arm64"
    # I canali dell'aggiornamento del runtime (27-09-2026) sono tag mobili:
    # `latest-arm64` è lo stabile, `rc-arm64` la prova. Una `-rc` sposta solo
    # la prova; una release sposta tutti e due, così il canale di prova non
    # resta mai indietro rispetto allo stabile. Un'altra pre-release (le
    # vecchie `-dev`) non sposta nessun canale.
    # The moving tags (channels) since 22-11-2026: `dev-arm64` for the dev
    # builds, `rc-arm64` for the rc, `latest-arm64` for the releases — each one
    # moved only if this version is the newest the channel admits
    # (scripts/lib_build.sh, tag_mobili). A release with no tag on HEAD never
    # gets here: controlla_pubblicazione refused it.
    TAGS=( "$TAG_VERSION" "$TAG_COMMIT" )
    while read -r m; do [ -n "$m" ] && TAGS+=( "${REGISTRY}:$m" ); done < <(tag_mobili "$VERSION" arm64)
    # Q53: `-arm64-generic` era un'immagine a parte (QEMU, non ottimizzata), e
    # dal 2026-09-10 è la STESSA immagine con un altro nome, così un dispositivo
    # installato con quel riferimento continua ad aggiornarsi. Dal 14-09 la
    # vecchia immagine non esiste più: questo resta un **alias**, e si pubblica
    # sempre. Cade quando nessun dispositivo lo usa più — e per saperlo serve
    # guardare i pull del registry, non indovinare.
    case "$VERSION" in
        *-*) ;;  # pre-release: gli alias `-generic` restano alle release
        *)   TAGS+=( "${REGISTRY}:${VERSION}-arm64-generic" "${REGISTRY}:latest-arm64-generic" ) ;;
    esac
    echo "==> [4/4] pubblicazione su $REGISTRY"
    # The old name first: if the second publication stops, the panels in the
    # field already have the new version.
    if [ "$REGISTRY" = "$REGISTRY_DEFAULT" ]; then REGISTRIES=("$REGISTRY_BEFORE" "$REGISTRY"); else REGISTRIES=("$REGISTRY"); fi
    for r in "${REGISTRIES[@]}"; do
        for t in "${TAGS[@]}"; do
            t="$r:${t##*:}"
            podman tag "$IMAGE" "$t"
            echo "    push $t"
            podman push "$t"
        done
    done
    echo
    echo "    sul dispositivo:  ./install-container.sh --pull            # $TAG_LATEST (stabile)"
    echo "    canale di prova:  ./install-container.sh --pull ${REGISTRY}:rc-arm64"
    echo "    per inchiodare la versione:  ./install-container.sh --pull $TAG_VERSION"
fi

# ── 4b. Archivio trasferibile (ripiego offline) ───────────────────────────────
# Serve solo dove il registry non è raggiungibile: la SPA è dentro l'immagine,
# quindi questo archivio è l'unico artefatto da copiare.
if [ "$SAVE" -eq 1 ]; then
    ARCHIVE="$OUT_DIR/clearhmi-runtime-${VERSION}-aarch64-image.tar"
    echo "==> [4b] podman save → ${ARCHIVE}.gz"
    mkdir -p "$OUT_DIR"
    rm -f "$ARCHIVE" "$ARCHIVE.gz"
    podman save -o "$ARCHIVE" "$IMAGE"
    gzip -f "$ARCHIVE"
    echo
    echo "    $(du -h "$ARCHIVE.gz" | cut -f1)  ${ARCHIVE}.gz"
else
    echo "==> [4b] archivio non prodotto (--no-save)"
fi

echo
echo "==> done. Image: $IMAGE"
