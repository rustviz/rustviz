set -eu
build=$1
shift
: "${RUNDIR:?}"
A="$PWD/cx-rv3-facts1.artifacts"
B="$RUNDIR/big"
export INVENTORY=1 RV3_CONTRACT=1 MAP=1 PINNED="$RUNDIR/$build" JOBS=${JOBS:-5}
export TMPDIR="$RUNDIR/tmp" RUSTUP_TOOLCHAIN=nightly-2026-05-01
python3 "$A/render.py" "$build" "$@" >"$B/$build.run"
! grep ' fail ' "$B/$build.run"
