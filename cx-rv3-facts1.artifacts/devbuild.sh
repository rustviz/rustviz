#!/bin/bash
set -euo pipefail
d=$1
CARGO_PROFILE_DEV_DEBUG=0 cargo build --locked -p rustviz-plugin -j6 --target-dir "$RUNDIR/dev" >"$RUNDIR/big/$d.build" 2>&1 || { tail -70 "$RUNDIR/big/$d.build";exit 1; }
mkdir -p "$RUNDIR/$d/bin"
cp "$RUNDIR/dev/debug/"{cargo-rv-plugin,rv-plugin-driver} "$RUNDIR/$d/bin"
tail -2 "$RUNDIR/big/$d.build"
