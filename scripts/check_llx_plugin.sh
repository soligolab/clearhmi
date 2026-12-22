#!/usr/bin/env bash
# Checks a built LLExec plugin: the four exported symbols, only libc as a
# dependency, and a glibc not newer than the devices' one (2.39 on PixsysOS 2.2.0).
set -euo pipefail
SO="${1:?usage: check_llx_plugin.sh <plugin.so>}"
MAX_GLIBC="${MAX_GLIBC:-2.39}"
fail() { echo "check_llx_plugin: $*" >&2; exit 1; }
syms=$(readelf -W --dyn-syms "$SO" | awk '$5=="GLOBAL" && $7!="UND"{print $8}' | sort | tr '\n' ' ')
[ "$syms" = "DestroyPlugin GetDataBlockDefs GetFunctionDefs InitializePlugin " ] || fail "exported symbols: $syms"
needed=$(readelf -d "$SO" | sed -n 's/.*Shared library: \[\(.*\)\]/\1/p; s/.*Libreria condivisa: \[\(.*\)\]/\1/p' | sort -u | tr '\n' ' ')
for n in $needed; do case "$n" in libc.so.6|libpthread.so.0|ld-linux-aarch64.so.1) ;; *) fail "unexpected dependency $n";; esac; done
g=$(readelf -V "$SO" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -V | tail -1)
[ "$(printf '%s\n%s\n' "$g" "$MAX_GLIBC" | sort -V | tail -1)" = "$MAX_GLIBC" ] || fail "asks GLIBC_$g, more than $MAX_GLIBC"
echo "check_llx_plugin: $SO ok (GLIBC_$g, needs: $needed)"
