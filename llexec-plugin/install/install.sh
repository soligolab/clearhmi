#!/bin/sh
# Installs the LogicLab bridge of SWS on a device with LLExec. Run as root.
#   install.sh              copy the plugin and the ensure script, add the drop-in
#   install.sh --enable     after a crash loop: allow the plugin line again
#   install.sh --writes     allow SWS to write variables of the program (DATA and RETAIN);
#                           the project must also say `writes: true` in its source
#   install.sh --no-writes  read only again (the default)
#   install.sh --remove     take everything away and give LLExec its configuration back
#   install.sh --status     say what is installed and what LLExec loaded (changes nothing)
# LLExec loads the plugin at its next start: `systemctl restart logiclab`
# stops the PLC for some seconds, so it is left to who installs.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
DIR=/data/logiclab/sws-llx
DROPIN=/etc/systemd/system/logiclab.service.d/50-sws-llx.conf
LIB=/data/logiclab/lib/LLXPlugin_SwsBridge.so

# The devices (phase 3, 09-12-2026): LLExec in /data/logiclab with logiclab.service
# (PLX800, WP630, TC620, arm64). The TY570 keeps LLExec in /data/plcsys and starts
# it with runLLExec.sh: not supported yet, and the script says so.
status() {
  echo "device:   $(hostname) $(uname -m)"
  if [ -d /data/plcsys ] && [ ! -d /data/logiclab ]; then echo "LLExec:   /data/plcsys (TY570): not supported yet"; return 0; fi
  echo "service:  logiclab $(systemctl is-active logiclab.service 2>/dev/null || true)"
  CONF=$(readlink -f /data/logiclab/LLExecLinux.conf 2>/dev/null || true)
  [ -f "$CONF" ] || CONF=""
  echo "config:   ${CONF:-missing (LLExec never started: setup-logiclab.sh creates it at the first start)}"
  [ -f "$LIB" ] && echo "plugin:   $LIB" || echo "plugin:   not installed"
  [ -f "$DROPIN" ] && echo "drop-in:  $DROPIN" || echo "drop-in:  missing"
  if [ -n "$CONF" ] && [ -f "$CONF" ] && grep -q 'sws-llx-begin' "$CONF"; then
    echo "line:     $(sed -n 's|.*<!-- sws-llx-begin -->\(.*\)<!-- sws-llx-end -->.*|\1|p' "$CONF")"
  else
    echo "line:     not in the configuration (it goes in at the next start of logiclab)"
  fi
  [ -f "$DIR/writes" ] && echo "writes:   allowed since $(cat "$DIR/writes")" || echo "writes:   read only"
  [ -f "$DIR/disabled" ] && echo "DISABLED: $(cat "$DIR/disabled") — install.sh --enable puts it back"
  PID=$(systemctl show -p MainPID --value logiclab.service 2>/dev/null || echo 0)
  if [ "${PID:-0}" != 0 ] && grep -q LLXPlugin_SwsBridge "/proc/$PID/maps" 2>/dev/null; then
    echo "loaded:   yes, in LLExec (pid $PID)"
  else
    echo "loaded:   no"
  fi
  return 0
}

case "${1:-}" in
  --status) status; exit 0 ;;
  --enable) rm -f "$DIR/disabled" /run/sws-llx/starts; echo "enabled: the line goes back at the next start"; exit 0 ;;
  --writes) mkdir -p "$DIR"; date '+%F %T' > "$DIR/writes"; echo "writes allowed from the next start of logiclab"; exit 0 ;;
  --no-writes) rm -f "$DIR/writes"; echo "read only from the next start of logiclab"; exit 0 ;;
  --remove)
    rm -f "$DROPIN"; systemctl daemon-reload
    CONF=$(readlink -f /data/logiclab/LLExecLinux.conf)
    sed -i 's|<!-- sws-llx-begin -->.*<!-- sws-llx-end -->||' "$CONF"
    rm -f /data/logiclab/lib/LLXPlugin_SwsBridge.so
    echo "removed; restart logiclab to unload the plugin"; exit 0 ;;
esac
# Only where LLExec lives in /data/logiclab, and only for the machine of the library.
if [ ! -d /data/logiclab ]; then
  if [ -d /data/plcsys ]; then echo "this device keeps LLExec in /data/plcsys (TY570): not supported yet" >&2
  else echo "no LLExec here: /data/logiclab is missing" >&2; fi
  exit 1
fi
case "$(uname -m)" in
  aarch64) ;;
  *) echo "the plugin is built for aarch64, this device is $(uname -m)" >&2; exit 1 ;;
esac
# A new file and a rename: LLExec may have the old library mapped, and writing
# over a mapped library stops LLExec with SIGBUS.
install -D -m 0755 "$HERE/LLXPlugin_SwsBridge.so" /data/logiclab/lib/.LLXPlugin_SwsBridge.so.new
mv -f /data/logiclab/lib/.LLXPlugin_SwsBridge.so.new /data/logiclab/lib/LLXPlugin_SwsBridge.so
install -D -m 0755 "$HERE/llx-ensure.sh" "$DIR/llx-ensure.sh"
mkdir -p "$(dirname "$DROPIN")"
cat > "$DROPIN" <<CONF
# SWS: the LogicLab bridge (LLXPlugin_SwsBridge). install.sh --remove takes it away.
[Service]
ExecStartPre=$DIR/llx-ensure.sh
CONF
systemctl daemon-reload
echo "installed; restart logiclab to load the plugin (the PLC stops for some seconds)"
