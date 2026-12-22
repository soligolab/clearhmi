# shellcheck shell=bash
# What the three image builds (build_container.sh, build_container_x86_64.sh,
# build_armv7.sh) share since 22-11-2026: part 2 of the plan
# docs/plans/2026-11-22-dev-rc-release-e-portale-di-sviluppo.md.
#
#   profilo_cargo VERSION          dev-image for a -dev, release for rc and release
#   impronta_rust GAMBA PROFILO BUILDER
#                                  a hash of everything the Rust build depends on
#   rust_aggiornato FILE IMPRONTA  true when FILE holds IMPRONTA (nothing to compile)
#   segna_rust FILE IMPRONTA       write it, after a build that succeeded
#   controlla_pubblicazione VERSION
#                                  refuse a push from the wrong branch or an untagged HEAD
#   tag_mobili VERSION ARCH        the moving tags (rc-arm64, dev-amd64…) this push moves
#
# Sourced, not run. Needs $REPO.
# shellcheck source=scripts/lib_old_names.sh
. "$(dirname "${BASH_SOURCE[0]}")/lib_old_names.sh"

# The profile comes from the version and from nothing else: an rc or a release
# built with the light profile would be collaudata with performance it does not
# have on the PX30.
profilo_cargo() {
    case "$1" in
        *-dev.*) echo "dev-image" ;;
        *)       echo "release" ;;
    esac
}

# Everything the binaries depend on, cheaply: the tree hash of sws-runtime at
# HEAD (sources, Cargo.toml, Cargo.lock, vendored code, .cargo/config.toml), the
# builder's Containerfile (toolchain, sysroot), and — on a dirty tree, which is
# allowed without --push — the uncommitted changes and untracked files under
# sws-runtime. The version is not in it: since part 1 it is read at start-up
# (HMI_VERSION), so a new -dev.N or -rc.N with the same Rust reuses the binaries.
impronta_rust() {
    local gamba="$1" profilo="$2" builder="$3"
    {
        echo "$gamba $profilo"
        git -C "$REPO" rev-parse HEAD:runtime
        sha256sum < "$builder"
        git -C "$REPO" diff HEAD -- runtime
        git -C "$REPO" ls-files -o --exclude-standard -- runtime \
            | while read -r f; do echo "$f"; sha256sum < "$REPO/$f"; done
    } | sha256sum | cut -c1-16
}

rust_aggiornato() { [ -f "$1" ] && [ "$(cat "$1")" = "$2" ]; }
segna_rust()      { printf '%s\n' "$2" > "$1"; }

# A push publishes an image others install: it must come from the right branch
# and from a commit that carries the version's tag (the tag is what makes the
# image traceable, and check_release_coerente.sh wants it on origin).
#   -dev        from main;
#   -rc, final  from release/X.Y, X.Y being the version's.
# HMI_BUILD_FUORI_RAMO=1 lets a build go from another branch — the first dev of
# a branch not merged yet, to be collaudata before the squash — and says so.
controlla_pubblicazione() {
    local v="$1" ramo atteso
    ramo="$(git -C "$REPO" rev-parse --abbrev-ref HEAD)"
    case "$v" in
        *-dev.*) atteso="main" ;;
        *)       atteso="release/$(echo "$v" | cut -d. -f1,2)" ;;
    esac
    if [ "$ramo" != "$atteso" ]; then
        if [ "${HMI_BUILD_FUORI_RAMO:-0}" = "1" ]; then
            echo "    avviso: $v si pubblica da $ramo, non da $atteso (HMI_BUILD_FUORI_RAMO=1)" >&2
        else
            echo "ERRORE: $v si pubblica da $atteso, e questo è $ramo." >&2
            echo "        (una dev da un ramo da collaudare prima dello squash: HMI_BUILD_FUORI_RAMO=1)" >&2
            return 1
        fi
    fi
    if ! git -C "$REPO" tag --points-at HEAD | grep -qx "$v"; then
        echo "ERRORE: HEAD non porta il tag $v: git tag $v, poi la build (HOWTO §19)." >&2
        return 1
    fi
}

# The moving tags of a channel must point at the newest version it admits, or a
# panel reads «newer version available» and its update pulls an older image.
# The registry decides (scripts/registro.py): an rc of 2.26 built after a dev of
# 2.27 moves rc-<arch> but not dev-<arch>. A registry that does not answer moves
# nothing, rather than moving blindly.
tag_mobili() {
    local v="$1" arch="$2" canali=() c tags
    case "$v" in
        *-dev.*) canali=(dev) ;;
        *-rc.*)  canali=(rc dev) ;;
        *)       canali=(stabile rc dev) ;;
    esac
    tags="$(python3 "$REPO/scripts/registro.py" tags)" || { echo "    avviso: registry illeggibile, nessun tag mobile spostato" >&2; return 0; }
    for c in "${canali[@]}"; do
        if python3 -c "
import sys; sys.path.insert(0, '$REPO/scripts'); import registro as r
sys.exit(0 if r.piu_nuova('$v', '$arch', '$c', sys.stdin.read().split()) else 1)" <<<"$tags"; then
            case "$c" in
                stabile) echo "latest-$arch" ;;
                *)       echo "$c-$arch" ;;
            esac
        else
            echo "    $c-$arch resta dov'è: nel registry c'è una versione più nuova di $v" >&2
        fi
    done
}

# The SWS base image of an architecture (arm64 or amd64), pinned by digest in
# deploy/container/BASE (plan docs/archive/2026-11-27-immagine-base-del-sistema.md).
# Prints the full reference. Without a line with a digest for that
# architecture it says so and returns 1: the build must stop, because a base
# that changes by itself is the defect that the base image removes.
base_ref() {
    local arch="$1" file="$REPO/deploy/container/BASE" ref
    ref=$(awk -v a="$arch" '$1 == a { print $2 }' "$file" 2>/dev/null)
    case "$ref" in
        *@sha256:????????????????????????????????????????????????????????????????) echo "$ref" ;;
        *) echo "ERROR: $file has no base with a digest for $arch (line «$arch <image>@sha256:…»)" >&2
           return 1 ;;
    esac
}

# The aarch64 builder's first stage (the arm64 sysroot) had no name: the final
# builder copies from it without descending from it, so it stayed «dangling» and
# `podman image prune` removed it — the next build redid 19 minutes of apt
# (seen again on 22-11-2026, rc.26). Building that stage with a name keeps it.
nomina_stadio_sysroot() {
    local containerfile="$1" nome="$2" piattaforma="$3"
    podman build --platform "$piattaforma" --network host --target sysroot -t "$nome" \
        -f "$containerfile" "$(dirname "$containerfile")"
}

# Run the legs of a build (22-11-2026). Each leg is a name and a command; each
# writes its own log, tmp/build-<version>-<leg>.log. A leg that fails does not
# stop the others — their work is still good, and the next run reuses it — but
# the function returns 1, and the caller moves nothing more.
#
# One leg at a time since 06-12-2026 (plan
# docs/archive/2026-12-06-build-una-gamba-alla-volta.md). Two legs side by side
# compile hmi_web at the same time, about 5 GB of rustc each: on a development
# machine (22 GB, 4 cores, the desktop open) the RAM ran out twice, on 30-11 (dev.13)
# and on 06-12 (dev.31, the OOM killer stopped VS Code). With 4 cores the legs
# side by side save little time. HMI_BUILD_PARALLELO=1 (--parallelo) runs them
# side by side, as before.
esegui_gambe() {
    local versione="$1"; shift
    local nomi=() pid=() inizio=() comandi=() log n i esito=0 fine rc
    mkdir -p "$REPO/tmp"
    while [ $# -ge 2 ]; do
        nomi+=("$1"); comandi+=("$2"); shift 2
    done
    for i in "${!nomi[@]}"; do
        n="${nomi[$i]}"; log="$REPO/tmp/build-$versione-$n.log"
        echo "==> $n: ${comandi[$i]}"
        echo "    log: tmp/build-$versione-$n.log"
        inizio+=("$(date +%s)")
        ( cd "$REPO" && eval "${comandi[$i]}" ) > "$log" 2>&1 &
        pid+=("$!")
        if [ "${HMI_BUILD_PARALLELO:-0}" != "1" ]; then
            rc=0; wait "${pid[$i]}" || rc=$?
            riepilogo_gamba "$versione" "$n" "${inizio[$i]}" "$rc" || esito=1
        fi
    done
    if [ "${HMI_BUILD_PARALLELO:-0}" = "1" ]; then
        for i in "${!pid[@]}"; do
            rc=0; wait "${pid[$i]}" || rc=$?
            riepilogo_gamba "$versione" "${nomi[$i]}" "${inizio[$i]}" "$rc" || esito=1
        done
    fi
    return "$esito"
}

# One line for a finished leg; returns 1 when it failed. A rustc stopped by the
# memory limit (podman_memoria) leaves «SIGKILL» in the log: then the line says
# so, with the variable that raises the limit.
riepilogo_gamba() {
    local versione="$1" n="$2" t0="$3" rc="$4" r="ok" fine log
    log="$REPO/tmp/build-$versione-$n.log"
    fine="$(date +%s)"
    [ "$rc" -eq 0 ] || r="FALLITA"
    printf '    %-8s %-8s %3d min %02d s   (tmp/build-%s-%s.log)\n' "$n" "$r" \
        $(( (fine - t0) / 60 )) $(( (fine - t0) % 60 )) "$versione" "$n"
    if [ "$rc" -ne 0 ] && grep -q "SIGKILL" "$log" 2>/dev/null; then
        echo "             memoria finita nel container (limite ${HMI_BUILD_MEMORIA:-10g}): HMI_BUILD_MEMORIA=14g per alzarlo"
    fi
    [ "$rc" -eq 0 ]
}

# The memory limit of a build container (06-12-2026, same plan): when the RAM
# runs out, the build stops with an error, not the desktop of the machine. The
# arguments for `podman run`, one per line; nothing with HMI_BUILD_MEMORIA=0.
# Swap is in the limit (--memory-swap equal to --memory): a build that swaps
# is a build that stops the machine for minutes.
# Usage:  mapfile -t MEMORIA < <(podman_memoria)
#         podman run ${MEMORIA[@]+"${MEMORIA[@]}"} ...
podman_memoria() {
    local m="${HMI_BUILD_MEMORIA:-10g}"
    [ "$m" = "0" ] && return 0
    printf '%s\n' --memory "$m" --memory-swap "$m"
}
