#!/bin/bash
set -euo pipefail
A="$PWD/cx-rv3-facts1.artifacts"
B="$RUNDIR/big"
export JOBS=${JOBS:-4} TMPDIR=$RUNDIR/tmp RUSTUP_TOOLCHAIN=nightly-2026-05-01 RV3_CONTRACT=1 INVENTORY=1 MAP=1
export PINNED="$B/$1-bin"
key=$1
shift
mkdir "$PINNED"
mkdir "$PINNED/bin"
for tag in "$@"; do
    cp "$RUNDIR/$tag-root/bin/"{cargo-rv-plugin,rv-plugin-driver} "$PINNED/bin/"
    sha256sum "$PINNED/bin/"*
    python3 "$A/render.py" "$key-$tag" tuple_field_write.rs try_moves_operand.rs c6_04_match_moves
    GENERATED="$B/examples" python3 "$A/render.py" "$key-$tag" variant_arms n5_exits n1_lane b08
done
