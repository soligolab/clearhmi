#!/usr/bin/env bash
#
# Riepiloga le immagini container di una versione: quali ci sono, quanto
# pesano, a cosa servono. Si lancia da sé in coda a
# `build_containers_all.sh`, e si può richiamare in qualunque momento senza
# ricostruire niente — non tocca nulla, legge e stampa.
#
# Uso:
#   ./scripts/riepilogo_immagini.sh              # la versione dichiarata in Cargo.toml
#   ./scripts/riepilogo_immagini.sh 2.4.0        # una versione precedente
#   ./scripts/riepilogo_immagini.sh --pubblicate # dì che le tag ghcr sono state pushate
#
# ── Perché legge `dist/` e non solo `podman images` ──────────────────────────
#
# Gli archivi in `dist/` sono la cosa che si copia davvero su un dispositivo, e
# ci sono anche quando l'immagine non è (più) nel deposito locale. Sono loro la
# fonte primaria; `podman images` arricchisce quando l'immagine è raggiungibile.
#
# Il motivo originale era più stringente: fino al 14-09-2026 c'era una terza
# immagine, `arm64-generic`, che si costruiva con `sudo` (QEMU sotto podman
# rootless non attraversa la user namespace) e finiva nel deposito di **root** —
# un `podman images` da utente normale non la vedeva, e un riepilogo ingenuo la
# dava per mancante dopo averla appena costruita. Quell'immagine non esiste più
# (fase due di Q53), ma leggere `dist/` resta la cosa giusta per la ragione
# scritta sopra.
#
# `sudo` non lo chiede mai: un riepilogo che chiede una password non è un
# riepilogo. Se `sudo -n` passa senza chiedere niente, ne approfitta.

set -uo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

PUBBLICATE=0
VERSION=""
for arg in "$@"; do
    case "$arg" in
        --pubblicate) PUBBLICATE=1 ;;
        -h|--help) sed -n '2,28p' "${BASH_SOURCE[0]}" | sed 's/^#//; s/^ //'; exit 0 ;;
        *) VERSION="$arg" ;;
    esac
done

if [ -z "$VERSION" ]; then
    VERSION="$("$REPO_ROOT/scripts/versione.sh")"
fi
REGISTRY="ghcr.io/soligolab/clearhmi-runtime"

# I due gusti, con ciò che li distingue davvero. Il testo sta qui e non nei
# Containerfile perché è la risposta alla domanda «quale copio su questo
# pezzo di ferro?», che nessun file di build si pone.
#
# Erano tre fino al 14-09-2026: la terza, `arm64-generic`, era la stessa
# immagine compilata in un container arm64 emulato con QEMU e **non
# ottimizzata**. Rimossa con la fase due di Q53. Il suo nome sopravvive come
# alias della `-arm64` sul registry, perché i dispositivi installati con quel
# riferimento continuino ad aggiornarsi — ma non è più un'immagine a sé, e
# quindi non è più un gusto.
#
# Campi: <suffisso-immagine>|<suffisso-archivio>|<a cosa serve>|<come è costruita>
GUSTI=(
  "arm64|aarch64|qualunque dispositivo arm64: pannelli Pixsys (PX30, RK3399, RK3588) e board generiche|cross-compilata da x86_64 con la toolchain Ubuntu arm64, ottimizzata; base ubuntu:24.04 come tutte; porta anche sws-lvgl-viewer. latest-arm64-generic è un alias di questa"
  "amd64|x86_64|PC, VM, prove in locale|in container su ubuntu:24.04, nessuna emulazione"
)

byte_umani() {
    local b="$1"
    if   [ "$b" -ge 1073741824 ] 2>/dev/null; then awk -v b="$b" 'BEGIN{printf "%.1f GB", b/1073741824}'
    elif [ "$b" -ge 1048576 ]    2>/dev/null; then awk -v b="$b" 'BEGIN{printf "%.0f MB", b/1048576}'
    else awk -v b="$b" 'BEGIN{printf "%.0f kB", b/1024}'
    fi
}

# La dimensione dell'immagine **decompressa** nel deposito, che è quella che
# occupa sul dispositivo — diversa e molto più grande dell'archivio compresso
# che si copia. Vanno dette entrambe, o il numero sorprende al momento del load.
dimensione_immagine() {
    local rif="$1" out
    out="$(podman image inspect --format '{{.Size}}' "$rif" 2>/dev/null)"
    if [ -z "$out" ] && sudo -n true 2>/dev/null; then
        out="$(sudo -n podman image inspect --format '{{.Size}}' "$rif" 2>/dev/null)"
        [ -n "$out" ] && echo "$out root" && return 0
    fi
    [ -n "$out" ] && echo "$out utente"
}

echo
echo "════════════════════════════════════════════════════════════════════"
echo "  Immagini SWS $VERSION"
echo "════════════════════════════════════════════════════════════════════"

trovate=0
mancanti=()
for g in "${GUSTI[@]}"; do
    IFS='|' read -r suff arch_file scopo costruzione <<< "$g"
    immagine="clearhmi-runtime:${VERSION}-${suff}"
    archivio="$REPO_ROOT/dist/clearhmi-runtime-${VERSION}-${arch_file}-image.tar.gz"

    if [ ! -f "$archivio" ]; then
        mancanti+=("$immagine")
        continue
    fi
    trovate=$((trovate + 1))

    printf '\n  \033[1m%s\033[0m\n' "$immagine"
    printf '    per       %s\n' "$scopo"
    printf '    come      %s\n' "$costruzione"

    a_byte="$(stat -c %s "$archivio" 2>/dev/null || echo 0)"
    printf '    archivio  %s  (%s)\n' "$(byte_umani "$a_byte")" "dist/$(basename "$archivio")"

    letta="$(dimensione_immagine "localhost/$immagine")"
    if [ -n "$letta" ]; then
        printf '    caricata  %s nel deposito (%s)\n' \
            "$(byte_umani "${letta% *}")" "${letta#* }"
    else
        printf '    caricata  non nel deposito locale — c%s solo l%sarchivio\n' "'è" "'"
    fi

    # The base image it starts from (deploy/container/BASE, 27-11-2026).
    base="$(podman image inspect --format '{{index .Labels "net.soligo.sws.base"}}' "localhost/$immagine" 2>/dev/null)"
    [ -n "$base" ] && printf '    base      %s\n' "$base"

    if podman image exists "${REGISTRY}:${VERSION}-${suff}" 2>/dev/null; then
        if [ "$PUBBLICATE" -eq 1 ]; then
            printf '    registry  pubblicata su %s\n' "${REGISTRY}:${VERSION}-${suff}"
            printf '              (anche come :latest-%s e :<commit>-%s)\n' "$suff" "$suff"
        else
            # Etichettata non vuol dire pubblicata: `podman tag` è locale, e
            # verificare il remoto vorrebbe la rete e un login. Lo si dice
            # invece di far credere che sia già su ghcr.
            printf '    registry  etichettata per %s\n' "${REGISTRY}:${VERSION}-${suff}"
            printf '              (etichettata, non necessariamente pushata)\n'
        fi
    fi
done

if [ "$trovate" -eq 0 ]; then
    echo
    echo "  Nessun archivio della $VERSION in dist/."
    echo "  Le versioni che ci sono:"
    ls -1 "$REPO_ROOT/dist/" 2>/dev/null | grep -oE '[0-9]+\.[0-9]+\.[0-9]+' | sort -uV | sed 's/^/    /'
    exit 0
fi

if [ "${#mancanti[@]}" -gt 0 ]; then
    echo
    printf '  \033[33mNon costruite:\033[0m %s\n' "${mancanti[*]}"
    # La nota sull'SDK solo se manca davvero la Pixsys: spiegare la causa
    # sbagliata è peggio che non spiegare niente — manda a cercare un SDK a
    # chi ha solo saltato la x86_64.
    case " ${mancanti[*]} " in
        *"-arm64 "*) echo "  (la aarch64 la costruisce build_container.sh, cross-build in container: niente SDK, niente sudo)" ;;
    esac
fi

# Ciò che vale per tutte e tre, e che è la cosa da ricordare prima di
# aggiornare un pannello: dalla 2.4.0 l'IDE sul dispositivo non c'è più.
cat <<'FINE'

  Tutte, uguali in questo:
    porte      7443 viewer, 7444 gestione remota
    dati       montare /var/hmi/{config,projects,logs}
    IDE        NON c'è: il CMD porta --no-admin (dalla 2.4.0). Sulla 7444
               resta solo la gestione remota che l'editor chiama; aprirla
               col browser non dà l'IDE, e il progetto si modifica
               nell'editor e si deploya
    dentro     binario runtime + SPA + template; niente sorgenti, niente toolchain

  Per installarne una su un dispositivo (rootless, con l'utente limitato):
    dall'editor   Configurazione → Istanza → Device → Installazione, oppure
                  dalla schermata iniziale «Installa runtime»: registry, l'arch
                  la sceglie il dispositivo
    a mano        ssh user@<device> e poi
                  ./install-container.sh --pull ghcr.io/soligolab/clearhmi-runtime:<versione>-arm64
    senza rete    scp dist/clearhmi-runtime-<versione>-<arch>-image.tar.gz user@<device>:/tmp/
                  e ./install-container.sh --image /tmp/clearhmi-runtime-<versione>-<arch>-image.tar.gz
    Mai come root: il container gira nell'utente e il percorso di produzione
    non prevede accessi privilegiati (docs/HOWTO.md §9, CONTEXT).
FINE
echo
