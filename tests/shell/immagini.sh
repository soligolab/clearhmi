#!/usr/bin/env bash
#
# `deploy/container/immagini.sh` su un pannello finto (03-10-2026).
#
# Un podman finto tiene le immagini in una cartella (una sottocartella per ID,
# con nomi, versione, byte e data di creazione) e registra ogni chiamata;
# systemctl finto registra e basta. Si provano i tre comandi dello script:
# `stato` (prima volta e dopo un cambio d'immagine), `pulisci` (tiene attuale,
# precedente e quelle in uso) e `ritorna` (dati dall'istantanea, quadlet o tag).
# The fake `tag` moves a name as podman does, `untag` takes it off, and
# `image prune -f` deletes the images with no name: so the keep tag
# (`localhost/hmi-keep:<id>`, 21-12-2026) is tested against the prune of the
# stock unit podman-auto-update.service.
#
# Lo lancia scripts/check_quadlet.sh. Uso diretto: tests/shell/immagini.sh
set -euo pipefail
REPO="$(cd "$(dirname "$0")/../.." && pwd)"
T="$(mktemp -d)"
trap 'rm -rf "$T"' EXIT
LOG="$T/chiamate.log"
DB="$T/img"
mkdir -p "$T/bin" "$DB" "$T/unit" "$T/data/config" "$T/data/projects"
export SWS_IMMAGINI_UNIT_DIR="$T/unit"

cat > "$T/bin/podman" <<EOF
#!/usr/bin/env bash
DB="$DB"
echo "podman \$*" >> "$LOG"
# togli <dir> <name>: the image in <dir> loses <name>.
togli() {
  [ -f "\$1/nomi" ] || return 0
  local n; n="\$(tr ' ' '\\n' < "\$1/nomi" | grep -vxF -- "\$2" | tr '\\n' ' ' | sed 's/ *\$//')"
  echo "\$n" > "\$1/nomi"
}
case "\$1 \$2" in
  "inspect sws-runtime"|"inspect clearhmi-runtime") cat "$T/attuale" ;;
  "images -a") for d in "\$DB"/*; do [ -d "\$d" ] && echo "sha256:\$(basename "\$d")"; done ;;
  "ps -a") cat "$T/inuso" 2>/dev/null ;;
  "image exists") [ -d "\$DB/\$3" ] ;;
  "image inspect")
     [ -d "\$DB/\$3" ] || exit 1
     case "\$5" in
       *RepoTags*) cat "\$DB/\$3/nomi" ;;
       *hmi.quadlet*) cat "\$DB/\$3/label" 2>/dev/null ;;
       *image.version*) cat "\$DB/\$3/versione" ;;
       *Size*) cat "\$DB/\$3/byte" ;;
       *Created*) cat "\$DB/\$3/creata" ;;
     esac ;;
  "rmi -f") rm -rf "\$DB/\$3" ;;
  "tag "*)
     [ -d "\$DB/\$2" ] || exit 1
     for d in "\$DB"/*; do togli "\$d" "\$3"; done
     n="\$(cat "\$DB/\$2/nomi")"; echo "\$n\${n:+ }\$3" > "\$DB/\$2/nomi" ;;
  "untag "*) [ -d "\$DB/\$2" ] || exit 1; togli "\$DB/\$2" "\$3" ;;
  "image prune")
     for d in "\$DB"/*; do [ -n "\$(tr -d ' \\n' < "\$d/nomi")" ] || rm -rf "\$d"; done ;;
  "info --format") echo "$T/storage" ;;
esac
EOF
cat > "$T/bin/systemctl" <<EOF
#!/usr/bin/env bash
echo "systemctl \$*" >> "$LOG"
EOF
# df finto: lo spazio libero cresce di 100 per ogni immagine tolta.
cat > "$T/bin/df" <<EOF
#!/usr/bin/env bash
echo Avail; echo \$(( 10000 - 100 * \$(ls "$DB" | wc -l) ))
EOF
chmod +x "$T/bin/podman" "$T/bin/systemctl" "$T/bin/df"
export PATH="$T/bin:$PATH"

immagine() {  # immagine <id> <versione> <byte> <creata> <nomi>
    mkdir -p "$DB/$1"
    echo "$2" > "$DB/$1/versione"; echo "$3" > "$DB/$1/byte"; echo "$4" > "$DB/$1/creata"; echo "$5" > "$DB/$1/nomi"
}
immagine aaa 2.12.0-dev.1 100 10 "localhost/sws-runtime:2.12.0-dev.1-arm64"
immagine bbb 2.12.0-rc.14 100 20 "localhost/sws-runtime:2.12.0-rc.14-arm64"
immagine ccc 2.12.0-rc.16 100 30 "localhost/sws-runtime:2.12.0-rc.16-arm64"
immagine ddd 2.12.0-rc.12 100 25 "ghcr.io/soligolab/sws-runtime:rc-arm64"
immagine eee 2.12.0-rc.17 100 40 "localhost/sws-runtime:2.12.0-rc.17-arm64"
echo eee > "$T/attuale"
printf 'eee\neee\n' > "$T/inuso"

C="$T/data/config"
cat > "$T/unit/sws-runtime.container" <<EOF
[Container]
Image=localhost/sws-runtime:2.12.0-rc.17-arm64
Environment=SWS_IMAGE=localhost/sws-runtime:2.12.0-rc.17-arm64
Volume=$T/data/config:/var/sws/config
Volume=$T/data/projects:/var/sws/projects
EOF
sed 's/^Environment=.*//' "$T/unit/sws-runtime.container" > "$T/unit/sws-lvgl-viewer.container"
S="$REPO/deploy/container/immagini.sh"
esci=0
prova() { if eval "$2"; then echo "  ✓ $1"; else echo "  ✗ $1"; esci=1; fi; }
j() { python3 -c "import json,sys; d=json.load(open('$C/immagini.json')); print($1)"; }

# ── stato, prima volta: la precedente è la più recente fra le altre ──────────
bash "$S" stato "$C" > "$T/out.log"
prova "stato prima volta: attuale eee"                 "[ \"\$(j \"d['attuale']['id']\")\" = eee ]"
prova "stato prima volta: precedente la più recente"   "[ \"\$(j \"d['precedente']['versione']\")\" = 2.12.0-rc.16 ]"
prova "stato: da togliere = le altre tre"              "[ \"\$(j \"d['da_togliere']\")\" = 3 ]"

# ── stato dopo un aggiornamento: quella di prima diventa la precedente ────────
immagine fff 2.12.0-rc.18 100 50 "localhost/sws-runtime:2.12.0-rc.18-arm64"
echo fff > "$T/attuale"; printf 'fff\n' > "$T/inuso"
bash "$S" stato "$C" > "$T/out.log"
prova "dopo un cambio: precedente = l'attuale di prima" "[ \"\$(j \"d['precedente']['id']\")\" = eee ]"
# The keep tag follows attuale and precedente: ccc (precedente of the first
# stato) loses it.
prova "keep: attuale e precedente hanno il keep tag"   "grep -qw 'localhost/hmi-keep:fff' '$DB/fff/nomi' && grep -qw 'localhost/hmi-keep:eee' '$DB/eee/nomi'"
prova "keep: una terza immagine perde il keep tag"     "! grep -q hmi-keep '$DB/ccc/nomi' && grep -qx 'localhost/sws-runtime:2.12.0-rc.16-arm64' '$DB/ccc/nomi'"
prova "keep: immagini.json non mostra il keep tag"     "! grep -q hmi-keep '$C/immagini.json' && [ \"\$(j \"d['precedente']['nomi']\")\" = localhost/sws-runtime:2.12.0-rc.17-arm64 ]"
prova "keep: l'uscita di stato non cambia"             "grep -qx 'stato: attuale fff, precedente eee' '$T/out.log'"

# ── ritorna, con istantanea, da archivio ─────────────────────────────────────
mkdir -p "$C/istantanea/config" "$C/istantanea/projects/casa/history" "$T/data/projects/casa/history" "$T/data/projects/casa/backups"
echo "vecchio" > "$C/istantanea/config/aggiornamento.yaml"
echo "nuovo"   > "$C/aggiornamento.yaml"
echo "db vecchio" > "$C/istantanea/projects/casa/history/historian.db"
echo "name: vecchio" > "$C/istantanea/projects/casa/project.yaml"
echo "db nuovo" > "$T/data/projects/casa/history/historian.db"
echo "wal nuovo" > "$T/data/projects/casa/history/historian.db-wal"
echo "copia" > "$T/data/projects/casa/history/historian-prima-della-pulizia-x.db"
echo "name: nuovo" > "$T/data/projects/casa/project.yaml"
echo "backup" > "$T/data/projects/casa/backups/b"
: > "$LOG"
bash "$S" ritorna "$C" 2.12.0-rc.18 > "$T/out.log"
prova "ritorna: config rimessa"                        "grep -q vecchio '$C/aggiornamento.yaml'"
prova "ritorna: progetto rimesso"                      "grep -q vecchio '$T/data/projects/casa/project.yaml'"
prova "ritorna: storico rimesso"                       "grep -q 'db vecchio' '$T/data/projects/casa/history/historian.db'"
prova "ritorna: via il -wal della versione nuova"      "[ ! -e '$T/data/projects/casa/history/historian.db-wal' ]"
prova "ritorna: la copia «prima della pulizia» resta"  "[ -f '$T/data/projects/casa/history/historian-prima-della-pulizia-x.db' ]"
prova "ritorna: i backups/ restano"                    "[ -f '$T/data/projects/casa/backups/b' ]"
prova "ritorna: quadlet sulla precedente (archivio)"   "grep -q '^Image=localhost/sws-runtime:2.12.0-rc.17-arm64$' '$T/unit/sws-runtime.container' && grep -q '^Image=localhost/sws-runtime:2.12.0-rc.17-arm64$' '$T/unit/sws-lvgl-viewer.container'"
prova "ritorna: ferma prima, riavvia dopo"             "grep -n 'stop' '$LOG' | head -1 | grep -q sws-runtime && tail -1 '$LOG' | grep -q 'start sws-runtime'"
prova "ritorna: esito con dati e versione scartata"    "python3 -c \"import json; d=json.load(open('$C/ritorno.json')); assert d['esito']=='riuscito' and d['dati'] and d['scartata']=='2.12.0-rc.18'\""
prova "ritorna: lo stato ora dice attuale eee"         "grep -q '^attuale=eee' '$C/immagini.stato' && grep -q '^precedente=fff' '$C/immagini.stato'"

# ── ritorna dal registro: la precedente senza nome localhost si ritagga ──────
echo ddd > "$T/attuale"
printf 'attuale=ddd\nprecedente=bbb\n' > "$C/immagini.stato"
sed -i 's|^Image=.*|Image=ghcr.io/soligolab/sws-runtime:rc-arm64|' "$T/unit/sws-runtime.container"
echo "ghcr.io/soligolab/sws-runtime:2.12.0-rc.14-arm64" > "$DB/bbb/nomi"
rm -rf "$C/istantanea"
: > "$LOG"
bash "$S" ritorna "$C" 2.12.0-rc.12 > "$T/out.log"
prova "registro: podman tag della precedente sul canale" "grep -q 'podman tag bbb ghcr.io/soligolab/sws-runtime:rc-arm64' '$LOG'"
prova "registro: senza istantanea, dati=false"         "python3 -c \"import json; assert not json.load(open('$C/ritorno.json'))['dati']\""

# ── ritorna dopo un cambio di canale (25-11-2026): l'installer ha scritto quale
# immagine ha sostituito; solo per quella il quadlet torna al riferimento di prima.
echo ddd > "$T/attuale"
printf 'attuale=ddd\nprecedente=bbb\n' > "$C/immagini.stato"
sed -i 's|^Image=.*|Image=ghcr.io/soligolab/sws-runtime:latest-arm64|' "$T/unit/sws-runtime.container"
echo "ghcr.io/soligolab/sws-runtime:2.27.0-dev.4-arm64" > "$DB/bbb/nomi"
printf 'image_id=bbb\nimage=ghcr.io/soligolab/sws-runtime:2.27.0-dev.4-arm64\n' > "$C/channel-switch-prev"
echo '{"channel":"stabile","since_ms":1}' > "$C/update_channel.json"
: > "$LOG"
bash "$S" ritorna "$C" 2.27.0 > "$T/out.log"
prova "canale: il quadlet torna alla versione fissata"  "grep -q '^Image=ghcr.io/soligolab/sws-runtime:2.27.0-dev.4-arm64$' '$T/unit/sws-runtime.container'"
prova "canale: niente podman tag sul canale nuovo"      "! grep 'podman tag' '$LOG' | grep -qv 'localhost/hmi-keep:'"
prova "canale: il segno del cambio si toglie"            "[ ! -e '$C/channel-switch-prev' ]"
prova "canale: il canale scelto non torna"               "[ ! -e '$C/update_channel.json' ]"

# ── ritorna su un pannello che non ha mai cambiato canale: un nome di canale
# rimasto sulla precedente non sposta il pannello (review del 25-11-2026).
echo ddd > "$T/attuale"
printf 'attuale=ddd\nprecedente=bbb\n' > "$C/immagini.stato"
sed -i 's|^Image=.*|Image=ghcr.io/soligolab/sws-runtime:rc-arm64|' "$T/unit/sws-runtime.container"
echo "ghcr.io/soligolab/sws-runtime:latest-arm64" > "$DB/bbb/nomi"
: > "$LOG"
bash "$S" ritorna "$C" 2.26.0-rc.1 > "$T/out.log"
prova "senza cambio: il canale resta"                    "grep -q '^Image=ghcr.io/soligolab/sws-runtime:rc-arm64$' '$T/unit/sws-runtime.container'"
prova "senza cambio: podman tag sul canale di sempre"    "grep -q 'podman tag bbb ghcr.io/soligolab/sws-runtime:rc-arm64' '$LOG'"

# ── ritorna dalla 2.29 alla 2.28 (la rinomina, 20-12-2026): le unità si chiamano
# clearhmi-*, la precedente cerca sws-*. I nomi vecchi tornano prima dell'avvio.
new_units() {
    sed -e 's/sws-runtime/clearhmi-runtime/g' -e 's#:/var/sws/#:/var/hmi/#' -e 's/^\[Container\]$/[Container]\nContainerName=clearhmi-runtime/' "$T/unit/sws-runtime.container" > "$T/unit/clearhmi-runtime.container"
    printf '[Unit]\nAfter=clearhmi-runtime.service\n[Container]\nImage=ghcr.io/soligolab/clearhmi-runtime:rc-arm64\nEntrypoint=clearhmi-lvgl-viewer\nVolume=/data/user/hmi/viewer:/var/hmi/viewer\nEnvironment=SWS_VIEWER_DATA=/var/hmi/viewer\n' > "$T/unit/clearhmi-lvgl-viewer.container"
    rm -f "$T/unit/sws-runtime.container" "$T/unit/sws-lvgl-viewer.container"
    echo '{"unita": ["clearhmi-runtime.service", "clearhmi-lvgl-viewer.service"]}' > "$C/unita-scelte.json"
    echo ddd > "$T/attuale"
    printf 'attuale=ddd\nprecedente=bbb\n' > "$C/immagini.stato"
    : > "$LOG"
}
new_units; echo 10 > "$DB/ddd/label"
bash "$S" ritorna "$C" 2.29.0 > "$T/out.log"
prova "alla 2.28: le unità sono di nuovo sws-*"         "[ -f '$T/unit/sws-runtime.container' ] && [ -f '$T/unit/sws-lvgl-viewer.container' ] && [ ! -e '$T/unit/clearhmi-runtime.container' ] && [ ! -e '$T/unit/clearhmi-lvgl-viewer.container' ]"
prova "alla 2.28: il viewer parte col nome vecchio"     "grep -q '^Entrypoint=sws-lvgl-viewer$' '$T/unit/sws-lvgl-viewer.container' && grep -q '^After=sws-runtime.service$' '$T/unit/sws-lvgl-viewer.container'"
prova "alla 2.28: segue il registro vecchio"            "grep -q 'podman tag bbb ghcr.io/soligolab/sws-runtime:rc-arm64' '$LOG'"
prova "alla 2.28: si ferma il nuovo, parte il vecchio"  "grep -q 'stop clearhmi-lvgl-viewer.service clearhmi-runtime.service' '$LOG' && tail -1 '$LOG' | grep -q 'start sws-runtime.service'"
prova "alla 2.28: unità scelte coi nomi vecchi"         "grep -q 'sws-runtime.service' '$C/unita-scelte.json' && ! grep -q clearhmi '$C/unita-scelte.json'"
prova "alla 2.28: i dati nel container in /var/sws"   "grep -q ':/var/sws/projects$' '$T/unit/sws-runtime.container' && grep -q '^Volume=/data/user/hmi/viewer:/var/sws/viewer$' '$T/unit/sws-lvgl-viewer.container' && grep -q '=/var/sws/viewer$' '$T/unit/sws-lvgl-viewer.container'"
prova "alla 2.28: via tutti i keep tag (2.28 non li sa)" "! grep -q hmi-keep \"$DB\"/*/nomi"
# Fra due versioni con i nomi nuovi non cambia niente.
new_units; echo 10 > "$DB/bbb/label"
bash "$S" ritorna "$C" 2.29.1 > "$T/out.log"
prova "fra due 2.29: le unità restano clearhmi-*"       "[ -f '$T/unit/clearhmi-runtime.container' ] && [ ! -e '$T/unit/sws-runtime.container' ] && tail -1 '$LOG' | grep -q 'start clearhmi-runtime.service'"
prova "fra due 2.29: i dati restano in /var/hmi"        "grep -q ':/var/hmi/projects$' '$T/unit/clearhmi-runtime.container'"

# ── pulisci: tiene attuale, precedente e quelle in uso ───────────────────────
echo fff > "$T/attuale"; printf 'fff\naaa\n' > "$T/inuso"
printf 'attuale=fff\nprecedente=eee\n' > "$C/immagini.stato"
mkdir -p "$C/istantanea/config"
bash "$S" pulisci "$C" > "$T/out.log"
prova "pulisci: resta l'attuale"                       "[ -d '$DB/fff' ]"
prova "pulisci: resta la precedente"                   "[ -d '$DB/eee' ]"
prova "pulisci: resta quella in uso da un container"   "[ -d '$DB/aaa' ]"
prova "pulisci: tolte le altre"                        "[ ! -d '$DB/bbb' ] && [ ! -d '$DB/ccc' ] && [ ! -d '$DB/ddd' ]"
prova "pulisci: tolta l'istantanea"                    "[ ! -d '$C/istantanea' ]"
prova "pulisci: esito nel JSON"                        "[ \"\$(j \"d['pulizia']['liberati_byte']\")\" = 300 ] && [ \"\$(j \"len(d['pulizia']['tolte'])\")\" = 3 ]"
bash "$S" pulisci "$C" > "$T/out.log"
prova "pulisci di nuovo: niente da togliere"           "[ \"\$(j \"d['pulizia']['liberati_byte']\")\" = 0 ]"
prova "pulisci: keep tag su attuale e precedente"      "grep -qw 'localhost/hmi-keep:fff' '$DB/fff/nomi' && grep -qw 'localhost/hmi-keep:eee' '$DB/eee/nomi' && ! grep -q hmi-keep '$DB/aaa/nomi'"

# ── aggiornamento sullo stesso tag di canale (PLX800, 21-12-2026) ────────────
# podman-auto-update.service moves `dev-arm64` to the new image and then runs
# `podman image prune -f`. The old image keeps only the keep tag: the prune
# does not delete it, and the next `stato` finds it as precedente.
immagine ggg 2.29.0-dev.3 100 60 "ghcr.io/soligolab/clearhmi-runtime:dev-arm64"
immagine hhh 2.29.0-dev.4 100 70 ""
immagine iii 2.29.0-dev.2 100 55 ""
echo 10 > "$DB/ggg/label"; echo 10 > "$DB/hhh/label"
echo ggg > "$T/attuale"; printf 'ggg\n' > "$T/inuso"
printf 'attuale=ggg\nprecedente=\n' > "$C/immagini.stato"
bash "$S" stato "$C" > "$T/out.log"
prova "stesso tag: l'immagine che gira ha il keep tag"     "grep -qw 'localhost/hmi-keep:ggg' '$DB/ggg/nomi'"
podman tag hhh ghcr.io/soligolab/clearhmi-runtime:dev-arm64
podman image prune -f
prova "stesso tag: la prune tiene l'immagine di prima"     "[ -d '$DB/ggg' ] && grep -qx 'localhost/hmi-keep:ggg' '$DB/ggg/nomi'"
prova "stesso tag: la prune toglie quelle senza nome"      "[ ! -d '$DB/iii' ]"
echo hhh > "$T/attuale"; printf 'hhh\n' > "$T/inuso"
bash "$S" stato "$C" > "$T/out.log"
prova "stesso tag: stato trova la precedente"              "grep -qx 'stato: attuale hhh, precedente ggg' '$T/out.log' && [ \"\$(j \"d['precedente']['id']\")\" = ggg ]"
prova "stesso tag: il JSON non mostra il keep tag"         "! grep -q hmi-keep '$C/immagini.json' && [ -z \"\$(j \"d['precedente']['nomi']\")\" ]"
# ritorna: the precedente has only the keep tag (registry case). The channel
# name goes back to it; the quadlet never points to the keep tag.
sed -i 's|^Image=.*|Image=ghcr.io/soligolab/clearhmi-runtime:dev-arm64|' "$T/unit/clearhmi-runtime.container"
rm -f "$C/channel-switch-prev"
: > "$LOG"
bash "$S" ritorna "$C" 2.29.0-dev.4 > "$T/out.log"
prova "stesso tag: ritorna ritagga il canale"              "grep -q 'podman tag ggg ghcr.io/soligolab/clearhmi-runtime:dev-arm64$' '$LOG'"
prova "stesso tag: il quadlet non punta al keep tag"       "! grep -q hmi-keep '$T/unit/clearhmi-runtime.container' '$T/unit/clearhmi-lvgl-viewer.container' && grep -qx 'Image=ghcr.io/soligolab/clearhmi-runtime:dev-arm64' '$T/unit/clearhmi-runtime.container'"
prova "stesso tag: la scartata resta protetta"             "grep -qx 'localhost/hmi-keep:hhh' '$DB/hhh/nomi' && grep -q '^precedente=hhh' '$C/immagini.stato'"

if [ "$esci" -ne 0 ]; then
    echo "  ultima uscita:"; sed 's/^/      /' "$T/out.log"
    echo "  chiamate:"; sed 's/^/      /' "$LOG" | tail -20
fi
exit "$esci"
