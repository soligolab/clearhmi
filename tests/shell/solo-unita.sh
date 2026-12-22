#!/usr/bin/env bash
#
# `install-container.sh --solo-unita` su un pannello finto (02-10-2026).
#
# HOME di prova con un quadlet «vecchio» (senza versione, immagine del canale di
# prova, dati in un percorso non standard, rete host), e comandi finti nel PATH
# che registrano cosa viene chiamato. Si controlla che i quadlet nuovi portino la
# versione dei template, conservino immagine, dati e rete di quelli installati, e
# che immagine e container NON vengano toccati (niente pull, niente rm).
#
# Lo lancia scripts/check_quadlet.sh. Uso diretto: tests/shell/solo-unita.sh
set -euo pipefail
REPO="$(cd "$(dirname "$0")/../.." && pwd)"
T="$(mktemp -d)"
trap 'rm -rf "$T"' EXIT

export HOME="$T/home"
UNIT_DIR="$HOME/.config/containers/systemd"
mkdir -p "$UNIT_DIR" "$T/bin" "$T/src"
LOG="$T/chiamate.log"

# Comandi finti: registrano e riescono.
for c in podman systemctl loginctl curl busctl; do
    cat > "$T/bin/$c" <<EOF
#!/usr/bin/env bash
echo "$c \$*" >> "$LOG"
case "$c \$1" in
    "podman version") echo "5.2.0" ;;
    "podman image") [ "\$2" = inspect ] && cat "$T/label" 2>/dev/null; exit 0 ;;
    # Like podman 5.7: a transport prefix is refused, the bare name reads the registry.
    "podman manifest") case "\$3" in *://*) exit 125 ;; esac; [ ! -e "$T/registry-closed" ] ;  exit \$? ;;
    "loginctl show-user") echo "Linger=yes" ;;
esac
exit 0
EOF
    chmod +x "$T/bin/$c"
done
# The installer waits for a pairing code that the fake `curl` never gives: the
# number of attempts stays the same, without the seconds between them.
printf '#!/usr/bin/env bash\nexit 0\n' > "$T/bin/sleep"; chmod +x "$T/bin/sleep"
export PATH="$T/bin:$PATH"

# The label of the new family: an image of 2.29 or later (the rename, 20-12-2026).
echo 10 > "$T/label"

# I sorgenti come li copia il runtime: installer + template accanto.
cp "$REPO/deploy/container/install-container.sh" "$REPO/deploy/container/clearhmi-runtime.container" \
   "$REPO/deploy/container/clearhmi-lvgl-viewer.container" "$T/src/"

# Il quadlet «vecchio» installato.
cat > "$UNIT_DIR/sws-runtime.container" <<EOF
[Unit]
Description=SWS runtime (container podman)
[Container]
Image=ghcr.io/soligolab/sws-runtime:rc-arm64
Network=host
ContainerName=sws-runtime
Volume=$T/altrove/config:/var/sws/config
Volume=$T/altrove/projects:/var/sws/projects
Volume=$T/altrove/logs:/var/sws/logs
[Service]
Restart=always
EOF
sed -e 's/ContainerName=sws-runtime/ContainerName=hmi-lvgl-viewer/' "$UNIT_DIR/sws-runtime.container" > "$UNIT_DIR/sws-lvgl-viewer.container"
mkdir -p "$T/units-2.28" && cp "$UNIT_DIR"/*.container "$T/units-2.28/"

# subuid/subgid: l'installer le controlla; in prova si salta se mancano.
if ! grep -q "^$(id -un):" /etc/subuid 2>/dev/null; then
    echo "  (salto: nessuna mappatura subuid per $(id -un) su questa macchina)"
    exit 0
fi

bash "$T/src/install-container.sh" --solo-unita > "$T/uscita.log" 2>&1 || {
    echo "  ✗ --solo-unita è fallito:"; sed 's/^/      /' "$T/uscita.log"; exit 1; }

R="$UNIT_DIR/clearhmi-runtime.container"
V="$UNIT_DIR/clearhmi-lvgl-viewer.container"
fallito=0
prova() { if eval "$2"; then echo "  ✓ $1"; else echo "  ✗ $1"; fallito=1; fi; }

N="$(sed -n 's/^Description=.*\[quadlet \([0-9]*\)\].*/\1/p' "$REPO/deploy/container/clearhmi-runtime.container")"
prova "il runtime porta la versione dei template ($N)"  "grep -q '\\[quadlet $N\\]' '$R'"
prova "il viewer porta la versione dei template ($N)"   "grep -q '\\[quadlet $N\\]' '$V'"
prova "immagine conservata, col nome nuovo del registro" "grep -q '^Image=ghcr.io/soligolab/clearhmi-runtime:rc-arm64$' '$R'"
prova "SWS_IMAGE coerente con l'immagine"               "grep -q '^Environment=SWS_IMAGE=ghcr.io/soligolab/clearhmi-runtime:rc-arm64$' '$R'"
prova "cartella dati conservata (runtime)"              "grep -q '^Volume=$T/altrove/config:/var/hmi/config' '$R'"
prova "cartella dati conservata (viewer)"               "! grep -q '^Volume=/data/user/sws/' '$V'"
prova "rete host conservata"                            "grep -q '^Network=host' '$R'"
prova "il viewer riparte sempre"                        "grep -q '^Restart=always' '$V'"
prova "il runtime viene riavviato"                      "grep -q 'systemctl --user restart clearhmi-runtime' '$LOG'"
prova "rinomina: le unità vecchie non ci sono più"     "[ ! -e '$UNIT_DIR/sws-runtime.container' ] && [ ! -e '$UNIT_DIR/sws-lvgl-viewer.container' ]"
prova "rinomina: il runtime vecchio si ferma prima"    "[ \"\$(grep -nE '(stop sws-runtime.service|restart clearhmi-runtime)' '$LOG' | head -1 | grep -c 'stop sws-runtime')\" = 1 ]"
prova "rinomina: anche il viewer vecchio si ferma"     "grep -q 'stop sws-lvgl-viewer.service' '$LOG'"
prova "rinomina: il viewer parte col binario nuovo"    "grep -q '^Entrypoint=clearhmi-lvgl-viewer$' '$V' && grep -q '^After=clearhmi-runtime.service' '$V'"
prova "rinomina: le unità scelte hanno i nomi nuovi"   "grep -q 'clearhmi-runtime.service' '$T/altrove/config/unita-scelte.json'"
prova "nessun pull"                                     "! grep -q 'podman pull' '$LOG'"
prova "il container non viene rimosso"                  "! grep -q 'podman rm' '$LOG'"

if [ "$fallito" -ne 0 ]; then
    echo "  uscita dell'installer:"; sed 's/^/      /' "$T/uscita.log"
fi

# The channel switch (25-11-2026): `--image-ref` pulls the new image and writes
# it in both units, with SWS_IMAGE and the automatic update on.
: > "$LOG"
bash "$T/src/install-container.sh" --solo-unita --image-ref ghcr.io/soligolab/clearhmi-runtime:dev-arm64 \
    > "$T/uscita2.log" 2>&1 || {
    echo "  ✗ --solo-unita --image-ref è fallito:"; sed 's/^/      /' "$T/uscita2.log"; exit 1; }
prova "--image-ref: immagine nuova nel runtime"         "grep -q '^Image=ghcr.io/soligolab/clearhmi-runtime:dev-arm64$' '$R'"
prova "--image-ref: SWS_IMAGE coerente"                 "grep -q '^Environment=SWS_IMAGE=ghcr.io/soligolab/clearhmi-runtime:dev-arm64$' '$R'"
prova "--image-ref: immagine nuova nel viewer"          "grep -q '^Image=ghcr.io/soligolab/clearhmi-runtime:dev-arm64$' '$V'"
prova "--image-ref: aggiornamento automatico acceso"    "grep -q '^AutoUpdate=registry' '$R'"
prova "--image-ref: l'immagine si scarica prima"        "grep -q 'podman pull ghcr.io/soligolab/clearhmi-runtime:dev-arm64' '$LOG'"
prova "--image-ref: cartella dati conservata"           "grep -q '^Volume=$T/altrove/config:/var/hmi/config' '$R'"
prova "--image-ref: il runtime viene riavviato"         "grep -q 'systemctl --user restart clearhmi-runtime' '$LOG'"
prova "--image-ref senza --solo-unita è rifiutato"      "! bash '$T/src/install-container.sh' --image-ref x:y > /dev/null 2>&1"
prova "--image-ref: il segno dell'immagine sostituita"  "grep -q '^image=ghcr.io/soligolab/clearhmi-runtime:rc-arm64$' '$T/altrove/config/channel-switch-prev'"
if [ "$fallito" -ne 0 ]; then
    echo "  uscita dell'installer (--image-ref):"; sed 's/^/      /' "$T/uscita2.log"
fi

# With `certutil` on the host and an earlier full install (review of 25-11-2026):
# a copy of the installer without the fiducia files must not stop, nor empty
# the fiducia unit that runs.
DATI="$T/altrove"
mkdir -p "$DATI/config" "$HOME/.config/systemd/user"
printf '#!/bin/sh\nexit 0\n' > "$DATI/config/fiducia-browser.sh"; chmod +x "$DATI/config/fiducia-browser.sh"
printf '[Path]\nPathChanged=x\n' > "$HOME/.config/systemd/user/clearhmi-trust.path"
printf '#!/usr/bin/env bash\nexit 0\n' > "$T/bin/certutil"; chmod +x "$T/bin/certutil"
: > "$LOG"
bash "$T/src/install-container.sh" --solo-unita --image-ref ghcr.io/soligolab/clearhmi-runtime:rc-arm64 \
    > "$T/uscita3.log" 2>&1
prova "certutil: l'installer arriva in fondo"           "grep -q '^Image=ghcr.io/soligolab/clearhmi-runtime:rc-arm64$' '$R'"
prova "certutil: la unit di fiducia non si svuota"     "[ -s '$HOME/.config/systemd/user/clearhmi-trust.path' ]"
rm -f "$T/bin/certutil"

# A fixed version from the IDE (26-11-2026): the version tag, and no automatic
# update. Back on a channel, the automatic update comes back.
: > "$LOG"
bash "$T/src/install-container.sh" --solo-unita --image-ref ghcr.io/soligolab/clearhmi-runtime:2.28.0-dev.1-arm64 \
    > "$T/uscita5.log" 2>&1
prova "pin: la versione fissata nel runtime"            "grep -q '^Image=ghcr.io/soligolab/clearhmi-runtime:2.28.0-dev.1-arm64$' '$R'"
prova "pin: aggiornamento automatico spento"            "! grep -q '^AutoUpdate=' '$R'"
prova "pin: spento anche nel viewer"                    "! grep -q '^AutoUpdate=' '$V'"
: > "$LOG"
bash "$T/src/install-container.sh" --solo-unita --image-ref ghcr.io/soligolab/clearhmi-runtime:rc-arm64 \
    > "$T/uscita6.log" 2>&1
prova "pin → canale: aggiornamento automatico acceso"   "grep -q '^AutoUpdate=registry' '$R'"

# A new image that does not become healthy: the units go back to the image
# that ran, and the runtime starts again on it.
cat > "$T/bin/systemctl" <<EOF
#!/usr/bin/env bash
echo "systemctl \$*" >> "$LOG"
if [ "\$*" = "--user restart clearhmi-runtime" ] && grep -q '^Image=ghcr.io/soligolab/clearhmi-runtime:dev-arm64' "$R"; then exit 1; fi
exit 0
EOF
chmod +x "$T/bin/systemctl"
: > "$LOG"
if bash "$T/src/install-container.sh" --solo-unita --image-ref ghcr.io/soligolab/clearhmi-runtime:dev-arm64 \
    > "$T/uscita4.log" 2>&1; then esito4=0; else esito4=1; fi
prova "ritorno: l'installer dice che non è riuscito"   "[ $esito4 -eq 1 ]"
prova "ritorno: il runtime torna all'immagine di prima" "grep -q '^Image=ghcr.io/soligolab/clearhmi-runtime:rc-arm64$' '$R'"
prova "ritorno: anche SWS_IMAGE"                       "grep -q '^Environment=SWS_IMAGE=ghcr.io/soligolab/clearhmi-runtime:rc-arm64$' '$R'"
prova "ritorno: anche il viewer"                       "grep -q '^Image=ghcr.io/soligolab/clearhmi-runtime:rc-arm64$' '$V'"
prova "ritorno: aggiornamento automatico acceso"        "grep -q '^AutoUpdate=registry' '$R'"
prova "ritorno: il runtime riparte"                    "[ \"\$(grep -c 'restart clearhmi-runtime' '$LOG')\" -ge 2 ]"

# ── The rename (20-12-2026) ──────────────────────────────────────────────────
panel_2_28() {  # the units of a panel of 2.28, as at the start
    rm -f "$T/home/.config/containers/systemd/"*.container
    cp "$T/units-2.28/"*.container "$UNIT_DIR/"
    : > "$LOG"
}
OR="$UNIT_DIR/sws-runtime.container"; OV="$UNIT_DIR/sws-lvgl-viewer.container"

# The renamed runtime does not start: the old units come back as they were.
panel_2_28
cat > "$T/bin/systemctl" <<EOF
#!/usr/bin/env bash
echo "systemctl \$*" >> "$LOG"
[ "\$*" != "--user restart clearhmi-runtime" ]
EOF
chmod +x "$T/bin/systemctl"
if bash "$T/src/install-container.sh" --solo-unita > "$T/uscita7.log" 2>&1; then esito7=0; else esito7=1; fi
prova "rinomina fallita: l'installer lo dice"          "[ $esito7 -eq 1 ]"
prova "rinomina fallita: le unità vecchie identiche"   "cmp -s '$T/units-2.28/sws-runtime.container' '$OR' && cmp -s '$T/units-2.28/sws-lvgl-viewer.container' '$OV'"
prova "rinomina fallita: le nuove non restano"         "[ ! -e '$R' ] && [ ! -e '$V' ]"
prova "rinomina fallita: riparte il runtime vecchio"   "grep 'runtime' '$LOG' | tail -1 | grep -q 'restart sws-runtime'"
prova "rinomina fallita: riparte anche il viewer"      "grep -q 'restart sws-lvgl-viewer.service' '$LOG'"
prova "rinomina fallita: unità scelte coi nomi vecchi" "grep -q 'sws-runtime.service.*sws-lvgl-viewer.service' '$T/altrove/config/unita-scelte.json'"
printf '#!/usr/bin/env bash\necho "systemctl $*" >> "%s"\nexit 0\n' "$LOG" > "$T/bin/systemctl"

# The registry does not let this panel read the new name: the image keeps the old one.
panel_2_28; touch "$T/registry-closed"
bash "$T/src/install-container.sh" --solo-unita > "$T/uscita8.log" 2>&1
prova "registro chiuso: l'immagine tiene il nome vecchio" "grep -q '^Image=ghcr.io/soligolab/sws-runtime:rc-arm64$' '$R'"
rm -f "$T/registry-closed"

# An image of 2.28: the units keep the old names, all of them.
panel_2_28; : > "$T/label"
bash "$T/src/install-container.sh" --solo-unita > "$T/uscita9.log" 2>&1
prova "immagine 2.28: le unità restano sws-*"          "[ -f '$OR' ] && [ -f '$OV' ] && [ ! -e '$R' ] && [ ! -e '$V' ]"
prova "immagine 2.28: nomi vecchi anche dentro"        "grep -q '^Entrypoint=sws-lvgl-viewer$' '$OV' && grep -q '^ContainerName=sws-runtime$' '$OR' && ! grep -v '^#' '$OR' '$OV' | grep -q 'clearhmi-'"
prova "immagine 2.28: il registro resta quello"        "grep -q '^Image=ghcr.io/soligolab/sws-runtime:rc-arm64$' '$OR'"
prova "immagine 2.28: i dati nel container in /var/sws" "grep -q ':/var/sws/config$' '$OR' && ! grep -v '^#' '$OR' '$OV' | grep -q ':/var/hmi/'"

# The data folder before 2.29 (step B3): moved once, with a link at the old name.
D="$T/data"; mkdir -p "$D/sws/config" "$D/sws/projects/p1"; echo dati > "$D/sws/projects/p1/project.yaml"
panel_2_28; echo 11 > "$T/label"
sed -i "s#$T/altrove/#$D/sws/#" "$OR" "$OV"
HMI_INSTALL_DATA_ROOT="$D" bash "$T/src/install-container.sh" --solo-unita > "$T/uscita10.log" 2>&1 || true
prova "dati: la cartella prende il nome nuovo"         "[ -d '$D/hmi' ] && [ ! -L '$D/hmi' ] && grep -q dati '$D/hmi/projects/p1/project.yaml'"
prova "dati: al nome vecchio un collegamento"          "[ -L '$D/sws' ] && [ \"\$(readlink '$D/sws')\" = hmi ]"
prova "dati: le unità montano la cartella nuova"       "grep -q '^Volume=$D/hmi/config:/var/hmi/config$' '$R'"
HMI_INSTALL_DATA_ROOT="$D" bash "$T/src/install-container.sh" --solo-unita > "$T/uscita11.log" 2>&1 || true
prova "dati: la seconda volta non sposta niente"       "[ -L '$D/sws' ] && ! grep -q 'dati spostati' '$T/uscita11.log'"
# Two folders: nothing moves, the data stay where the units point.
rm -rf "$D"; mkdir -p "$D/sws/config" "$D/hmi"
panel_2_28; sed -i "s#$T/altrove/#$D/sws/#" "$OR" "$OV"
HMI_INSTALL_DATA_ROOT="$D" bash "$T/src/install-container.sh" --solo-unita > "$T/uscita12.log" 2>&1 || true
prova "dati: due cartelle, niente si sposta"           "[ -d '$D/sws' ] && [ ! -L '$D/sws' ] && grep -q '^Volume=$D/sws/config:/var/hmi/config$' '$R'"
if [ "$fallito" -ne 0 ]; then
    for n in 7 8 9 10 11 12; do echo "  uscita $n:"; sed 's/^/      /' "$T/uscita$n.log" | tail -15; done
fi

if [ "$fallito" -ne 0 ]; then
    echo "  uscita (certutil):"; sed 's/^/      /' "$T/uscita3.log" | tail -15
    echo "  uscita (ritorno):"; sed 's/^/      /' "$T/uscita4.log" | tail -15
fi
exit "$fallito"
