#!/bin/bash
set -euo pipefail
A=$PWD/cx-rv3-facts1.artifacts
M=$RUNDIR/big/pass-mir
export TMPDIR=$RUNDIR/tmp RUSTUP_TOOLCHAIN=nightly-2026-05-01
mkdir -p "$M"
rustc --version --verbose
for f in "$A"/review51/{a14,a15,a26,a33,a42}_*.rs "$A"/pass-extra/*.rs \
    rustviz-plugin/tests/{aggregate_iterator_controls_agg7,loop_var_name_reuse,for_iter_chain_borrow_end,edition2024/let_chain_use_before_end_1424}.rs \
    "$RUNDIR"/dirs/task/ref/combos/programs/{enum_nested_match_or_pat_move,fsm_two_phase_vec_push_enum}.rs; do
    rustc --edition 2024 --crate-type lib --emit mir --out-dir "$M" -Awarnings \
        -Zdump-mir-dir="$M" '-Zdump-mir=renumber|ElaborateDrops' -Zdump-mir-exclude-pass-number \
        -Zmir-include-spans=yes "$f"
    echo "accepted ${f##*/}"
done
