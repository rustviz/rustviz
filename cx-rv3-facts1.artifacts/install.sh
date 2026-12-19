#!/bin/bash
set -euo pipefail
export TMPDIR=$RUNDIR/tmp CARGO_NET_OFFLINE=true RUSTUP_TOOLCHAIN=nightly-2026-05-01
id=$1
B=$RUNDIR/big
cargo install --locked --path rustviz-plugin --root "$RUNDIR/$id-root" --target-dir "$RUNDIR/release-target" -j6 --force >"$B/$id-install" 2>&1 || { tail -60 "$B/$id-install"; exit 1; }
tail -6 "$B/$id-install"
