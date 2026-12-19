#!/bin/bash
# CPU work counters on a prefix of shapes/cr_p27_big. Unmodified gate still
# covers the full input. Use the same fresh scratch workspace as phase60.sh.
set -euo pipefail
export RUNDIR="$1"
A=$PWD/cx-rv3-facts1.artifacts
B=$RUNDIR/big
export TMPDIR=$RUNDIR/tmp CARGO_NET_OFFLINE=true RUSTUP_TOOLCHAIN=nightly-2026-05-01
export PYTHONDONTWRITEBYTECODE=1
mkdir -p "$B" "$TMPDIR"
export LD_LIBRARY_PATH="$(rustc --print sysroot)/lib:$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/lib:${LD_LIBRARY_PATH:-}"
gzip -cd "$A/perf60/cp60.patch.gz" >"$B/pc60.patch"
export PERF60_INPUT="$B/mini60.rs"
sed -n '1,16p;185,186p' rustviz-plugin/tests/shapes/cr_p27_big.rs >"$PERF60_INPUT"
for cp in 16 60;do
    tag=p${cp}ct
    patch="-"
    if [[ $cp == 60 ]];then patch=$B/pc60.patch;fi
    python3 "$A/phase60.py" "$tag" "$patch"
    python3 "$A/counts60.py" "$B/$tag-src"
    (cd "$B/$tag-src";touch rustviz-plugin/src/lib.rs;bash "$A/devbuild.sh" "$tag-root")
    grep -F 'Compiling rustviz-plugin' "$B/$tag-root.build"
    python3 "$A/raw60.py" "pins60-$cp" "$tag/default" "$tag/v2" | tee "$B/pins60-$cp.log"
    for mode in default v2;do
        log="$B/pins60-$cp-$mode.check"
        rc=0
        python3 "$A/pins60.py" "$B/pins60-$cp/$tag-$mode" >"$log" 2>&1 || rc=$?
        cat "$log"
        if [[ $cp == 16 ]];then
            [[ $rc = 1 ]] && grep -Fq 'AssertionError: repeated row' "$log" || exit 2
        else
            test "$rc" = 0
        fi
    done
done
# Exercise partial moves, return edges and loop backedges with both
# dataflow differentials active. Assertions are in the disposable driver.
for name in n2_note_lanes loop_var_name_reuse box_payload_whole_move_898 rtfix1_rt33_early_return_inside_loop_partial_move partial_move_if_branches;do
    export PERF60_INPUT="$PWD/rustviz-plugin/tests/$name.rs"
    python3 "$A/raw60.py" "pins60-$name" p60ct/v2
    echo "$name $(tail -1 "$B/pins60-$name/p60ct-v2/phases")"
done
