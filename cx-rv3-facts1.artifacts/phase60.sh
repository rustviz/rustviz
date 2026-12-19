#!/bin/bash
# Historical timing experiment on Linux. Run at the checkout root.
# Use a fresh scratch directory. Probes go ONLY into disposable sources.
set -euo pipefail
export RUNDIR="$1"
[[ $RUNDIR = /* && ! -e $RUNDIR ]]
A=$PWD/cx-rv3-facts1.artifacts
B=$RUNDIR/big
export TMPDIR=$RUNDIR/tmp CARGO_NET_OFFLINE=true RUSTUP_TOOLCHAIN=nightly-2026-05-01
export PYTHONDONTWRITEBYTECODE=1
mkdir -p "$B" "$TMPDIR"
export LD_LIBRARY_PATH="$(rustc --print sysroot)/lib:$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/lib:${LD_LIBRARY_PATH:-}"
for cp in 45 59 60;do
    tag="p$cp"
    gzip -dc "$A/perf60/cp$cp.patch.gz" >"$B/$tag.patch"
    python3 "$A/phase60.py" "$tag" "$B/$tag.patch"
    (cd "$B/$tag-src";bash "$A/install.sh" "$tag")
    grep -F 'Compiling rustviz-plugin' "$B/$tag-install"
done
python3 "$A/raw60.py" timings p45/default p59/default p60/default p60/v2 p59/v2 p45/v2 |tee "$B/timings.log"
python3 "$A/timing60.py" timings
