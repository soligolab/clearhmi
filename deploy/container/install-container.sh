#!/usr/bin/env bash
#
# Installa il runtime SWS come container podman gestito da systemd, da
# eseguire SUL DISPOSITIVO come utente normale (nessun sudo, podman rootless).
#
# Fa quello che altrimenti sono sei comandi da ricordare a memoria: prepara la
# directory dati, procura l'immagine, installa l'unit quadlet, abilita il linger
# (senza cui un container rootless non riparte dopo il reboot) e avvia il
# servizio.
#
# I dati stanno in bind mount su un percorso esplicito dell'host
# (/data/user/hmi per default), non in volumi nominati: restano visibili e
# copiabili senza passare da `podman volume inspect`, e /data è la partizione
# scrivibile sui device Pixsys — stessa collocazione dell'installazione nativa.
#
#   /data/user/hmi/projects   progetti (dati utente)
#   /data/user/hmi/config     certificati TLS, registro progetti
#   /data/user/hmi/logs       log JSONL rotati
#
# La SPA NON è più fra questi: dal 2026-07-30 sta dentro l'immagine, quindi
# arriva e si aggiorna con essa. Una /data/user/hmi/www lasciata da
# un'installazione precedente non serve più (e non viene toccata).
#
# Uso:
#   ./install-container.sh --pull              # dal registry: la strada normale
#                                              # tag latest-<arch>, con <arch>
#                                              # dedotta qui da `uname -m`
#   ./install-container.sh --pull REF          # ...da un riferimento specifico
#   ./install-container.sh --pull-only         # procura l'immagine ed esce
#   ./install-container.sh --image ARCHIVIO    # da archivio: dispositivi senza rete
#   ./install-container.sh --bridge            # rete bridge: NIENTE discovery mDNS
#   ./install-container.sh --pull \
#       --tunnel wss://tunnel.soligo.net/tunnel/v1 \
#       --tunnel-nome tc620-reparto-nord \
#       --tunnel-token <token>                 # il pannello chiama il cloud: da li'
#                                              # l'IDE lo raggiunge anche dietro NAT.
#                                              # Pannello dichiarato a mano sul gateway.
#                                              # Dall'11-10-2026 non serve: il pannello
#                                              # chiama da solo il gateway dell'immagine
#                                              # e si abbina col codice dall'IDE nel cloud.
#   ./install-container.sh --senza-cloud       # il pannello NON chiama il cloud
#   ./install-container.sh --data /altro/path  # directory dati alternativa
#   ./install-container.sh --migrate-volumes   # recupera i dati dai volumi nominati
#                                              # delle installazioni pre-2026-07-28
#   ./install-container.sh --no-autostart      # solo podman run, nessuna unit
#   ./install-container.sh --solo-unita        # riscrive SOLO i quadlet da questi
#                                              # template, con l'immagine, i dati e la
#                                              # rete di quelli già installati, e
#                                              # riavvia: nessun pull, nessun container
#                                              # rifatto (02-10-2026, lo usa il runtime)
#   ./install-container.sh --solo-unita --image-ref ghcr.io/…:dev-arm64
#                                              # come sopra, ma con un'altra immagine:
#                                              # la scarica, la scrive nei quadlet e
#                                              # riavvia. È il cambio di canale chiesto
#                                              # dall'IDE (25-11-2026)
#   ./install-container.sh --con-openplc       # installa anche OpenPLC Runtime, e
#                                              # lo accende: parte vuoto, senza
#                                              # programma, e riparte al boot
#   ./install-container.sh --solo-openplc      # SOLO OpenPLC, su un pannello che ha
#                                              # gia' SWS: lo usa il runtime
#                                              # (Device → Connessione → OpenPLC)
#   ./install-container.sh --uninstall         # rimuove servizio e container
#   ./install-container.sh --uninstall --purge # ...e anche i dati (!)
#
# Prerequisiti: podman >= 4.4 (quadlet), mappature subuid/subgid per l'utente
# corrente, ~1 GB liberi nello storage di podman. Con --pull, rete verso il
# registry: l'immagine è pubblica, quindi nessuna credenziale.

set -euo pipefail
# Lanciato dal runtime con un servizio transitorio (`--solo-unita`, 02-10-2026)
# l'ambiente può non avere USER, e con `set -u` il linger fallirebbe per quello.
USER="${USER:-$(id -un)}"

# Ripiego per il caso "nessuna immagine indicata, uso quella già presente".
# Con --image il riferimento vero si legge da `podman load`, con --pull è
# REGISTRY_REF: questo valore serve solo quando non si procura niente.
TAG="localhost/clearhmi-runtime:latest"
TAG_EXPLICIT=0
# Tag MOBILE di proposito: `--pull` senza argomenti prende l'ultima pubblicata.
# Non rende gli aggiornamenti automatici — il pull resta un comando che qualcuno
# deve dare. Evita invece il caso in cui un default pinnato non viene aggiornato
# a una release e i dispositivi restano indietro senza che nessuno se ne accorga.
# Per inchiodare una versione: `--pull ghcr.io/soligolab/clearhmi-runtime:2.29.0-arm64`.
#
# Il TAG però non è cablato qui: il suffisso di architettura si compone al passo
# 0 da `uname -m`. Era `latest-arm64` fisso, e su un dispositivo x86_64 scaricava
# un'immagine che non parte — con l'installazione lanciata dall'IDE il dispositivo
# non è quasi mai la macchina da cui si installa, quindi indovinare non va bene.
# Il tunnel verso il cloud (10-10-2026). **Vuoti non vuol più dire «nessun
# tunnel» dall'11-10**: con le tre variabili vuote il quadlet non scrive nessun
# `Environment=`, e vale `ENV SWS_TUNNEL_URL=wss://tunnel.soligo.net/tunnel/v1`
# dell'immagine — il pannello chiama il cloud e aspetta l'abbinamento col
# codice, che è quello che stampa la riga di riepilogo in fondo. Per non
# chiamarlo serve `--senza-cloud`, che scrive la variabile **vuota** e quindi
# vince sull'immagine. (Questo commento ha detto il contrario per dieci giorni.)
TUNNEL_URL=""
TUNNEL_NOME=""
TUNNEL_TOKEN=""
SENZA_CLOUD=0

REGISTRY_IMAGE="ghcr.io/soligolab/clearhmi-runtime"
REGISTRY_IMAGE_BEFORE="ghcr.io/soligolab/sws-runtime"
REGISTRY_REF=""
REGISTRY_REF_EXPLICIT=0
# The names of the units and of the containers. Until 2.28 they were
# `sws-runtime` and `sws-lvgl-viewer` (the rename, decision of 20-12-2026, plan
# docs/plans/2026-12-20-rinomina-clearhmi.md). The image decides which names this
# installation uses (`choose_names`): an image of 2.28 looks for the old units on
# the bus and has no `clearhmi-lvgl-viewer`. Step B5 (2.31) removes the old names.
NAME="clearhmi-runtime"
VIEWER="clearhmi-lvgl-viewer"
NAME_BEFORE="sws-runtime"
VIEWER_BEFORE="sws-lvgl-viewer"
# The folders have the name of PRODUCT_DIR in product.env since 2.29 (step B3
# of the rename). The update moves the data folder once and leaves a link at the
# name before 2.29 until 2.30 (`move_data_folder`); an image before 2.29 still
# finds its data in the container under the folder before 2.29.
# HMI_INSTALL_DATA_ROOT: another parent folder, for the test (tests/shell/solo-unita.sh).
# UNIT_DATA: the data folder written in the unit templates.
UNIT_DATA="/data/user/hmi"
DATA_ROOT="${HMI_INSTALL_DATA_ROOT:-/data/user}"
DATA_DEFAULT="$DATA_ROOT/hmi"
DATA_BEFORE="$DATA_ROOT/sws"
OPT_DATA="/opt/hmi-data"
OPT_DATA_BEFORE="/opt/sws-data"
CONTAINER_DIR="/var/hmi"
CONTAINER_DIR_BEFORE="/var/sws"
DATA="$DATA_DEFAULT"
UNIT_DIR="$HOME/.config/containers/systemd"
SRC_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
UNIT_SRC="$SRC_DIR/clearhmi-runtime.container"

# Q25 — commutazione fra motore web e motore LVGL.
#
# La commutazione web/LVGL non installa più niente sull'host (29-09-2026, Fase 4
# del piano dell'aggiornamento): la fa il runtime, via D-Bus, da dentro il
# container. Restano i nomi dei tre pezzi di prima (`sws-display.path`,
# `.service` e lo script), perché l'installer li **toglie** se li trova.
USER_UNIT_DIR="$HOME/.config/systemd/user"
DISPLAY_UNITS_VECCHIE=(sws-display.path sws-display.service)
VIEWER_UNIT_SRC="$SRC_DIR/clearhmi-lvgl-viewer.container"
# L'immagine di boot non installa più niente sull'host (24-09-2026): la chiede
# il runtime al launcher via D-Bus, da dentro il container. Il quadlet monta
# `/run/dbus/system_bus_socket` e dichiara `SWS_HOST_CONFIG_DIR`; le tre cose
# che stavano qui esistevano solo perché un container non parla col bus.
# Dove stava lo script della commutazione vecchia, per toglierlo.
APPLY_DIR_BEFORE="/data/user/sws-container"

IMAGE_ARCHIVE=""
PULL=0
# `--pull-only` procura l'immagine e basta. Esiste per rendere sicura
# l'installazione pulita lanciata dall'IDE: il purge cancella i dati, e se
# l'immagine si scoprisse irraggiungibile DOPO, il dispositivo resterebbe senza
# dati e senza runtime. Procurandola prima, quando si cancella è già in casa.
PULL_ONLY=0
# La migrazione dai volumi nominati (layout pre-2026-07-28) è opt-in, e non più
# automatica quando la cartella dati è vuota. Automatica faceva danni: dopo un
# `--uninstall --purge` la cartella È vuota per definizione, quindi la
# reinstallazione ripescava i dati che il purge aveva appena eliminato. Visto
# dal vivo il 2026-07-30, con un progetto di due giorni prima tornato in servizio
# su un dispositivo che doveva essere pulito.
MIGRATE_VOLUMES=0
# Rete host per default. Sulla rete rootless di podman il multicast mDNS non
# esce dal container, quindi "Cerca runtime" nell'IDE non trova mai il
# dispositivo: chi installa senza flag deve ottenere la configurazione che
# funziona, non quella che va poi corretta. Verificato sul dispositivo il
# 2026-07-30: in bridge `/api/discover` risponde `[]`, in host network trova il
# runtime con l'URL corretto.
HOST_NETWORK=1
AUTOSTART=1
# `--solo-unita` (02-10-2026): i quadlet viaggiano dentro l'immagine, e il
# runtime, quando quelli installati sono più vecchi, copia questo script coi
# template nella cartella config e lo fa girare sull'host con un'unità
# transitoria sul bus utente. Riscrive solo il passo 5 — piano
# docs/archive/2026-10-02-quadlet-che-viaggia.md.
SOLO_UNITA=0
# `--image-ref` (25-11-2026), only with `--solo-unita`: the image to write in the
# units instead of the one installed. The runtime passes the moving tag of the
# channel chosen from the IDE (plan docs/archive/2026-11-25-cambio-di-canale-dal-cloud.md).
IMAGE_REF=""
OLD_TAG=""
OLD_ID=""
# Image= and SWS_IMAGE of a unit set to a reference, with the automatic update
# that goes with it: on for a channel tag (`latest-`, `rc-`, `dev-`), off for an
# archive image (`localhost/…`) and for a fixed version (`2.31.0-arm64`,
# 26-11-2026: a pinned panel does not follow anything).
imposta_immagine() {  # imposta_immagine <ref> <unit file>
    sed -i "s|^Image=.*|Image=$1|; s|^Environment=SWS_IMAGE=.*|Environment=SWS_IMAGE=$1|" "$2"
    case "$1" in
        localhost/*)                    sed -i "s|^AutoUpdate=|#AutoUpdate=|" "$2" ;;
        *:latest-*|*:rc-*|*:dev-*)      sed -i "s|^#AutoUpdate=|AutoUpdate=|" "$2" ;;
        *)                              sed -i "s|^AutoUpdate=|#AutoUpdate=|" "$2" ;;
    esac
}
# The unit installed now, under the new or the old name; nothing if there is none.
installed_unit() {  # installed_unit <new name> <old name>
    local n
    for n in "$1" "$2"; do
        if [ -f "$UNIT_DIR/$n.container" ]; then echo "$n"; return 0; fi
    done
    return 0
}
# The names for this image: the new ones if the image carries the label of the
# new family (2.29 and later), the old ones if not.
choose_names() {
    local q
    q="$(podman image inspect "$TAG" --format '{{index .Labels "net.soligo.hmi.quadlet"}}' 2>/dev/null || true)"
    case "$q" in
        ''|*[!0-9]*)
            echo "    image before the rename: the units are $NAME_BEFORE and $VIEWER_BEFORE"
            NAME="$NAME_BEFORE"; VIEWER="$VIEWER_BEFORE"
            CONTAINER_DIR="$CONTAINER_DIR_BEFORE" ;;
    esac
}
# The data folder before 2.29 gets its new name, once: `mv` on the same disk,
# then a link at the name before, so that units and images before 2.29 still
# find the data (until 2.30). Two folders, or a move that fails: the data stay
# where they are, and this installation uses them there.
move_data_folder() {
    local old new
    case "$DATA" in
        "$DATA_BEFORE"|"$DATA_DEFAULT") old="$DATA_BEFORE"; new="$DATA_DEFAULT" ;;
        "$OPT_DATA_BEFORE"|"$OPT_DATA") old="$OPT_DATA_BEFORE"; new="$OPT_DATA" ;;
        *) return 0 ;;
    esac
    if [ -d "$old" ] && [ ! -L "$old" ]; then
        if [ -e "$new" ]; then
            echo "    ATTENZIONE: ci sono $old e $new: i dati restano in $old" >&2
            DATA="$old"; return 0
        fi
        if ! mv "$old" "$new"; then
            echo "    ATTENZIONE: non riesco a spostare $old in $new: i dati restano lì" >&2
            DATA="$old"; return 0
        fi
        if ln -s "$(basename "$new")" "$old"; then
            echo "    dati spostati: $old -> $new (al posto di $old un collegamento, fino alla 2.30)"
        else
            echo "    ATTENZIONE: dati spostati in $new, ma il collegamento $old non c'è" >&2
        fi
    fi
    DATA="$new"
}
# A unit template in UNIT_DIR, with the names chosen above.
write_unit() {  # write_unit <template> <name>
    if [ "$NAME" = "$NAME_BEFORE" ]; then
        sed -e 's/clearhmi-runtime/sws-runtime/g' -e 's/clearhmi-lvgl-viewer/sws-lvgl-viewer/g' \
            -e "s#:/var/hmi/#:$CONTAINER_DIR_BEFORE/#g; s#=/var/hmi/#=$CONTAINER_DIR_BEFORE/#g" \
            "$1" > "$UNIT_DIR/$2.container"
    else
        cat "$1" > "$UNIT_DIR/$2.container"
    fi
    chmod 644 "$UNIT_DIR/$2.container"
}
# The image moves to the new name in the registry, with the same tag: the old
# name stops receiving tags in 2.31. Only if the registry has that tag and this
# panel can read it. No download: it is the same image with one more name.
move_to_new_registry_name() {
    local new
    case "$TAG" in "$REGISTRY_IMAGE_BEFORE":*) ;; *) return 0 ;; esac
    [ "$NAME" != "$NAME_BEFORE" ] || return 0
    new="$REGISTRY_IMAGE:${TAG##*:}"
    # The bare name: podman 5.7 refuses `docker://` here ("unsupported
    # transport"), and 4.x reads the registry for a name it has no list of.
    if timeout 30 podman manifest inspect "$new" >/dev/null 2>&1 && podman tag "$TAG" "$new"; then
        echo "    the image follows $new"
        TAG="$new"
    else
        echo "    $new is not readable from here: the image keeps following $TAG"
    fi
}
# OpenPLC e OPZIONALE: «non e detto che a tutti i clienti serva» (decisione del
# maintainer, 23-10-2026). Niente si installa senza che qualcuno lo chieda.
CON_OPENPLC=0
SOLO_OPENPLC=0
UNINSTALL=0
PURGE=0

while [ $# -gt 0 ]; do
    case "$1" in
        --image)         IMAGE_ARCHIVE="$2"; shift 2 ;;
        # --pull accetta un riferimento opzionale: senza, il default pubblico.
        # Il `case` distingue un argomento da un'altra flag guardando il primo
        # carattere, così `--pull --bridge` non ingoia `--bridge` come immagine.
        --pull)
            PULL=1
            if [ $# -ge 2 ] && [ "${2#-}" = "$2" ]; then REGISTRY_REF="$2"; REGISTRY_REF_EXPLICIT=1; shift 2; else shift; fi
            ;;
        # Procura l'immagine ed esce, senza toccare il servizio in esecuzione.
        # Accetta lo stesso riferimento opzionale di --pull.
        --pull-only)
            PULL=1; PULL_ONLY=1
            if [ $# -ge 2 ] && [ "${2#-}" = "$2" ]; then REGISTRY_REF="$2"; REGISTRY_REF_EXPLICIT=1; shift 2; else shift; fi
            ;;
        --migrate-volumes) MIGRATE_VOLUMES=1; shift ;;
        # La SPA è nell'immagine dal 2026-07-30. Queste due flag non fanno più
        # niente: fallire dicendolo è meglio di un no-op silenzioso, che
        # lascerebbe credere di aver aggiornato il frontend.
        --www|--www-only)
            echo "ERRORE: $1 non esiste più — la SPA è dentro l'immagine dal 2026-07-30." >&2
            echo "        Per aggiornare il frontend si aggiorna l'immagine:" >&2
            echo "          ./install-container.sh --pull" >&2
            echo "        L'archivio sws-www-*.tar.gz non viene più prodotto dalla build." >&2
            exit 1
            ;;
        --data)          DATA="$2"; shift 2 ;;
        --tag)           TAG="$2"; TAG_EXPLICIT=1; shift 2 ;;
        --bridge)        HOST_NETWORK=0; shift ;;
        # Il tunnel verso il cloud: o tutti e tre o nessuno (vedi il controllo
        # più sotto). Si scrivono come Environment= nel quadlet, non come
        # argomenti: aggiungere a Exec= vorrebbe dire riscrivere per intero la
        # riga di avvio dell'immagine.
        --tunnel)        TUNNEL_URL="$2";   shift 2 ;;
        --tunnel-nome)   TUNNEL_NOME="$2";  shift 2 ;;
        --tunnel-token)  TUNNEL_TOKEN="$2"; shift 2 ;;
        # Nessun tunnel verso il cloud (11-10-2026): l'indirizzo sta
        # nell'immagine, e un pannello che non deve chiamare fuori lo spegne.
        --senza-cloud)   SENZA_CLOUD=1; shift ;;
        # Accettata per compatibilità: era la flag da passare quando il default
        # era la rete bridge. Ora non cambia niente, ma non deve dare errore a
        # chi la ha nelle dita o in uno script.
        --host-network)  HOST_NETWORK=1; shift ;;
        --no-autostart)  AUTOSTART=0; shift ;;
        --solo-unita)    SOLO_UNITA=1; shift ;;
        --image-ref)     IMAGE_REF="${2:?--image-ref vuole il riferimento di un immagine}"; shift 2 ;;
        --con-openplc)   CON_OPENPLC=1; shift ;;
        --solo-openplc)  SOLO_OPENPLC=1; shift ;;
        --uninstall)     UNINSTALL=1; shift ;;
        --purge)         PURGE=1; shift ;;
        *) echo "Flag non riconosciuta: $1" >&2; exit 1 ;;
    esac
done

command -v podman >/dev/null || { echo "ERRORE: podman non installato." >&2; exit 1; }
if [ -n "$IMAGE_REF" ] && [ "$SOLO_UNITA" -ne 1 ]; then
    echo "ERRORE: --image-ref vale solo con --solo-unita (per un'installazione nuova usa --pull)." >&2
    exit 1
fi

# ── OpenPLC Runtime, a richiesta (23-10-2026, rifatto il 30-10-2026) ─────────
#
# **Un container persistente, non un quadlet.** Fino al 30-10-2026 era un
# quadlet, e sul WP630 non e' mai partito: il volume copriva la `/workdir`
# dell'immagine, dove sta `start_openplc.sh`. Ma anche corretto quello, un
# quadlet ricrea il container a ogni avvio (`--rm`), e OpenPLC tiene il
# programma caricato dall'Editor DENTRO il container (`core/generated`,
# `build/`, `plugins.conf`): a ogni riavvio del pannello il PLC tornava vuoto.
# Ed `enable` su un'unita' generata da un quadlet systemd lo rifiuta, quindi
# non ripartiva nemmeno.
#
# Qui si fa come fanno Autonomy (il README dell'immagine) e il progetto
# GitPixsys/openplc, certificato su un PLX800: il container si crea UNA volta,
# con `--restart always`, e al boot lo avvia `podman-restart.service`
# dell'utente. Il programma sopravvive ai riavvii; utenti e segreti di OpenPLC
# stanno in `/var/run/runtime`, che e' l'unico volume (sul disco del pannello).
#
# Parte subito, vuoto: senza programma non comanda niente, e acceso serve a
# collegare l'Editor (decisione del maintainer del 30-10-2026, «parte subito e
# al boot»).
#
# Il tempo reale: il container eredita i limiti di chi lo avvia, e lo avvia il
# systemd dell'utente. Quando PixsysOS alzera' RTPRIO per `user@1000` (drop-in
# nel seme `docs/plans/semi/2026-11-10-openplc-finestra-credenziali-tempo-reale.md`)
# gira in SCHED_FIFO senza toccare niente qui.
# `--ulimit rtprio=99` invece NO: senza il drop-in il limite massimo e' 0, e
# crun rifiuterebbe di avviare il container.
# The image by digest, not by tag (18-11-2026, CRA session 3): a tag can be
# moved to another image, a digest cannot. It is the index of v4.3.1 (amd64,
# arm64, arm/v7), read from ghcr.io; a new version changes both lines.
OPENPLC_VERSION="v4.3.1"
OPENPLC_IMG="ghcr.io/autonomy-logic/openplc-runtime@sha256:2ca9fc611f25c3ad0471b996a4bf27507ac112612292426ca6d5ca4bf06e97e6"
OPENPLC_NAME="openplc-runtime"
# L'immagine estratta pesa 1,02 GB (misurato sul WP630 il 30-10-2026).
OPENPLC_MB=1500

openplc_esito() { # openplc_esito <in_corso|riuscito|non_riuscito> [messaggio]
    # Lo legge il runtime (`openplc.rs`) e lo mostra l'IDE. JSON a mano: sul
    # pannello python3 c'e', ma qui non deve essere lui a far fallire un esito.
    local m
    m="$(printf '%s' "${2:-}" | tr '\n' ' ' | sed 's/\\/\\\\/g; s/"/\\"/g')"
    mkdir -p "$DATA/config" 2>/dev/null || true
    printf '{"esito": "%s", "messaggio": "%s", "quando_ms": %s000}\n' "$1" "$m" "$(date +%s)" \
        > "$DATA/config/openplc-esito.json" 2>/dev/null || true
}

# The Editor's user, created by the installation (18-11-2026, decision D20 of
# the CRA sessions). Until then the first one to connect created it: on a
# panel just installed, anyone on the network. A password of 10 characters
# with no symbols and no look-alikes (the hotspot's alphabet), kept for the
# control panel, which shows it behind the PIN. If OpenPLC already has a user
# (made from the Editor before), nothing is touched, and the panel says the
# password is not known here.
openplc_credenziali() {
    local file pw code
    file="$DATA/config/openplc-credentials.json"
    [ -f "$file" ] && return 0
    pw="$(LC_ALL=C tr -dc 'abcdefghjkmnpqrstuvwxyz23456789' < /dev/urandom 2>/dev/null | head -c 10 || true)"
    if [ "${#pw}" -ne 10 ]; then
        echo "    ATTENZIONE: OpenPLC: password non generata, l'utente dell'Editor non e' stato creato" >&2
        return 0
    fi
    code="$(curl -sk --max-time 10 -o /dev/null -w '%{http_code}' \
        -H 'Content-Type: application/json' \
        -d "{\"username\": \"admin\", \"password\": \"$pw\"}" \
        https://127.0.0.1:8443/api/create-user 2>/dev/null || true)"
    case "$code" in
        201)
            ( umask 077
              printf '{"username": "admin", "password": "%s", "created_ms": %s000}\n' "$pw" "$(date +%s)" > "$file" )
            echo "    utente dell'Editor creato: admin, la password e' nel pannello di controllo (sezione OpenPLC)"
            ;;
        401)
            if [ "${OPENPLC_NUOVO:-0}" -eq 1 ]; then
                # Un container appena creato, con l'archivio vuoto, e un utente
                # c'e' gia': l'ha creato qualcuno dalla rete nei secondi fra
                # l'avvio e questa richiesta. Lo si dice forte, e il pannello di
                # controllo lo mostra.
                ( umask 077; printf '{"known": false, "foreign": true}\n' > "$file" )
                echo "    ATTENZIONE: OpenPLC appena installato ha gia' un utente che l'installazione non ha creato." >&2
                echo "    Se non l'hai creato tu dall'Editor, togli il container e la cartella $dati e reinstalla OpenPLC." >&2
            else
                ( umask 077; printf '{"known": false}\n' > "$file" )
                echo "    OpenPLC ha gia' un utente: lo si usa com'e' (la password non e' nota qui)"
            fi
            ;;
        *)
            echo "    ATTENZIONE: OpenPLC: utente dell'Editor non creato (risposta $code); al prossimo avvio dell'installazione si riprova" >&2
            ;;
    esac
}

openplc_fallito() { # openplc_fallito <messaggio>
    echo "    ERRORE: OpenPLC: $1" >&2
    openplc_esito non_riuscito "$1"
    return 1
}

installa_openplc() {
    local dati store liberi err
    dati="$(dirname "$DATA")/openplc"
    echo "==> OpenPLC Runtime"
    openplc_esito in_corso "Scarico e avvio OpenPLC Runtime"

    # Il quadlet di prima (23-10-2026), se c'e': non partiva, e se partiva
    # perdeva il programma a ogni avvio. Esiste solo sui pannelli di prova.
    if [ -f "$UNIT_DIR/openplc-runtime.container" ]; then
        systemctl --user stop openplc-runtime.service 2>/dev/null || true
        rm -f "$UNIT_DIR/openplc-runtime.container"
        systemctl --user daemon-reload 2>/dev/null || true
        echo "    tolto il quadlet di prima di OpenPLC"
    fi

    if ! podman image exists "$OPENPLC_IMG"; then
        store="$(podman info --format '{{.Store.GraphRoot}}' 2>/dev/null || echo "$HOME")"
        liberi="$(df -Pm "$store" 2>/dev/null | awk 'NR==2 {print $4}')"
        if [ -n "$liberi" ] && [ "$liberi" -lt "$OPENPLC_MB" ]; then
            openplc_fallito "spazio insufficiente: $liberi MB liberi, ne servono circa $OPENPLC_MB"
            return 1
        fi
        echo "    scarico OpenPLC $OPENPLC_VERSION (circa 1 GB: qualche minuto)"
        if ! err="$(podman pull -q "$OPENPLC_IMG" 2>&1 >/dev/null)"; then
            openplc_fallito "download non riuscito: $(printf '%s' "$err" | tail -1)"
            return 1
        fi
    fi

    # Un container fatto prima delle porte di oggi si ricrea: quello del 30-10-2026
    # ascoltava solo su 127.0.0.1, quelli fino al 02-11-2026 non avevano la
    # 33333/udp della ricerca dell'Editor. Sono i soli casi in cui si butta via un
    # container esistente, e ci sono solo sui pannelli di prova: il programma
    # caricato va ricaricato dall'Editor, e lo si dice.
    if podman container exists "$OPENPLC_NAME"; then
        porte="$(podman inspect -f '{{json .HostConfig.PortBindings}}' "$OPENPLC_NAME" 2>/dev/null)"
        if printf '%s' "$porte" | grep -q '"HostIp":"127.0.0.1"' || ! printf '%s' "$porte" | grep -q '33333/udp'; then
            podman rm -f "$OPENPLC_NAME" >/dev/null 2>&1 || true
            echo "    OpenPLC aveva le porte di prima: lo ricreo (il programma va ricaricato dall'Editor)"
        fi
    fi

    # Se il container c'e' gia' non si ricrea: dentro c'e' il programma.
    OPENPLC_NUOVO=0
    if ! podman container exists "$OPENPLC_NAME"; then
        [ -f "$dati/restapi.db" ] || OPENPLC_NUOVO=1
        mkdir -p "$dati"
        # Sulla rete, tutte e quattro (decisione del maintainer, 30-10-2026):
        # «OpenPLC deve poter accedere a tutta la rete in modo indipendente, in
        # molti casi sara' lui a fare la logica dell'impianto e ad uscire con i
        # protocolli». L'Editor si collega dal PC alla 8443, e chi legge il PLC
        # (SWS compreso, da 127.0.0.1) usa Modbus o OPC-UA. In uscita, verso i
        # dispositivi di campo, il container raggiunge la rete da se'.
        #
        # Le porte dentro il container sono quelle standard, cosi' un progetto
        # dell'Editor coi valori di fabbrica funziona com'e'. Fuori Modbus e S7
        # sono alte perche' in rootless sotto la 1024 non si pubblica; OPC-UA e'
        # 14840 per non litigare col server OPC-UA di SWS, che sta sulla 4840.
        #
        # La 33333/udp e' la ricerca dell'Editor (02-11-2026): «Search» manda
        # `OPENPLC_DISCOVER_V1` in broadcast su quella porta e il runtime
        # risponde (webserver/discovery/network_discovery.py dell'immagine).
        # Senza, l'Editor non trovava il pannello, anche se poi ci si collegava
        # scrivendo l'indirizzo.
        # `--hostname`: la risposta alla ricerca dell'Editor porta il nome della
        # macchina, e senza diceva l'id del container.
        if ! err="$(podman create --name "$OPENPLC_NAME" --hostname "$(hostname)" --restart always --stop-timeout 30 --tz local \
                -v "$dati:/var/run/runtime" \
                -p 8443:8443 -p 1502:502 -p 10102:102 -p 14840:4840 -p 33333:33333/udp \
                "$OPENPLC_IMG" 2>&1 >/dev/null)"; then
            openplc_fallito "container non creato: $(printf '%s' "$err" | tail -1)"
            return 1
        fi
    fi

    # Lo avvia il systemd dell'utente, non questa shell: un `podman start` da
    # qui metterebbe conmon nella sessione (ssh) o nel servizio transitorio (il
    # runtime), e systemd lo ucciderebbe quando finiscono. `restart` perche'
    # il servizio e' oneshot con RemainAfterExit: se e' gia' «attivo» uno
    # `start` non rifa' niente. Riavvia anche gli altri container con
    # `--restart always`, se ce ne sono: SWS e il suo viewer no, sono quadlet.
    systemctl --user enable podman-restart.service >/dev/null 2>&1 \
        || echo "    ATTENZIONE: podman-restart.service non abilitato: OpenPLC non ripartira' al boot" >&2
    if [ "$(podman inspect -f '{{.State.Running}}' "$OPENPLC_NAME" 2>/dev/null)" != true ]; then
        if ! err="$(systemctl --user restart podman-restart.service 2>&1)"; then
            openplc_fallito "avvio non riuscito: $err"
            return 1
        fi
    fi

    for _ in $(seq 1 90); do
        if curl -sk --max-time 2 -o /dev/null https://127.0.0.1:8443/ 2>/dev/null; then
            openplc_credenziali
            echo "    OpenPLC $OPENPLC_VERSION acceso, senza programma. Editor di OpenPLC: questo pannello, porta 8443."
            echo "    Dalla rete: Modbus 1502, S7 10102, OPC-UA 14840 (ClearHMI: 127.0.0.1:1502)."
            openplc_esito riuscito ""
            return 0
        fi
        sleep 1
    done
    openplc_fallito "il container gira ma la 8443 non risponde dopo 90 s: podman logs $OPENPLC_NAME"
    return 1
}

# `--solo-openplc` (30-10-2026): su un pannello che ha gia' SWS, il runtime lo
# lancia con un servizio transitorio quando l'IDE chiede «Installa OpenPLC».
# Non tocca SWS: niente da validare, niente da fermare.
if [ "$SOLO_OPENPLC" -eq 1 ]; then
    installa_openplc
    exit $?
fi

# Il tunnel: o tutti e tre o nessuno, e si rifiuta QUI invece di scrivere un
# quadlet che poi non parte. Il runtime fa lo stesso controllo all'avvio — ma
# scoprirlo da un servizio che non parte, su un pannello appena installato, e'
# molto peggio che leggerlo adesso.
n_tunnel=0
for v in "$TUNNEL_URL" "$TUNNEL_NOME" "$TUNNEL_TOKEN"; do [ -n "$v" ] && n_tunnel=$((n_tunnel + 1)); done
# Dall'11-10-2026 vale anche il solo --tunnel (un altro gateway): nome e token
# li dà il gateway all'abbinamento col codice.
if [ "$n_tunnel" -eq 2 ] || { [ "$n_tunnel" -eq 1 ] && [ -z "$TUNNEL_URL" ]; }; then
    echo "ERRORE: il tunnel vuole --tunnel, --tunnel-nome e --tunnel-token insieme (o il solo --tunnel)." >&2
    echo "        Con uno solo il pannello non si collega a niente e il runtime non parte." >&2
    exit 1
fi
if [ -n "$TUNNEL_TOKEN" ] && [ "${#TUNNEL_TOKEN}" -lt 16 ]; then
    echo "ERRORE: --tunnel-token e' piu corto di 16 caratteri: non e' un segreto." >&2
    echo "        Generane uno: head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n'" >&2
    exit 1
fi

# ── firewalld (Pixsys OS 2.2.0, 26-11-2026) ───────────────────────────────────
# The system runs firewalld, and the Pixsys zone opens its own services but not
# the ports of SWS: from the network the panel did not answer ("No route to
# host"). Open 7443 and 7444 in the zones with a network card (or in the default
# zone), at once and permanently, without `--reload`. Without firewalld, do
# nothing; without the permission, show the command and continue.
SWS_FIREWALL_PORTS="7443/tcp 7444/tcp"
firewall_sws_zones() {
    local z
    z="$(firewall-cmd --get-active-zones 2>/dev/null | awk '/^[^ \t]/{z=$1} /interfaces:/{print z}')"
    [ -n "$z" ] || z="$(firewall-cmd --get-default-zone 2>/dev/null)"
    echo "$z"
}
firewall_running() {
    command -v firewall-cmd >/dev/null 2>&1 && [ "$(firewall-cmd --state 2>/dev/null)" = running ]
}
open_firewall_ports() {
    firewall_running || return 0
    local zone port
    for zone in $(firewall_sws_zones); do
        for port in $SWS_FIREWALL_PORTS; do
            firewall-cmd --zone="$zone" --query-port="$port" >/dev/null 2>&1 && continue
            if firewall-cmd --zone="$zone" --add-port="$port" >/dev/null 2>&1 \
               && firewall-cmd --permanent --zone="$zone" --add-port="$port" >/dev/null 2>&1; then
                echo "    firewall: $port open in zone $zone"
            else
                echo "    WARNING: firewalld does not let this user open $port in zone $zone." >&2
                echo "    As root: firewall-cmd --permanent --zone=$zone --add-port=$port && firewall-cmd --reload" >&2
            fi
        done
    done
}
close_firewall_ports() {
    firewall_running || return 0
    local zone port
    for zone in $(firewall-cmd --get-zones 2>/dev/null); do
        for port in $SWS_FIREWALL_PORTS; do
            firewall-cmd --zone="$zone" --remove-port="$port" >/dev/null 2>&1 || true
            firewall-cmd --permanent --zone="$zone" --remove-port="$port" >/dev/null 2>&1 || true
        done
    done
    echo "    firewall: the ports of ClearHMI are closed"
}

# ── Disinstallazione ──────────────────────────────────────────────────────────
if [ "$UNINSTALL" -eq 1 ]; then
    echo "==> rimozione servizio e container"
    close_firewall_ports
    # Both names: the units of 2.28 and earlier are sws-*.
    for n in "$NAME" "$NAME_BEFORE"; do
        systemctl --user disable --now "$n" 2>/dev/null || true
        rm -f "${UNIT_DIR:?}/${n:?}.container"
    done
    # Anche il viewer: restava installato, e un `daemon-reload` lo rigenerava
    # puntato a un runtime che non c'era più (trovato il 02-10-2026).
    for n in "$VIEWER" "$VIEWER_BEFORE"; do
        systemctl --user stop "$n.service" 2>/dev/null || true
        rm -f "${UNIT_DIR:?}/${n:?}.container"
        podman rm -f "$n" >/dev/null 2>&1 || true
    done
    systemctl --user daemon-reload 2>/dev/null || true
    for n in "$NAME" "$NAME_BEFORE"; do podman rm -f "$n" >/dev/null 2>&1 || true; done
    if [ "$PURGE" -eq 1 ]; then
        echo "==> rimozione dati in $DATA (progetti compresi)"
        rm -rf "$DATA"
        # A panel not yet moved: the default folder before 2.29, or its link.
        if [ "$DATA" = "$DATA_DEFAULT" ] && [ -e "$DATA_BEFORE" ]; then
            echo "    e in $DATA_BEFORE (il nome prima della 2.29)"
            rm -rf "$DATA_BEFORE"
        fi
    else
        echo "    dati conservati in $DATA (--purge per cancellarli)"
    fi
    echo "==> fatto."
    exit 0
fi

# What runs now, before anything changes: the names can change in this run.
NAME_NOW="$(installed_unit "$NAME" "$NAME_BEFORE")"
VIEWER_NOW="$(installed_unit "$VIEWER" "$VIEWER_BEFORE")"
VIEWER_WAS_ACTIVE=0
if [ -n "$VIEWER_NOW" ] && systemctl --user is-active --quiet "$VIEWER_NOW.service" 2>/dev/null; then
    VIEWER_WAS_ACTIVE=1
fi

# ── Solo le unità: i parametri vengono dai quadlet già installati ─────────────
# Chi chiama (il runtime) non conosce il percorso dati sull'host né la rete con
# cui il pannello fu installato: li sa il quadlet che c'è adesso. Senza quel
# file non c'è niente da riscrivere — serve un'installazione completa.
if [ "$SOLO_UNITA" -eq 1 ]; then
    ESISTENTE="$UNIT_DIR/${NAME_NOW:-$NAME}.container"
    [ -f "$ESISTENTE" ] || {
        echo "ERRORE: --solo-unita senza $ESISTENTE: qui serve un'installazione completa." >&2
        exit 1; }
    TAG="$(sed -n 's/^Image=//p' "$ESISTENTE" | head -1)"
    TAG_EXPLICIT=1
    # The channel switch (25-11-2026): another image, pulled now. A moving tag
    # already in the local storage (an old `latest-arm64`) would otherwise
    # start the old image, because a unit pulls only a missing one.
    OLD_TAG="$TAG"
    # The image that runs now, by ID: «Torna alla versione precedente»
    # (immagini.sh) goes back to OLD_TAG only for this image (review of
    # 25-11-2026: guessing the old channel from image names moved panels that
    # never switched).
    OLD_ID="$(podman inspect "$NAME_NOW" --format '{{.Image}}' 2>/dev/null || true)"
    if [ -n "$IMAGE_REF" ]; then
        echo "==> solo le unità: immagine nuova $IMAGE_REF (era $TAG)"
        podman pull "$IMAGE_REF" || {
            echo "ERRORE: non riesco a scaricare $IMAGE_REF: niente cambia." >&2
            exit 1; }
        TAG="$IMAGE_REF"
    fi
    VECCHI_DATI="$(sed -n 's#^Volume=\(.*\)/config:/var/[a-z]*/config.*#\1#p' "$ESISTENTE" | head -1)"
    [ -n "$VECCHI_DATI" ] && DATA="$VECCHI_DATI"
    if grep -q '^Network=host' "$ESISTENTE"; then HOST_NETWORK=1; else HOST_NETWORK=0; fi
    # Le tre righe del tunnel (21-10-2026). Nel template sono commentate e le
    # scommenta l'installazione; una riscrittura delle sole unità ripartiva dal
    # template e quindi le **perdeva**. Due danni, e il secondo è il grave:
    # un pannello configurato a mano con `--tunnel` smetteva di chiamare il suo
    # gateway, e — peggio — un pannello installato con `--senza-cloud`, che dice
    # di no proprio con `Environment=SWS_TUNNEL_URL=` vuota, ricominciava a
    # chiamare il cloud dell'immagine. Un «no» non si revoca riscrivendo un file
    # di servizio.
    if grep -q '^Environment=SWS_TUNNEL_URL=' "$ESISTENTE"; then
        TUNNEL_URL="$(sed -n 's/^Environment=SWS_TUNNEL_URL=//p' "$ESISTENTE" | head -1)"
        TUNNEL_NOME="$(sed -n 's/^Environment=SWS_TUNNEL_NOME=//p' "$ESISTENTE" | head -1)"
        TUNNEL_TOKEN="$(sed -n 's/^Environment=SWS_TUNNEL_TOKEN=//p' "$ESISTENTE" | head -1)"
        if [ -z "$TUNNEL_URL" ]; then
            SENZA_CLOUD=1
            echo "==> solo le unità: il pannello era installato con --senza-cloud, e lo resta"
        else
            echo "==> solo le unità: tunnel verso $TUNNEL_URL conservato"
        fi
    fi
    echo "==> solo le unità: immagine $TAG, dati $DATA, rete $([ "$HOST_NETWORK" -eq 1 ] && echo host || echo bridge)"
fi

# ── 0. Validazione degli input ────────────────────────────────────────────────
# Tutto ciò che può far fallire l'installazione va controllato PRIMA di fermare
# il servizio. Succedeva il contrario: il passo 4 rimuoveva il container e solo
# il passo 5 si accorgeva che mancava la unit quadlet, lasciando il dispositivo
# senza runtime e senza modo di ripartire. Visto dal vivo il 2026-07-29.
if [ "$PULL" -eq 1 ] && [ -n "$IMAGE_ARCHIVE" ]; then
    echo "ERRORE: --pull e --image insieme non hanno senso: scegli da dove arriva l'immagine." >&2
    exit 1
fi
if [ -n "$IMAGE_ARCHIVE" ] && [ ! -f "$IMAGE_ARCHIVE" ]; then
    echo "ERRORE: archivio immagine non trovato: $IMAGE_ARCHIVE" >&2; exit 1
fi
# Prerequisiti del rootless, verificati PRIMA di toccare qualcosa (2026-09-09).
# Erano solo dichiarati nel commento in testa: con podman < 4.4 il passo quadlet
# falliva a metà, e senza subuid/subgid `podman run` moriva con un messaggio
# sulle mappature che non dice cosa fare. Gli stessi controlli, con gli stessi
# rimedi, li fa prima l'editor via ssh (sonda-dispositivo.sh, Q52): qui sono la
# rete di sicurezza per chi installa a mano. Qui e non prima perché --uninstall
# esce sopra e deve funzionare anche con un podman vecchio.
PODMAN_VER="$(podman version --format '{{.Client.Version}}' 2>/dev/null || podman --version 2>/dev/null | awk '{print $3}')"
PODMAN_MAJ="${PODMAN_VER%%.*}"; PODMAN_MIN="${PODMAN_VER#*.}"; PODMAN_MIN="${PODMAN_MIN%%[!0-9]*}"
case "$PODMAN_MAJ" in ''|*[!0-9]*) PODMAN_MAJ=0 ;; esac
case "$PODMAN_MIN" in ''|*[!0-9]*) PODMAN_MIN=0 ;; esac
if [ "$PODMAN_MAJ" -lt 4 ] || { [ "$PODMAN_MAJ" -eq 4 ] && [ "$PODMAN_MIN" -lt 4 ]; }; then
    if [ "$AUTOSTART" -eq 1 ]; then
        echo "ERRORE: podman ${PODMAN_VER:-?}: serve >= 4.4 (quadlet, per l'avvio automatico)." >&2
        echo "        Aggiorna podman dal gestore pacchetti del sistema, oppure --no-autostart" >&2
        echo "        (solo podman run, nessuna unit: il container non riparte al riavvio)." >&2
        echo "        Nessuna modifica effettuata." >&2
        exit 1
    fi
    # Con --no-autostart la unit quadlet non si scrive: un podman vecchio basta
    # per `podman run`, e chi lo chiede sa cosa perde (es. la macchina di
    # sviluppo, Debian 12 con podman 4.3).
    echo "NOTA: podman ${PODMAN_VER:-?} < 4.4: senza quadlet, --no-autostart è l'unica strada ed è quella scelta."
fi
# `grep -qs` sui due file, per nome utente o per uid: una funzione, perché la
# catena di && e || a mano si legge male e in shell hanno la stessa precedenza.
ha_mappatura() { grep -qs "^$(id -un):" "$1" || grep -qs "^$(id -u):" "$1"; }
if ! ha_mappatura /etc/subuid || ! ha_mappatura /etc/subgid; then
    echo "ERRORE: mancano le mappature subuid/subgid per $(id -un): podman senza root non può partire." >&2
    echo "        Da un amministratore:" >&2
    echo "          sudo usermod --add-subuids 100000-165535 --add-subgids 100000-165535 $(id -un)" >&2
    echo "          podman system migrate" >&2
    echo "        Nessuna modifica effettuata." >&2
    exit 1
fi
# L'architettura la sa il dispositivo, non chi lancia l'installazione: dall'IDE
# si installa su macchine diverse da quella di sviluppo. Qui e non prima perché
# --uninstall esce sopra e non deve mai pretendere un'architettura nota.
if [ "$PULL" -eq 1 ] && [ "$REGISTRY_REF_EXPLICIT" -eq 0 ]; then
    case "$(uname -m)" in
        aarch64|arm64) REGISTRY_REF="$REGISTRY_IMAGE:latest-arm64" ;;
        x86_64|amd64)  REGISTRY_REF="$REGISTRY_IMAGE:latest-amd64" ;;
        *)
            # Caso reale: userspace a 32 bit su SoC aarch64 dà `armv7l`. Con il
            # vecchio default cablato si scaricava un'immagine inavviabile e la
            # diagnosi partiva dalla parte sbagliata.
            echo "ERRORE: architettura $(uname -m) non riconosciuta." >&2
            echo "        Sono pubblicate solo latest-arm64 e latest-amd64." >&2
            echo "        Passa il riferimento per esteso (--pull <registry>:<tag>)" >&2
            echo "        oppure installa da archivio (--image <file>)." >&2
            echo "        Nessuna modifica effettuata." >&2
            exit 1
            ;;
    esac
fi
# --pull-only non installa niente, quindi la unit non le serve: pretenderla
# farebbe fallire il passo che deve solo procurare l'immagine.
if [ "$AUTOSTART" -eq 1 ] && [ "$PULL_ONLY" -eq 0 ] && [ ! -f "$UNIT_SRC" ]; then
    echo "ERRORE: manca la unit quadlet $UNIT_SRC" >&2
    echo "        Copiala accanto a questo script (sta in deploy/container/)," >&2
    echo "        oppure passa --no-autostart per installare senza avvio al boot." >&2
    echo "        Nessuna modifica effettuata: il runtime in esecuzione non è stato toccato." >&2
    exit 1
fi

# ── 1. Directory dati ─────────────────────────────────────────────────────────
# Saltata con --pull-only: chi sta solo procurando un'immagine non si aspetta
# che gli venga creata una gerarchia di cartelle sul dispositivo, e quando
# --pull-only precede un purge sarebbero comunque cancellate un attimo dopo.
if [ "$PULL_ONLY" -eq 0 ]; then
move_data_folder
echo "==> [1/6] directory dati $DATA"
for d in projects config logs viewer; do
    if [ -d "$DATA/$d" ]; then
        echo "    $d (già presente, contenuto conservato)"
    else
        mkdir -p "$DATA/$d" || {
            echo "ERRORE: non posso creare $DATA/$d — permessi?" >&2
            echo "        Su Pixsys OS usare un percorso sotto /data/user/, di proprietà dell'utente." >&2
            exit 1; }
        echo "    $d (creata)"
    fi
done

# La fiducia del browser del pannello (26-10-2026). Sostituisce il percorso del
# certificato del dispositivo, ritirato: chi sviluppa PixsysOS ha detto che la
# chiave in /mnt/protected/ssl e' gia' un errore e potrebbe sparire, e ha
# indicato come strada prevista l'archivio NSS dell'utente.
#
# Si guarda **la capacita', non la marca**: se c'e' certutil e l'archivio di
# questo utente si puo' scrivere, allora il certificato del runtime si puo'
# rendere fidato e il kiosk aprira' il sinottico senza avvisi. Vale sui Pixsys
# e su qualunque altro pannello con lo stesso Chromium, e non va corretto
# quando cambia il parco macchine.
#
# Il marcatore lo legge il runtime: con quello presente genera il certificato
# al primo avvio e parte gia' in HTTPS. Senza, resta in chiaro - accendere il
# TLS dove il browser non si fida vorrebbe dire l'interstiziale al posto del
# sinottico.
#
# Gira anche con --solo-unita, quindi l'aggiornamento della configurazione del
# servizio lo porta ai pannelli gia' installati.
rm -f "$DATA/config/certificato-dispositivo" "$DATA/config/tls-scelta"
install -m 0755 "$SRC_DIR/fiducia-browser.sh" "$DATA/config/fiducia-browser.sh" 2>/dev/null || true
if command -v certutil >/dev/null 2>&1 && [ -x "$DATA/config/fiducia-browser.sh" ]; then
    echo "fiducia-browser" > "$DATA/config/fiducia-browser"
    echo "    fiducia del browser: certutil c'e', il TLS si accendera' da se'"
    # La cartella delle unita' utente non c'e' per forza: sul WP630 non
    # esisteva, e il 30-10-2026 un'installazione pulita si e' fermata qui
    # («No such file or directory», con `set -e`) dopo aver gia' cancellato
    # tutto — pannello senza runtime. I quadlet stanno altrove
    # (~/.config/containers/systemd), quindi nessuno l'aveva mai creata.
    mkdir -p "$USER_UNIT_DIR"
    for U in clearhmi-trust.path clearhmi-trust.service; do
        # A copy of the installer without these files (the runtime copied only
        # three files until 25-11-2026) must not stop here with `set -e`, nor
        # empty the unit that runs: write through a temporary file.
        [ -f "$SRC_DIR/$U" ] || { echo "    $U non c'e' accanto all'installer: resta com'e'"; continue; }
        sed "s|$UNIT_DATA/config|$DATA/config|g" "$SRC_DIR/$U" > "$USER_UNIT_DIR/$U.nuovo" \
            && mv "$USER_UNIT_DIR/$U.nuovo" "$USER_UNIT_DIR/$U"
    done
    # The guard was called sws-fiducia until 2.28: out, once the new one is there.
    if [ -s "$USER_UNIT_DIR/clearhmi-trust.path" ] && [ -f "$USER_UNIT_DIR/sws-fiducia.path" ]; then
        systemctl --user disable --now sws-fiducia.path 2>/dev/null || true
        rm -f "${USER_UNIT_DIR:?}/sws-fiducia.path" "${USER_UNIT_DIR:?}/sws-fiducia.service"
    fi
    systemctl --user daemon-reload 2>/dev/null || true
    systemctl --user enable --now clearhmi-trust.path 2>/dev/null || true
    # Una volta subito: se il certificato c'e' gia', va reso fidato adesso e
    # non al prossimo cambio, che potrebbe non arrivare mai.
    "$DATA/config/fiducia-browser.sh" "$DATA/config" 2>/dev/null || true
else
    rm -f "$DATA/config/fiducia-browser"
    echo "    fiducia del browser: certutil non c'e' - il pannello resta in chiaro"
fi

# La www di un'installazione precedente non serve più (la SPA è nell'immagine).
# Segnalata e non cancellata: è roba dell'utente sul suo disco, e cancellare a
# sorpresa non è mai il comportamento giusto di un installer.
if [ -d "$DATA/www" ]; then
    echo "    www (non più usata: la SPA è nell'immagine — la lascio dov'è)"
fi

# Migrazione dai volumi nominati del layout pre-2026-07-28: solo su richiesta
# esplicita. Automatica era una trappola — la condizione "cartella vuota" è
# esattamente lo stato in cui `--uninstall --purge` lascia il dispositivo,
# quindi una reinstallazione dopo un purge resuscitava i dati appena eliminati.
if [ "$MIGRATE_VOLUMES" -eq 1 ]; then
    for pair in "sws-projects:projects" "sws-config:config" "sws-logs:logs"; do
        vol="${pair%%:*}"; sub="${pair##*:}"
        if podman volume exists "$vol" 2>/dev/null && [ -z "$(ls -A "$DATA/$sub" 2>/dev/null)" ]; then
            src="$(podman volume inspect "$vol" --format '{{.Mountpoint}}' 2>/dev/null || true)"
            if [ -n "$src" ] && [ -n "$(ls -A "$src" 2>/dev/null)" ]; then
                echo "    migrazione dal volume $vol → $DATA/$sub"
                cp -a "$src/." "$DATA/$sub/"
            fi
        fi
    done
elif podman volume exists sws-projects 2>/dev/null; then
    echo "    NOTA: esistono ancora i volumi nominati di un'installazione precedente."
    echo "          Se i progetti sembrano spariti: --migrate-volumes li recupera."
fi
fi   # fine del blocco saltato da --pull-only

# ── 1.5 Spazio disco disponibile ──────────────────────────────────────────────
# Un dispositivo con lo storage quasi pieno fa fallire `podman load`/`pull` con
# una cascata di errori di formato immagine fuorvianti ("no space left on
# device" annegato in mezzo a tentativi oci/dir che falliscono comunque per
# altri motivi, indipendentemente dallo spazio) — visto dal vivo il 2026-08-20
# su un TC620 con 18 immagini vecchie accumulate in poche settimane (~500MB
# l'una, solo quella in uso dal container serviva davvero). Controllato PRIMA
# di scaricare/caricare, con un messaggio che dice subito cosa fare.
if [ "$PULL" -eq 1 ] || [ -n "$IMAGE_ARCHIVE" ]; then
    STORAGE_ROOT="$(podman info --format '{{.Store.GraphRoot}}' 2>/dev/null || echo "$HOME")"
    AVAIL_KB="$(df -Pk "$STORAGE_ROOT" 2>/dev/null | awk 'NR==2{print $4}')"
    if [ -n "$IMAGE_ARCHIVE" ]; then
        ARCHIVE_KB=$(( $(stat -c%s "$IMAGE_ARCHIVE" 2>/dev/null || stat -f%z "$IMAGE_ARCHIVE" 2>/dev/null || echo 0) / 1024 ))
        # x3: l'archivio compresso da caricare, più i layer estratti nello
        # storage finale — stima prudente, non un calcolo esatto (podman non
        # lo espone prima di provare a caricare per davvero).
        NEEDED_KB=$(( ARCHIVE_KB * 3 ))
    else
        # --pull: la dimensione non si conosce finché non si scarica. Minimo
        # prudente basato sulla dimensione tipica delle immagini pubblicate
        # (~500MB) più lo stesso margine di estrazione.
        NEEDED_KB=$(( 500 * 1024 * 3 ))
    fi
    if [ -n "$AVAIL_KB" ] && [ "$AVAIL_KB" -gt 0 ] && [ "$AVAIL_KB" -lt "$NEEDED_KB" ]; then
        echo "ERRORE: spazio insufficiente su $STORAGE_ROOT." >&2
        echo "        Liberi: $((AVAIL_KB / 1024)) MB — ne servono almeno $((NEEDED_KB / 1024)) MB." >&2
        echo "        Immagini podman vecchie sono la causa più comune: elenca con" >&2
        echo "        'podman images' e libera con 'podman image prune -a -f'" >&2
        echo "        (rimuove tutto ciò che non è usato da un container in esecuzione)." >&2
        echo "        Nessuna modifica effettuata: il runtime in esecuzione non è stato toccato." >&2
        exit 1
    fi
fi

# ── 2. Immagine ───────────────────────────────────────────────────────────────
# Prima di toccare il servizio in esecuzione: se l'immagine non si procura, il
# dispositivo deve restare esattamente com'era.
if [ "$PULL" -eq 1 ]; then
    echo "==> [2/6] scarico $REGISTRY_REF"
    podman pull "$REGISTRY_REF" || {
        echo "ERRORE: pull fallito. Il runtime in esecuzione non è stato toccato." >&2
        echo "        L'immagine è pubblica: se la rete verso il registry non c'è," >&2
        echo "        usa --image <archivio> sul percorso offline." >&2
        exit 1; }
    TAG="$REGISTRY_REF"
elif [ -n "$IMAGE_ARCHIVE" ]; then
    echo "==> [2/6] carico l'immagine da $IMAGE_ARCHIVE"
    # Il riferimento si legge da `podman load`, non si indovina. Prima era
    # cablato a `localhost/sws-runtime:0.1.0-dev`: alla prima release con un
    # numero diverso l'installazione offline sarebbe morta su "immagine
    # assente" davanti a un archivio perfettamente valido, e il messaggio
    # avrebbe mandato a cercare il problema dalla parte sbagliata.
    LOAD_OUT=$(podman load -i "$IMAGE_ARCHIVE")
    echo "$LOAD_OUT" | tail -1
    LOADED=$(echo "$LOAD_OUT" | sed -n 's/^Loaded image: *//p' | tail -1)
    if [ "$TAG_EXPLICIT" -eq 1 ]; then
        : # --tag esplicito: vince su quello che dice l'archivio.
    elif [ -n "$LOADED" ]; then
        TAG="$LOADED"
    else
        echo "    NOTA: nome dell'immagine non riconosciuto nell'output di podman load," >&2
        echo "          uso $TAG. Se non combacia, passa --tag <riferimento>." >&2
    fi
else
    echo "==> [2/6] nessuna immagine indicata, uso quella già presente"
fi
podman image exists "$TAG" || {
    echo "ERRORE: immagine $TAG assente. Passa --pull, --image <archivio> o --tag <altro>." >&2
    exit 1
}
echo "    immagine: $TAG"

# --pull-only si ferma qui: l'immagine è sul dispositivo e il servizio in
# esecuzione non è stato toccato. Chi chiama può ora cancellare i dati sapendo
# che l'installazione successiva non dipende più dalla rete.
if [ "$PULL_ONLY" -eq 1 ]; then
    echo "==> immagine procurata. Niente altro toccato (--pull-only)."
    exit 0
fi
choose_names
move_to_new_registry_name

# ── 3. La SPA è dentro l'immagine ─────────────────────────────────────────────
# Controllata qui e non data per scontata: un'immagine costruita senza il layer
# www risponderebbe alle API servendo però una interfaccia vuota, e dal browser
# quella diagnosi è tutt'altro che ovvia (già costata tempo quando la SPA
# viaggiava a parte e il bind mount restava vuoto).
if [ "$SOLO_UNITA" -eq 1 ]; then
    echo "==> [3-4/6] solo le unità: immagine e container restano quelli che girano"
else
echo "==> [3/6] verifico che l'immagine contenga la SPA"
if podman run --rm --entrypoint /usr/bin/test "$TAG" -f "$CONTAINER_DIR/www/index.html" 2>/dev/null; then
    echo "    $CONTAINER_DIR/www/index.html presente"
else
    echo "ERRORE: l'immagine $TAG non contiene $CONTAINER_DIR/www/index.html." >&2
    echo "        È stata costruita prima del 2026-07-30, quando la SPA viaggiava a parte?" >&2
    echo "        Ricostruiscila con scripts/build_container.sh. Nessuna modifica effettuata." >&2
    exit 1
fi

# ── 4. Container preesistente ─────────────────────────────────────────────────
# Va rimosso comunque: un container creato da un'immagine precedente continua a
# usare quella, anche dopo `podman load` dello stesso tag.
echo "==> [4/6] rimuovo il container precedente, se c'è"
for n in "$NAME" "$NAME_NOW"; do
    [ -n "$n" ] || continue
    systemctl --user stop "$n" 2>/dev/null || true
    podman rm -f "$n" >/dev/null 2>&1 || true
done
fi

# ── 5. Avvio ──────────────────────────────────────────────────────────────────
# Nessun mount per www: la SPA è contenuto dell'immagine, e montarci sopra una
# directory dell'host la nasconderebbe — è esattamente come si otterrebbe una
# interfaccia vuota senza capire perché.
MOUNTS=(
    -v "$DATA/config:$CONTAINER_DIR/config"
    -v "$DATA/projects:$CONTAINER_DIR/projects"
    -v "$DATA/logs:$CONTAINER_DIR/logs"
)
# Numero di serie e modello della scheda (sorgente «host»): sull'host stanno nel
# device-tree, che podman non espone al container. Sola lettura, e solo se c'è
# (non esiste su x86): un mount con la sorgente mancante fa fallire l'avvio.
DEVICETREE=/sys/firmware/devicetree/base
if [ -d "$DEVICETREE" ]; then
    MOUNTS+=(-v "$DEVICETREE:/host/devicetree:ro")
fi
# The PLX800 I/O module (23-11-2026, plan 2026-11-23-plx800-sws-e-modulo-io):
# PixsysOS publishes it in the host /dev/shm, which the container does not
# see. The whole folder and not the single file: if the container starts
# before the system service has created the segment, a file mount fails, and
# the source could not find it later. Only where the segment exists.
PLX800_SHM=/dev/shm/qmb800_registers
if [ -e "$PLX800_SHM" ]; then
    MOUNTS+=(-v "/dev/shm:/dev/shm")
fi

if [ "$AUTOSTART" -eq 1 ]; then
    echo "==> [5/6] unit quadlet + linger"
    mkdir -p "$UNIT_DIR"
    # Già validato al passo 0, prima di fermare il servizio: qui resta come rete.
    [ -f "$UNIT_SRC" ] || { echo "ERRORE: manca $UNIT_SRC" >&2; exit 1; }

    # The units as they are now: if the new ones do not start, they come back.
    UNITS_BACKUP="$(mktemp -d)"
    for n in "$NAME_NOW" "$VIEWER_NOW"; do
        [ -z "$n" ] || cp -p "$UNIT_DIR/$n.container" "$UNITS_BACKUP/"
    done

    write_unit "$UNIT_SRC" "$NAME"
    if [ "$HOST_NETWORK" -eq 1 ]; then
        # PublishPort è incompatibile con Network=host: le porte sono già quelle
        # dell'host. Commentate, non rimosse, così si vede cosa è cambiato.
        sed -i -e 's/^PublishPort=/#PublishPort=/' \
            -e 's/^ContainerName=/Network=host\nContainerName=/' \
            "$UNIT_DIR/$NAME.container"
        echo "    Network=host (default — il multicast mDNS raggiunge la LAN)"
    else
        echo "    rete bridge (--bridge): porte pubblicate 7443/7444, ma"
        echo "    ATTENZIONE: \"Cerca runtime\" nell'IDE non troverà questo dispositivo." >&2
        echo "               Collegarsi a mano con http(s)://<ip>:7444." >&2
        # CRA, sessione 3: lo schermo si riconosce dal loopback, e il port
        # forwarder di podman senza root potrebbe non conservarlo.
        echo "    ATTENZIONE: il pannello potrebbe non riconoscere il proprio schermo come locale:" >&2
        echo "               imposta un PIN del progetto per il pannello di controllo, e leggi il" >&2
        echo "               codice di abbinamento nel log (podman logs $NAME | grep -i abbinamento)." >&2
    fi
    sed -i "s|^Image=.*|Image=$TAG|" "$UNIT_DIR/$NAME.container"
    # Aggiornamento del runtime (27-09-2026): il runtime deve sapere che
    # immagine esegue, il bus utente è quello dell'utente vero, e un'immagine
    # da archivio non ha un registry da seguire.
    sed -i "s|^Environment=SWS_IMAGE=.*|Environment=SWS_IMAGE=$TAG|" "$UNIT_DIR/$NAME.container"
    sed -i "s|/run/user/1000/bus|/run/user/$(id -u)/bus|g" "$UNIT_DIR/$NAME.container"
    # Il tunnel: si tolgono i commenti alle tre righe e ci si mettono i valori.
    # `|` come separatore di sed perché l'URL contiene `/`.
    if [ "$SENZA_CLOUD" -eq 1 ]; then
        sed -i "s|^#Environment=SWS_TUNNEL_URL=.*|Environment=SWS_TUNNEL_URL=|" "$UNIT_DIR/$NAME.container"
        echo "    tunnel: spento (--senza-cloud), il pannello non chiama il cloud"
    elif [ -n "$TUNNEL_URL" ]; then
        sed -i "s|^#Environment=SWS_TUNNEL_URL=.*|Environment=SWS_TUNNEL_URL=$TUNNEL_URL|" "$UNIT_DIR/$NAME.container"
        if [ -n "$TUNNEL_NOME" ]; then
            sed -i "s|^#Environment=SWS_TUNNEL_NOME=.*|Environment=SWS_TUNNEL_NOME=$TUNNEL_NOME|" "$UNIT_DIR/$NAME.container"
            sed -i "s|^#Environment=SWS_TUNNEL_TOKEN=.*|Environment=SWS_TUNNEL_TOKEN=$TUNNEL_TOKEN|" "$UNIT_DIR/$NAME.container"
            # Il token è nel file, e il file lo legge chi legge la home: 600.
            chmod 600 "$UNIT_DIR/$NAME.container"
            echo "    tunnel: questo pannello chiamerà $TUNNEL_URL come «$TUNNEL_NOME»"
        else
            echo "    tunnel: questo pannello chiamerà $TUNNEL_URL e aspetterà l'abbinamento col codice"
        fi
    else
        echo "    tunnel: il pannello chiama il cloud dell'immagine e aspetta l'abbinamento col codice"
        echo "            (per non farlo: --senza-cloud)"
    fi
    case "$TAG" in
        localhost/*)
            sed -i "s|^AutoUpdate=|#AutoUpdate=|" "$UNIT_DIR/$NAME.container"
            echo "    immagine da archivio: aggiornamento automatico spento (si aggiorna dall'IDE con un archivio)" ;;
        *:latest-*|*:rc-*|*:dev-*)
            echo "    aggiornamento: canale ${TAG##*:} (lo avvia il runtime su richiesta di un Admin)" ;;
        *)
            # A fixed version (26-11-2026): it follows nothing.
            sed -i "s|^AutoUpdate=|#AutoUpdate=|" "$UNIT_DIR/$NAME.container"
            echo "    versione fissata ${TAG##*:}: aggiornamento automatico spento (si torna a un canale dall'IDE)" ;;
    esac
    if [ "${PODMAN_MAJ:-0}" -lt 5 ] 2>/dev/null; then
        sed -i "s|^Notify=healthy|#Notify=healthy|" "$UNIT_DIR/$NAME.container"
        sed -i "s|^Timezone=local|#Timezone=local|" "$UNIT_DIR/$NAME.container"
        # `HealthCmd=` nasce con podman 4.5 (22-10-2026): su un 4.4 sarebbe una
        # chiave sconosciuta. Toglierla costa solo il controllo di salute inutile
        # del viewer, che su quelle versioni resta acceso e rumoroso.
        sed -i "s|^HealthCmd=none|#HealthCmd=none|" "$UNIT_DIR/$NAME.container"
        echo "    podman ${PODMAN_VER:-?} < 5: Notify=healthy, Timezone e HealthCmd tolti — l'aggiornamento non torna indietro da solo, la finestra è in UTC, e il viewer tiene il suo controllo di salute" >&2
    fi
    # La unit ha il percorso di default: riscrivere mount e config dell'host se --data diverso.
    if [ "$DATA" != "$UNIT_DATA" ]; then
        sed -i "s|^Volume=$UNIT_DATA/|Volume=$DATA/|; s|=$UNIT_DATA/config\$|=$DATA/config|" "$UNIT_DIR/$NAME.container"
        echo "    mount riscritti su $DATA"
    fi
    if [ -d "$DEVICETREE" ] && ! grep -q "/host/devicetree" "$UNIT_DIR/$NAME.container"; then
        sed -i "\#^Volume=.*:$CONTAINER_DIR/logs\$#a Volume=$DEVICETREE:/host/devicetree:ro" "$UNIT_DIR/$NAME.container"
        echo "    mount del device-tree (seriale/modello della scheda) aggiunto"
    fi
    if [ -e "$PLX800_SHM" ] && ! grep -q "^Volume=/dev/shm:/dev/shm" "$UNIT_DIR/$NAME.container"; then
        sed -i "\#^Volume=.*:$CONTAINER_DIR/logs\$#a Volume=/dev/shm:/dev/shm" "$UNIT_DIR/$NAME.container"
        echo "    PLX800 I/O module found: host /dev/shm mounted"
    fi

    # Senza linger i servizi utente muoiono al logout e non partono al boot:
    # è esattamente il motivo per cui il container non tornava su dopo un reboot.
    #
    # Q45 (misurato il 13-09-2026 sul TC620, Pixsys OS 2.1.1): `enable-linger`
    # per il PROPRIO utente non richiede alcun permesso speciale, con o senza
    # `sudo`. La causa non è una regola polkit di Pixsys: systemd distingue
    # `org.freedesktop.login1.set-self-linger` (il proprio linger — `allow_any:
    # yes` di default in `org.freedesktop.login1.policy`, nessun privilegio) da
    # `set-linger` (il linger di un ALTRO utente — quello sì riservato a root).
    # Verificato disattivando e riattivando il linger come `user`, senza sudo,
    # entrambe le direzioni riuscite. Non è quindi un limite dell'utente finale
    # come temeva la scheda originale: se questo passo fallisce oggi è un
    # sintomo di qualcos'altro di rotto sul dispositivo (systemd/polkit troppo
    # vecchio o diversamente configurato), non un ostacolo da aggirare con un
    # avviso — da qui in poi l'installazione si ferma invece di proseguire a
    # metà verso un container che non sopravviverebbe al primo reboot.
    if loginctl show-user "$USER" 2>/dev/null | grep -q "Linger=yes"; then
        echo "    linger già attivo"
    elif loginctl enable-linger "$USER" 2>/dev/null; then
        echo "    linger abilitato"
    else
        echo "ERRORE: non sono riuscito ad abilitare il linger per $USER." >&2
        echo "        Su un Pixsys OS aggiornato questo comando riesce senza sudo" >&2
        echo "        (systemd distingue il linger del proprio utente da quello di" >&2
        echo "        un altro, verificato il 13-09-2026) — un fallimento qui indica" >&2
        echo "        systemd/polkit più vecchi o configurati diversamente sul" >&2
        echo "        dispositivo, non un permesso mancante da aggirare." >&2
        echo "        Senza linger il container NON riparte dopo il reboot: si ferma" >&2
        echo "        qui invece di installare un dispositivo che si romperebbe al" >&2
        echo "        primo riavvio." >&2
        exit 1
    fi

    # ── Q25: commutazione web/LVGL comandata dal progetto ───────────────────
    #
    # Si installa sempre, anche su un dispositivo che userà solo il web: un
    # progetto LVGL può arrivare domani, e allora il pannello lo mostra da sé.
    # Il costo di averla installata e inerte è nullo — il viewer non ha
    # `WantedBy=`, quindi non parte finché non è il runtime a chiederlo.
    #
    # Mancano i sorgenti? Non è un motivo per far fallire l'installazione del
    # runtime, che è la cosa importante: si avvisa e si va avanti. Chi copia
    # solo `install-container.sh` e la unit del runtime — cosa che il README ha
    # sempre permesso — deve continuare a ottenere un dispositivo funzionante.
    if [ -f "$VIEWER_UNIT_SRC" ]; then
        write_unit "$VIEWER_UNIT_SRC" "$VIEWER"
        sed -i "s|^Image=.*|Image=$TAG|" "$UNIT_DIR/$VIEWER.container"
        case "$TAG" in
            *:latest-*|*:rc-*|*:dev-*) ;;
            *) sed -i "s|^AutoUpdate=|#AutoUpdate=|" "$UNIT_DIR/$VIEWER.container" ;;
        esac
        [ "$DATA" != "$UNIT_DATA" ] && \
            sed -i "s|^Volume=$UNIT_DATA/|Volume=$DATA/|" "$UNIT_DIR/$VIEWER.container"

        echo "    viewer LVGL installato (lo avvia il runtime quando il progetto lo chiede)"
        INSTALL_DISPLAY=1

    else
        echo "    NOTA: quadlet del viewer LVGL assente, salto quel pezzo." >&2
        echo "          Il runtime funziona lo stesso; un progetto LVGL non andrà a schermo." >&2
        INSTALL_DISPLAY=0
    fi

    # ── Il segno delle unità scelte (23-10-2026) ────────────────────────────
    #
    # Dice al runtime QUALI unità questa installazione ha deciso di avere, e
    # solo l'installer lo sa: il runtime vede che una unit non è caricata, ma
    # non sa dire se è perché nessuno l'ha voluta o perché l'installazione è
    # vecchia.
    #
    # Fino a oggi la differenza non serviva, perché le unità erano due e tutte
    # e due obbligatorie: un viewer assente voleva dire «installazione
    # precedente al suo quadlet», e valeva 0. Con un'unità OPZIONALE — OpenPLC,
    # deciso oggi: «non è detto che a tutti i clienti serva» — quella
    # presunzione si rovescia, e un'unità che non si vuole varrebbe 0 per
    # sempre: il pannello chiederebbe un aggiornamento dei quadlet a ogni giro.
    # (Dal 30-10-2026 OpenPLC non e' piu' un quadlet ma un container
    # persistente, e non entra in questo conto. Il segno resta: dice se c'e' il
    # viewer.)
    #
    # Il runtime legge questo file in `quadlet.rs` (`UnitaScelte`). Se manca,
    # fa come prima — ed è giusto: un pannello installato prima che questo file
    # esistesse è davvero un pannello che precede il suo quadlet.
    UNITA_SCELTE="\"$NAME.service\""
    [ "$INSTALL_DISPLAY" -eq 1 ] && UNITA_SCELTE="$UNITA_SCELTE, \"$VIEWER.service\""
    mkdir -p "$DATA/config"
    if printf '{"unita": [%s]}\n' "$UNITA_SCELTE" > "$DATA/config/unita-scelte.json"; then
        echo "    unità scelte registrate ($DATA/config/unita-scelte.json)"
    else
        # Non è un motivo per far fallire l'installazione: senza il file il
        # runtime fa come prima, che è il comportamento di sempre.
        echo "    ATTENZIONE: non sono riuscito a scrivere unita-scelte.json;" >&2
        echo "                la versione dei quadlet si conta come prima." >&2
    fi

    # La commutazione vecchia sull'host (fino al 29-09-2026): via, se c'è.
    # Finché restava, era inerte (il runtime non scrive più `display-target`),
    # ma un pezzo che non fa niente sull'host è un pezzo che un giorno confonde.
    VECCHIA=0
    for u in "${DISPLAY_UNITS_VECCHIE[@]}"; do
        if [ -f "$USER_UNIT_DIR/$u" ]; then
            systemctl --user disable --now "$u" >/dev/null 2>&1 || true
            rm -f "$USER_UNIT_DIR/$u"
            VECCHIA=1
        fi
    done
    [ -f "$APPLY_DIR_BEFORE/sws-display-apply.sh" ] && { rm -f "$APPLY_DIR_BEFORE/sws-display-apply.sh"; VECCHIA=1; }
    rm -f "$DATA/config/display-target"
    [ "$VECCHIA" -eq 1 ] && echo "    commutazione web/LVGL sull'host tolta: ora la fa il runtime"

    # The ports in the firewall, on a full installation. With --solo-unita the
    # runtime opens them at its first start, once (firewall::ensure_sws_ports).
    [ "$SOLO_UNITA" -eq 1 ] || open_firewall_ports

    # The names changed: the units with the other name go away, or two runtimes
    # would fight for the same ports.
    RENAMED=0
    if [ -n "$NAME_NOW" ] && [ "$NAME_NOW" != "$NAME" ]; then
        RENAMED=1
        echo "    the units change name: $NAME_NOW -> $NAME"
        [ -z "$VIEWER_NOW" ] || systemctl --user stop "$VIEWER_NOW.service" 2>/dev/null || true
        systemctl --user stop "$NAME_NOW.service" 2>/dev/null || true
        rm -f "${UNIT_DIR:?}/${NAME_NOW:?}.container"
        if [ -n "$VIEWER_NOW" ] && [ "$VIEWER_NOW" != "$VIEWER" ]; then
            rm -f "${UNIT_DIR:?}/${VIEWER_NOW:?}.container"
        fi
    fi

    systemctl --user daemon-reload
    if [ "$SOLO_UNITA" -eq 1 ]; then
        # Il runtime gira ancora (è lui che ha chiesto): va riavviato perché le
        # righe nuove del quadlet valgono solo per un container ricreato.
        if ! systemctl --user restart "$NAME"; then
            # After a channel switch (25-11-2026) or a change of names
            # (20-12-2026), a runtime that does not become healthy
            # (`Notify=healthy`) puts back the units and the image that ran.
            # `podman auto-update` has its own rollback; this restart has not,
            # and `Restart=always` would keep starting the broken image.
            if [ -n "$IMAGE_REF" ] || [ "$RENAMED" -eq 1 ]; then
                echo "ERRORE: $TAG non parte: torno a $OLD_TAG" >&2
                systemctl --user stop "$NAME" 2>/dev/null || true
                rm -f "${UNIT_DIR:?}/${NAME:?}.container" "${UNIT_DIR:?}/${VIEWER:?}.container"
                cp -p "$UNITS_BACKUP"/*.container "$UNIT_DIR/"
                printf '{"unita": ["%s.service"%s]}\n' "$NAME_NOW" "${VIEWER_NOW:+, \"$VIEWER_NOW.service\"}" \
                    > "$DATA/config/unita-scelte.json" || true
                systemctl --user daemon-reload
                systemctl --user restart "$NAME_NOW" || true
                if [ "$VIEWER_WAS_ACTIVE" -eq 1 ]; then
                    systemctl --user restart "$VIEWER_NOW.service" 2>/dev/null || true
                fi
            fi
            rm -rf "${UNITS_BACKUP:?}"
            exit 1
        fi
        # The switch held: remember the image it replaced, for «Torna
        # alla versione precedente».
        if [ -n "$IMAGE_REF" ]; then
            printf 'image_id=%s\nimage=%s\n' "$OLD_ID" "$OLD_TAG" > "$DATA/config/channel-switch-prev" || true
        fi
    else
        # A full installation decides the image: a channel chosen from the IDE
        # that was waiting, and the record of the last channel switch, no
        # longer apply. Removed only here, when the image and the units are
        # really replaced (review of 25-11-2026).
        rm -f "$DATA/config/update_channel.json" "$DATA/config/channel-switch-prev"
        systemctl --user start "$NAME"
    fi
    rm -rf "${UNITS_BACKUP:?}"

    # Il companion LVGL, se sta girando, va RIAVVIATO: il suo quadlet punta
    # all'immagine appena sostituita, ma un container già avviato continua con
    # quella vecchia finché qualcuno non lo ferma.
    #
    # Misurato sul WP630 il 2026-09-08: dopo l'aggiornamento il runtime girava
    # sull'immagine nuova e `sws-lvgl-viewer` su quella di due ore prima —
    # due versioni diverse sullo stesso pannello, e niente lo diceva. In più il
    # viewer aveva perso il WebSocket quando il runtime è stato sostituito e non
    # riconnetteva: lo schermo mostrava un fotogramma congelato, con la
    # retroilluminazione accesa. Un'ora di diagnosi.
    #
    # Solo se era già attivo: se il progetto non è LVGL non deve partire ora —
    # chi decide è il runtime, all'avvio.
    if [ "$VIEWER_WAS_ACTIVE" -eq 1 ] || systemctl --user is-active --quiet "$VIEWER.service" 2>/dev/null; then
        if systemctl --user restart "$VIEWER.service" 2>/dev/null; then
            echo "        companion LVGL riavviato sull'immagine nuova"
        else
            echo "    ATTENZIONE: companion LVGL non riavviato — resta sull'immagine" >&2
            echo "                precedente. Sul dispositivo, come utente user:" >&2
            echo "                systemctl --user restart $VIEWER.service" >&2
        fi
    fi

    # OpenPLC dopo SWS: se il download non riesce, SWS e' installato lo stesso,
    # e OpenPLC si riprova dall'IDE senza reinstallare niente.
    if [ "$CON_OPENPLC" -eq 1 ]; then
        installa_openplc \
            || echo "    ClearHMI e' installato lo stesso: OpenPLC si riprova dall'IDE (Device → Connessione)." >&2
    fi

else
    echo "==> [5/6] avvio diretto (--no-autostart: non riparte dopo il reboot)"
    PORTS=(-p 7443:7443 -p 7444:7444)
    [ "$HOST_NETWORK" -eq 1 ] && PORTS=(--network host)
    podman run -d --name "$NAME" "${PORTS[@]}" "${MOUNTS[@]}" \
        --restart=unless-stopped "$TAG" >/dev/null
fi

# ── 6. Verifica ───────────────────────────────────────────────────────────────
echo "==> [6/6] attendo che risponda"

# NON usare `hostname -I`: è un'opzione di net-tools e non esiste dove
# /usr/bin/hostname è quello di coreutils (Pixsys OS, per esempio). Con
# `set -euo pipefail` la sostituzione fallita fa abortire lo script proprio
# qui, a installazione già riuscita. `ip` c'è su qualunque Linux recente, e
# per di più elenca TUTTI gli indirizzi: questi device ne hanno spesso più di
# uno e indovinare "il primo" è fuorviante.
lan_ips() {
    ip -4 -o addr show scope global 2>/dev/null \
        | awk '{split($4,a,"/"); printf "%s ", a[1]}' || true
}
IPS="$(lan_ips)"
IPS="${IPS% }"
[ -n "$IPS" ] || IPS="localhost"

# ── Il browser del pannello Pixsys punta al viewer SWS ────────────────────────
#
# `chromium-start main-app` legge l'URL da D-Bus, quindi è lì che va scritto.
# Senza, il pannello mostra la pagina di configurazione (9443): è il valore di
# fabbrica, e un factory reset ce lo riporta.
#
# STA QUI, PRIMA DELL'ATTESA, e non dentro il ramo «/health ha risposto» dove
# stava: l'indirizzo a cui puntare il browser non dipende dal fatto che il
# runtime abbia risposto entro trenta secondi. Nel ramo vecchio, qualunque
# intoppo nell'attesa si portava via anche questo — senza dirlo.
#
# E NON E' PIU' MUTO: prima era un `if` senza `else` con gli errori buttati in
# /dev/null, quindi un SetUrl rifiutato (permessi, utente sbagliato, D-Bus
# assente) era indistinguibile da un successo. Il 2026-09-07 il maintainer ha
# installato il container e ha trovato il pannello ancora su Cockpit: GetUrl
# rispondeva 9443, cioè il valore di fabbrica — la chiamata non era mai andata
# a buon fine, e nel log dell'installazione non c'era una riga a dirlo.
# ── Lo schema non si scrive piu' a mano (23-10-2026) ────────────────────────
#
# Il runtime parla in chiaro finche' non esiste `config/tls.crt` e in TLS appena
# c'e' (`runtime/src/main.rs`, avvio del listener). Quel file sta sul disco
# del pannello e sopravvive a un aggiornamento, quindi l'installazione lo sa
# gia' prima di far partire il container: non serve indovinare.
#
# Finche' `http://` era scritto a mano, un pannello su cui qualcuno aveva acceso
# il TLS — col pulsante che la card «Certificato TLS» dell'IDE mette li' apposta
# — si prendeva il browser puntato su una porta che parla TLS, gli indirizzi
# stampati sbagliati, e due sonde su tre mute.
if [ -f "$DATA/config/tls.crt" ]; then SCHEMA=https; ALTRO=http; else SCHEMA=http; ALTRO=https; fi

# Una GET al runtime locale senza dover sapere con che schema risponde: prima
# quello che il certificato sul disco suggerisce, poi l'altro. `-k` perche' il
# certificato e' autofirmato per costruzione e qui si sta chiedendo a se stessi
# se si e' vivi, non si sta verificando l'identita' di nessuno.
sonda() { # sonda <:porta/percorso>
    curl -fsk --max-time 2 "$SCHEMA://localhost$1" 2>/dev/null && return 0
    curl -fsk --max-time 2 "$ALTRO://localhost$1" 2>/dev/null
}

URL_VIEWER="$SCHEMA://127.0.0.1:7443"
if ! command -v busctl >/dev/null 2>&1; then
    echo "    browser del pannello: busctl assente, non è un dispositivo Pixsys — salto"
elif ERR_URL="$(busctl --system call net.pixsys.Config1 /net/pixsys/Config1/WebBrowser/MainApp \
        net.pixsys.Config1.WebBrowser SetUrl s "$URL_VIEWER" 2>&1)"; then
    echo "    browser del pannello puntato su $URL_VIEWER"
else
    echo "    ATTENZIONE: non ho potuto puntare il browser del pannello su $URL_VIEWER" >&2
    echo "                ${ERR_URL:-(nessun messaggio)}" >&2
    echo "                Il runtime funziona e resta raggiungibile dalla rete, ma sullo" >&2
    echo "                schermo del pannello resta la pagina di prima. Sul dispositivo:" >&2
    echo "                busctl --system call net.pixsys.Config1 \\" >&2
    echo "                    /net/pixsys/Config1/WebBrowser/MainApp \\" >&2
    echo "                    net.pixsys.Config1.WebBrowser SetUrl s \"$URL_VIEWER\"" >&2
fi

for i in $(seq 1 30); do
    # Anche HTTPS: il container parte in HTTP finché non c'è un certificato in
    # config/, ma su un aggiornamento sopra una config che il TLS ce l'ha già
    # riparte in HTTPS — e un controllo solo-HTTP fallirebbe per trenta secondi
    # per poi dichiarare «il runtime non risponde» su un'installazione riuscita.
    # Stesso ragionamento (e stesso ordine) dell'health check in packaging.rs.
    if sonda ":7443/health" >/dev/null 2>&1; then
        echo "    /health ok dopo ${i}s"

        # Ricaricare il browser, altrimenti l'URL nuovo non lo vede nessuno.
        #
        # `chromium-start main-app` legge l'URL da D-Bus **all'avvio**: se il
        # browser sta già girando — e dopo un factory reset gira, sulla pagina
        # di configurazione — resta lì, e l'installazione sembra non aver
        # funzionato mentre e' perfettamente riuscita. Vale anche per gli
        # aggiornamenti: una SPA già caricata resta quella finché il browser non
        # riparte (docs/TEST_SETUPS.md).
        #
        # L'URL l'ha impostato la sezione prima dell'attesa; il ricaricamento
        # sta qui, nel ramo del successo, di proposito: si ricarica quando c'è
        # qualcosa da mostrare, altrimenti il pannello sbatte su un errore.
        #
        # E solo se il browser è GIÀ attivo: tenendo premuto STOP all'accensione
        # il launcher apre Cockpit su `chromium@wp-control.service` e non
        # raggiunge mai `desktop.target`. Avviare noi `main-app` coprirebbe la
        # via di fuga con cui si sistema un dispositivo mal configurato: chi
        # decide è il launcher. Niente sudo, lo concede la regola polkit
        # 17-chromium.rules (la stessa che concede al runtime la commutazione).
        if systemctl is-active --quiet chromium@main-app.service 2>/dev/null; then
            if systemctl restart chromium@main-app.service 2>/dev/null; then
                echo "    browser del pannello ricaricato sul nuovo URL"
            else
                echo "    ATTENZIONE: URL impostato ma browser non ricaricato — il pannello" >&2
                echo "                mostra ancora la pagina di prima. Sul dispositivo:" >&2
                echo "                systemctl restart chromium@main-app.service" >&2
            fi
        else
            # Non si indovina la causa. La prima stesura scriveva «(modalità
            # configurazione?)» e il 2026-09-08 ha sviato: il browser era
            # inattivo perché il progetto è LVGL e PixsysOS 2.1.0 lo tiene
            # DISABILITATO apposta — configurazione giusta, non un guasto. Un
            # messaggio che tira a indovinare manda a cercare dalla parte
            # sbagliata, e costa più del silenzio.
            if sonda ":7443/api/system" | grep -q '"voluto":"lvgl"'; then
                echo "    browser del pannello non attivo: giusto così, il progetto è LVGL"
                echo "                (lo schermo lo prende $VIEWER)"
            else
                echo "    browser del pannello non attivo: non lo tocco." >&2
                echo "                Se lo schermo resta nero, sul dispositivo COME UTENTE user:" >&2
                echo "                  systemctl status desktop.target" >&2
                echo "                  systemctl --user status $VIEWER" >&2
            fi
        fi

        # Com'è andata la commutazione dello schermo: la fa il runtime (Fase 4),
        # e la dice in `/api/system`. Si aspetta un poco, perché il runtime
        # attende che il launcher si decida.
        ESITO=""
        for _ in $(seq 1 15); do
            ESITO="$(sonda ":7443/api/system" \
                | python3 -c 'import json,sys; d=json.load(sys.stdin).get("display") or {}; m=d.get("messaggio"); print(d.get("esito","") + (" — " + m if m else ""))' 2>/dev/null || true)"
            case "$ESITO" in "") sleep 2 ;; *) break ;; esac
        done
        case "$ESITO" in
            "") echo "    commutazione web/LVGL: il runtime non ha ancora detto niente (vedi Device → Connessione)" ;;
            web*|lvgl*) echo "    commutazione web/LVGL: $ESITO" ;;
            *) echo "    ATTENZIONE: commutazione web/LVGL: $ESITO" >&2 ;;
        esac
        echo
        for a in $IPS; do
            echo "    viewer : $SCHEMA://$a:7443     IDE : $SCHEMA://$a:7444"
        done
        # Il codice di abbinamento (11-10-2026): un pannello senza utenti non
        # lascia entrare nessuno finché qualcuno non ne crea l'amministratore.
        # Si stampa qui perché è il primo posto in cui chi installa guarda.
        # Dalla porta del viewer (18-11-2026, CRA D16): il runtime dà il codice
        # solo a chi lo chiede da questo dispositivo, su quella porta. Con
        # `--bridge` il runtime potrebbe non riconoscere la richiesta come
        # locale: allora resta il log.
        CODICE="$(sonda ":7443/api/abbinamento" \
            | python3 -c 'import json,sys; d=json.load(sys.stdin); print(d.get("codice") or "" if d.get("in_attesa") else "")' 2>/dev/null || true)"
        if [ -n "$CODICE" ]; then
            echo
            echo "    ┌───────────────────────────────────────────────┐"
            echo "    │  CODICE DI ABBINAMENTO:  $CODICE  │"
            echo "    └───────────────────────────────────────────────┘"
            echo "    Il pannello non ha ancora utenti e non lascia entrare nessuno."
            echo "    Inserisci il codice nell'IDE («Connetti», insieme a utente e password"
            echo "    del suo amministratore) oppure apri la pagina del pannello qui sopra."
            echo "    Lo mostrano anche lo schermo e il log: podman logs $NAME | grep -i abbinamento"
        fi
        # La fiducia del browser (26-10-2026): niente da proporre e niente da
        # lanciare a mano. O il dispositivo ce la fa, e allora l'HTTPS si accende
        # da se' al primo avvio, o non ce la fa e lo si dice.
        if [ -f "$DATA/config/fiducia-browser" ]; then
            echo "    HTTPS: acceso da se' al primo avvio, e il browser del pannello se ne fida"
        else
            echo "    HTTPS: non automatico su questo dispositivo (manca certutil) - resta in chiaro"
        fi
        echo "    dati     : $DATA"
        echo "    immagine : $TAG"
        [ "$AUTOSTART" -eq 1 ] && echo "    stato    : systemctl --user status $NAME"
        echo "==> fatto."
        exit 0
    fi
    sleep 1
done

echo "ERRORE: il runtime non risponde su :7443 dopo 30s." >&2
echo "        Log:  podman logs $NAME" >&2
[ "$AUTOSTART" -eq 1 ] && echo "              journalctl --user -u $NAME -n 50" >&2
exit 1
