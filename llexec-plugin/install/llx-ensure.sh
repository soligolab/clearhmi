#!/bin/sh
# Runs before every start of LLExec (ExecStartPre of logiclab.service, drop-in
# 50-sws-llx.conf). It puts ONE <plugin> line for LLXPlugin_SwsBridge in the
# LLExec configuration, between markers, only when it is safe; otherwise it
# takes the line away. Plan docs/plans/2026-11-23-logiclab-memoria-diretta.md.
#
# Why (fault bench of 30-11-2026 on the PLX800): a plugin that cannot load
# (file missing, symbol not resolved) stops LLExec with status 14 and systemd
# does not restart it; a plugin that crashes restarts LLExec in a loop. So:
#   1. the line goes in only if the plugin loads in a separate process (dlopen);
#   2. three starts in ten minutes with the line in: the line goes away, and
#      /data/logiclab/sws-llx/disabled says why. `install.sh --enable` puts it back.
# The script never stops LLExec: every error leaves the configuration as LLExec
# had it, and exits 0.
LIB=/data/logiclab/lib/LLXPlugin_SwsBridge.so
DIR=/data/logiclab/sws-llx
PARAMS="${HMI_LLX_PARAMS:-uid=1000}"
CONF=$(readlink -f /data/logiclab/LLExecLinux.conf 2>/dev/null) || exit 0
[ -f "$CONF" ] || exit 0
mkdir -p "$DIR" /run/sws-llx
# Writes (phase 2): only when who manages the PLC asked for them
# (`install.sh --writes` leaves the file `writes`). The plugin gets the sizes of
# the areas DATA and RETAIN from this configuration.
if [ -f "$DIR/writes" ]; then
  DATA=$(sed -n 's|.*<data size="\(0x[0-9a-fA-F]*\)".*|\1|p' "$CONF" | head -1)
  DATARET=$(sed -n 's|.*<dataret size="\(0x[0-9a-fA-F]*\)".*|\1|p' "$CONF" | head -1)
  PARAMS="$PARAMS;write=1;data=${DATA:-0x100000};dataret=${DATARET:-0x1000}"
fi
log() { echo "sws-llx-ensure: $*"; logger -t sws-llx-ensure "$*" 2>/dev/null || true; }

remove_line() {
  grep -q 'sws-llx-begin' "$CONF" || return 0
  sed -i 's|<!-- sws-llx-begin -->.*<!-- sws-llx-end -->||' "$CONF" && log "plugin line removed: $1"
}

# First time: a copy of the configuration as Pixsys wrote it.
# (Without our line, also when an older install already put it there.)
if [ ! -f "$DIR/LLExecLinux.conf.original" ]; then
  cp -a "$CONF" "$DIR/LLExecLinux.conf.original"
  sed -i 's|<!-- sws-llx-begin -->.*<!-- sws-llx-end -->||' "$DIR/LLExecLinux.conf.original"
fi

if [ -f "$DIR/disabled" ]; then remove_line "disabled ($(cat "$DIR/disabled"))"; exit 0; fi
if [ ! -f "$LIB" ]; then remove_line "the plugin file is missing"; exit 0; fi

# Starts in the last ten minutes, with the line in.
NOW=$(date +%s)
if grep -q 'sws-llx-begin' "$CONF"; then
  echo "$NOW" >> /run/sws-llx/starts
  RECENT=$(awk -v n="$NOW" 'n - $1 < 600' /run/sws-llx/starts | wc -l)
  if [ "$RECENT" -ge 3 ]; then
    echo "$RECENT starts in 10 minutes, at $(date '+%F %T')" > "$DIR/disabled"
    remove_line "$RECENT starts in 10 minutes"
    exit 0
  fi
fi

# The plugin must load in a separate process before LLExec loads it.
if ! LD_LIBRARY_PATH=/data/logiclab/lib python3 -c 'import ctypes,sys; ctypes.CDLL(sys.argv[1], mode=2)' "$LIB" 2>/dev/null; then
  remove_line "the plugin does not load (dlopen)"
  exit 0
fi

LINE="<plugin filename=\"$LIB\" params=\"$PARAMS\"/>"
if grep -q 'sws-llx-begin' "$CONF"; then
  grep -qF "$LINE" "$CONF" && exit 0
  remove_line "parameters changed"
fi
sed -i "s|</plugins>|<!-- sws-llx-begin -->$LINE<!-- sws-llx-end -->\n</plugins>|" "$CONF" && log "plugin line added ($PARAMS)"
exit 0
