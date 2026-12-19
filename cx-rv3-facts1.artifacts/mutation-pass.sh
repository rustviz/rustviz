#!/bin/bash
set -euo pipefail
A=$PWD/cx-rv3-facts1.artifacts
B=$RUNDIR/big
export TMPDIR=$RUNDIR/tmp CARGO_NET_OFFLINE=true RUSTUP_TOOLCHAIN=nightly-2026-05-01
dir=$B/$1
target=${MUTANT_BUILD:-$RUNDIR/guards-build}
CARGO_TARGET_DIR="$target" python3 scripts/rv3_attachment_mutants.py "$dir" >"$dir-build" 2>&1 || { tail -36 "$dir-build";exit 1; }
ln -s "$target/debug" "$dir/bin"
python3 "$A/attachment-mutants.py" "$dir" > "$dir-cases" 2>&1 || { tail -12 "$dir-cases";exit 1; }
test "$(grep -c ' killed ' "$dir-cases")" -eq 24
cat "$dir-cases"
