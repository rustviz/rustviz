#!/bin/bash
set -eu
export CARGO_NET_OFFLINE=true RUSTUP_TOOLCHAIN=nightly-2026-05-01 TMPDIR="$RUNDIR/tmp"
export LD_LIBRARY_PATH="$(rustc --print sysroot)/lib:${LD_LIBRARY_PATH:-}"
testbin=$1
for n in $(seq 1 "${2:-32}");do
    echo "round $n"
    "$testbin" body_failure_tests:: facts::claims::tests::differential::mutations:: --test-threads=12
done
