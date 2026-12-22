#!/usr/bin/env bash
# Builds the LLExec plugin LLXPlugin_SwsBridge.so for arm64 (PLX800, WP630, TC620).
# Plan docs/plans/2026-11-23-logiclab-memoria-diretta.md. The compiler is the one
# of the aarch64 builder image (Ubuntu 24.04, glibc 2.39): the plugin must not ask
# a glibc newer than the one of the device (PixsysOS 2.2.0: 2.39).
#
# Usage: scripts/build_llx_plugin.sh      -> dist/llexec-plugin/arm64/LLXPlugin_SwsBridge.so
#                                            and dist/llexec-plugin/sws-llx-<version>-arm64.tar.gz,
#        the package to copy on a device: the plugin, install.sh, llx-ensure.sh, the
#        test tools and README.txt (phase 3, 09-12-2026).
set -euo pipefail
REPO="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$REPO/dist/llexec-plugin/arm64"
mkdir -p "$OUT"
podman run --rm -v "$REPO/llexec-plugin:/src:ro,Z" -v "$OUT:/out:Z" localhost/sws-runtime-builder:aarch64-cross \
  aarch64-linux-gnu-gcc -std=gnu11 -O2 -Wall -Wextra -Werror -fPIC -shared -fvisibility=hidden \
  -o /out/LLXPlugin_SwsBridge.so /src/sws_llx.c -lpthread
"$REPO/scripts/check_llx_plugin.sh" "$OUT/LLXPlugin_SwsBridge.so"
# The package for the fleet: one file to copy, one command to run.
VER="$(cat "$REPO/VERSION")"
PKG="$REPO/dist/llexec-plugin/sws-llx-$VER-arm64"
rm -rf "$PKG"
mkdir -p "$PKG/tools"
cp "$OUT/LLXPlugin_SwsBridge.so" "$REPO/llexec-plugin/install/install.sh" "$REPO/llexec-plugin/install/llx-ensure.sh" "$PKG/"
cp "$REPO"/llexec-plugin/tools/llx_*.py "$PKG/tools/"
cat > "$PKG/README.txt" <<TXT
SWS bridge for LogicLab (LLXPlugin_SwsBridge) $VER, arm64: PLX800, WP630, TC620.
As root, on the device:
  sh install.sh                 copy the plugin and the drop-in of logiclab.service
  sh install.sh --writes        only if SWS may write variables of the program
  systemctl restart logiclab    the PLC stops for some seconds
  sh install.sh --status        what is installed and what LLExec loaded
  sh install.sh --remove        everything away
Manual of SWS, chapter 06, «LogicLab». Test tools (as user): tools/llx_client.py, tools/llx_overtime.py.
TXT
tar -C "$REPO/dist/llexec-plugin" -czf "$PKG.tar.gz" "sws-llx-$VER-arm64"
echo "package: $PKG.tar.gz"

