#!/usr/bin/env bash
#
# SWS runtime installer for generic Linux x86_64 (systemd required).
# Run as root from the unpacked tarball directory, or from the repo root
# after running scripts/package.sh.
#
# Usage:
#   sudo ./install.sh            # install or upgrade
#   sudo ./install.sh --uninstall
#
# Paths used:
#   /opt/hmi/           — binaries, web assets, templates  (read-only after install)
#   /var/lib/hmi/       — project data, TLS config         (writable, persistent)
#   /etc/hmi/           — runtime.env options file          (root, readable by sws)
#   /etc/systemd/system/clearhmi-runtime.service
#   /etc/polkit-1/...   — what the control panel may change on the system
#
# The service runs as the system user `sws`, not root (18-11-2026, decision
# D19 of the CRA sessions), like the Tiny TY: the control panel gets network,
# time, reboot and power-off through the same polkit rule.

set -euo pipefail

INSTALL_DIR=/opt/hmi
DATA_DIR=/var/lib/hmi
CONF_DIR=/etc/hmi
FOLDERS_BEFORE=(/opt/sws:$INSTALL_DIR /var/lib/sws:$DATA_DIR /etc/sws:$CONF_DIR)
ENV_FILE="$CONF_DIR/runtime.env"
SERVICE_NAME=clearhmi-runtime
# The name until 2.28 (the rename of 20-12-2026): an install over it takes it
# off. Step B5 (2.31) removes this.
OLD_SERVICE=sws-runtime
SERVICE_FILE=/etc/systemd/system/${SERVICE_NAME}.service
SERVICE_USER=sws
POLKIT_PKLA=/etc/polkit-1/localauthority/50-local.d/50-hmi-control-panel.pkla
POLKIT_RULES=/etc/polkit-1/rules.d/50-hmi-control-panel.rules

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# ── Helpers ───────────────────────────────────────────────────────────────────

die() { echo "ERROR: $*" >&2; exit 1; }

# The folders before 2.29 (step B3 of the rename, plan
# docs/plans/2026-12-20-rinomina-clearhmi.md) get the new names once: `mv` on
# the same disk, then a link at the name before until 2.30, so that a package
# before 2.29 still installs and runs. Two folders: stop before any change.
move_folders() {
    local p old new
    for p in "${FOLDERS_BEFORE[@]}"; do
        old="${p%%:*}"; new="${p#*:}"
        if [ -d "$old" ] && [ ! -L "$old" ] && [ -e "$new" ]; then
            die "$old and $new both exist: move what you need into $new by hand, then remove $old"
        fi
    done
    for p in "${FOLDERS_BEFORE[@]}"; do
        old="${p%%:*}"; new="${p#*:}"
        [ -d "$old" ] && [ ! -L "$old" ] || continue
        systemctl stop "$SERVICE_NAME" "$OLD_SERVICE" 2>/dev/null || true
        mkdir -p "$(dirname "$new")"
        mv "$old" "$new"
        ln -s "$(basename "$new")" "$old"
        echo "    $old -> $new (a link at $old until 2.30)"
    done
}

# The control panel's initial PIN, as the runtime computes it
# (`control_panel/pin.rs`): the low six hex digits of the MAC of eth0, then
# ethernet0, then the first physical card in name order. Empty if none.
initial_pin() {
    local c
    for c in eth0 ethernet0 $(LC_ALL=C ls /sys/class/net 2>/dev/null); do
        [ -r "/sys/class/net/$c/address" ] || continue
        case "$c" in eth0|ethernet0) ;; *) [ -e "/sys/class/net/$c/device" ] || continue ;; esac
        local hex
        hex="$(tr -d ':\n' < "/sys/class/net/$c/address" | tr '[:upper:]' '[:lower:]')"
        [ ${#hex} -eq 12 ] && [ "$hex" != 000000000000 ] && { echo "${hex:6}"; return; }
    done
}

# The unit and the programs with the old name, off and away: two runtimes
# would fight for the same ports.
remove_old_name() {
    if [ -e "/etc/systemd/system/${OLD_SERVICE:?}.service" ]; then
        systemctl disable --now "$OLD_SERVICE" 2>/dev/null || true
        rm -f "/etc/systemd/system/${OLD_SERVICE:?}.service"
    fi
    rm -f "${INSTALL_DIR:?}/bin/${OLD_SERVICE:?}" "${INSTALL_DIR:?}/bin/${OLD_SERVICE:?}-launch.sh"
}

require_root() {
    [ "$(id -u)" -eq 0 ] || die "Run as root:  sudo $0 $*"
}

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

# ── Uninstall ─────────────────────────────────────────────────────────────────

if [ "${1:-}" = "--uninstall" ]; then
    require_root
    close_firewall_ports
    echo "==> Stopping and disabling $SERVICE_NAME..."
    systemctl stop    "$SERVICE_NAME" 2>/dev/null || true
    systemctl disable "$SERVICE_NAME" 2>/dev/null || true
    rm -f "$SERVICE_FILE" "$POLKIT_PKLA" "$POLKIT_RULES"
    remove_old_name
    systemctl daemon-reload
    echo "==> Removing $INSTALL_DIR ..."
    rm -rf "$INSTALL_DIR"
    echo ""
    echo "NOTE: project data in $DATA_DIR and config in $CONF_DIR are kept."
    echo "      Remove them manually if you want a clean wipe:"
    echo "      sudo rm -rf $DATA_DIR $CONF_DIR"
    exit 0
fi

# ── Install / upgrade ─────────────────────────────────────────────────────────

require_root

# Verify required files are present next to this script.
for f in bin/clearhmi-runtime bin/clearhmi-runtime-launch.sh www/index.html clearhmi-runtime.service polkit/50-hmi-control-panel.rules; do
    [ -e "$SCRIPT_DIR/$f" ] || die "Missing file: $SCRIPT_DIR/$f — run from the unpacked tarball."
done

echo "==> Creating directories..."
move_folders
mkdir -p "$INSTALL_DIR/bin" "$INSTALL_DIR/www" "$INSTALL_DIR/templates"
mkdir -p "$DATA_DIR/config" "$DATA_DIR/projects"
mkdir -p "$CONF_DIR"

if ! id "$SERVICE_USER" >/dev/null 2>&1; then
    echo "==> Creating the system user $SERVICE_USER..."
    useradd --system --home-dir "$DATA_DIR" --no-create-home \
        --shell /usr/sbin/nologin "$SERVICE_USER"
fi
# Serial ports for Modbus RTU: the unit gives the group too (SupplementaryGroups),
# this is for whoever runs the runtime by hand as `sws` for a test.
getent group dialout >/dev/null && usermod -aG dialout "$SERVICE_USER"
# The data were root's until 18-11-2026: an upgrade hands them over, or the
# runtime would not open its own projects any more.
chown -R "$SERVICE_USER:$SERVICE_USER" "$DATA_DIR"

echo "==> Installing the control panel's polkit rule..."
install -d -m 755 "$(dirname "$POLKIT_PKLA")" "$(dirname "$POLKIT_RULES")"
install -m 644 "$SCRIPT_DIR/polkit/50-hmi-control-panel.pkla" "$POLKIT_PKLA"
install -m 644 "$SCRIPT_DIR/polkit/50-hmi-control-panel.rules" "$POLKIT_RULES"

echo "==> Installing binary and launch wrapper..."
install -m 755 "$SCRIPT_DIR/bin/clearhmi-runtime"          "$INSTALL_DIR/bin/clearhmi-runtime"
install -m 755 "$SCRIPT_DIR/bin/clearhmi-runtime-launch.sh" "$INSTALL_DIR/bin/clearhmi-runtime-launch.sh"
[ -f "$SCRIPT_DIR/VERSIONE" ] && install -m 644 "$SCRIPT_DIR/VERSIONE" "$INSTALL_DIR/VERSIONE"

echo "==> Installing web assets..."
rm -rf "$INSTALL_DIR/www"
cp -r  "$SCRIPT_DIR/www" "$INSTALL_DIR/www"

echo "==> Installing templates..."
rm -rf "$INSTALL_DIR/templates"
cp -r  "$SCRIPT_DIR/templates" "$INSTALL_DIR/templates"

echo "==> Installing the device catalog..."
rm -rf "$INSTALL_DIR/catalogo"
[ -d "$SCRIPT_DIR/catalogo" ] && cp -r "$SCRIPT_DIR/catalogo" "$INSTALL_DIR/catalogo"

echo "==> Installing systemd service..."
cp "$SCRIPT_DIR/clearhmi-runtime.service" "$SERVICE_FILE"
remove_old_name

# Seed the env file only on the very first install so that subsequent
# upgrades never clobber the operator's settings.
if [ ! -f "$ENV_FILE" ]; then
    echo "==> Seeding $ENV_FILE (first install)..."
    cat > "$ENV_FILE" <<'ENVEOF'
# SWS runtime options.
# Sourced by /opt/hmi/bin/clearhmi-runtime-launch.sh at startup.
# Changes take effect after: systemctl restart clearhmi-runtime
#
# No default password: the runtime waits for its pairing code, printed at
# the end of the installation and in the log, and whoever types it chooses
# the first Admin's password.
#
# A recovery account, only for a project that has no users (optional):
# SWS_ADMIN_USER=admin
# SWS_ADMIN_PASSWORD=
ENVEOF
else
    echo "    $ENV_FILE already exists — settings preserved."
    # The factory value of the installers before 18-11-2026 goes: it is not
    # someone's credential, it is the one everybody knows.
    if grep -qx 'SWS_ADMIN_PASSWORD=admin' "$ENV_FILE"; then
        sed -i 's/^SWS_ADMIN_PASSWORD=admin$/# SWS_ADMIN_PASSWORD=admin  (factory value, switched off by the installer: the runtime pairs with its code)/' "$ENV_FILE"
        echo "    factory password admin/admin switched off in $ENV_FILE"
    fi
fi
# Root writes it, the service reads it.
chown "root:$SERVICE_USER" "$ENV_FILE"
chmod 640 "$ENV_FILE"

echo "==> Reloading systemd and enabling $SERVICE_NAME..."
systemctl daemon-reload
systemctl enable "$SERVICE_NAME"

# Restart if already running, otherwise start fresh.
if systemctl is-active --quiet "$SERVICE_NAME"; then
    echo "==> Restarting $SERVICE_NAME (upgrade)..."
    systemctl restart "$SERVICE_NAME"
else
    echo "==> Starting $SERVICE_NAME..."
    systemctl start "$SERVICE_NAME"
fi

# Give the service a moment to start and verify it answers /health. TLS is
# opt-in (config/tls.crt) and never seeded by this installer, so a fresh
# install serves plain HTTP on this same port — only a device that already
# had TLS enabled in a previous run (config/ persists across upgrades)
# answers HTTPS. Try both instead of assuming one.
sleep 2
if curl -sk https://localhost:7443/health 2>/dev/null | grep -q '"status":"ok"' \
    || curl -s http://localhost:7443/health 2>/dev/null | grep -q '"status":"ok"'; then
    echo "==> Health check: OK"
else
    echo "    Health check did not respond yet — the service may still be starting."
    echo "    Check: journalctl -u $SERVICE_NAME -n 30"
fi

echo ""
echo "==> Firewall"
open_firewall_ports

echo "==> Installation complete."
# `hostname -I` è un'opzione di net-tools: dove /usr/bin/hostname è quello di
# coreutils (Pixsys OS, per esempio) fallisce, e con `set -euo pipefail` la
# sostituzione fallita abortiva lo script proprio su questo messaggio finale,
# a installazione già completata. `ip` c'è su qualunque Linux recente ed elenca
# tutti gli indirizzi, non solo il primo.
lan_ips() {
    ip -4 -o addr show scope global 2>/dev/null \
        | awk '{split($4,a,"/"); printf "%s ", a[1]}' || true
}
IPS="$(lan_ips)"; IPS="${IPS% }"; [ -n "$IPS" ] || IPS="localhost"
# Same opt-in TLS logic as the health check above: print the scheme that
# actually matches what the runtime will serve, not a hardcoded https that's
# wrong on every fresh install.
SCHEME=http
[ -f "$DATA_DIR/config/tls.crt" ] && SCHEME=https
for a in $IPS; do
    echo "    Viewer  (operators):  $SCHEME://$a:7443"
    echo "    Admin   (IDE):        $SCHEME://$a:7444"
done
echo "    Logs:                 journalctl -u $SERVICE_NAME -f"
echo "    Config:               $ENV_FILE"
echo "    Projects:             $DATA_DIR/projects/"
# The pairing code (CRA D18): the first access, instead of admin/admin. Asked
# from this machine on the operator page's port, the only place besides the
# screen and the log that is shown it (D16).
code=""
for _ in $(seq 1 15); do
    # `|| true` inside: under `set -euo pipefail` a runtime not listening yet
    # would end the script here, before the code and before the retry.
    code="$( { curl -sk --max-time 2 "$SCHEME://127.0.0.1:7443/api/abbinamento" 2>/dev/null || true; } \
        | sed -n 's/.*"codice":"\([0-9A-Z-]*\)".*/\1/p')"
    [ -n "$code" ] && break
    sleep 1
done
echo ""
if [ -n "$code" ]; then
    echo "    Pairing code: $code"
    echo "    Type it in the IDE («Connect») or on the runtime's page, with the user"
    echo "    and password of the first Admin. It is also in: journalctl -u $SERVICE_NAME"
else
    echo "    The pairing code is in the log: journalctl -u $SERVICE_NAME | grep -i abbinamento"
    echo "    (none if the runtime already has users)"
fi
pin="$(initial_pin)"
if [ -n "$pin" ]; then
    echo ""
    echo "    Device control panel: initial PIN $pin"
    echo "    (the last 6 digits of the MAC; it holds only from the device's own screen,"
    echo "    until the project sets its own PIN)"
fi
