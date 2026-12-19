#!/bin/bash
set -euo pipefail
A=$PWD/cx-rv3-facts1.artifacts
B=$RUNDIR/big
M=$B/arm-mir
export TMPDIR=$RUNDIR/tmp RUSTUP_TOOLCHAIN=nightly-2026-05-01
mkdir -p "$M"
rustc --version --verbose
for f in scripts/attachment-tests/routes/{r2_match,r2_early}.rs \
    rustviz-plugin/tests/{rtfix1_rt18_iter_mut_break_keep_ref,join_after_early_exit,collection_drop_holds_exit,match_diverging_arm,return_in_loop_1020,exit_break_continue_drops,geo10_after_loop_partly,let_temp_dropped_at_break,scope_drop_edges,join_unassigned_after_return_919,exit_panic_drops,exit_return_borrowed_value,known_bugs/1626_repoint_return_let_else}.rs \
    "$RUNDIR/dirs/task/ref/combos/programs/nested_match_diverging_inner_inits_outer.rs";do
    rustc --edition 2024 --crate-type lib --emit mir --out-dir "$M" -Awarnings \
        -Zdump-mir-dir="$M" '-Zdump-mir=renumber|ElaborateDrops' -Zdump-mir-exclude-pass-number \
        -Zmir-include-spans=yes "$f"
    echo "accepted ${f##*/}"
done
