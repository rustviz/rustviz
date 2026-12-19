#!/bin/bash
set -euo pipefail
A=$PWD/cx-rv3-facts1.artifacts
B=$RUNDIR/big/loop-mir
export TMPDIR="$RUNDIR/tmp" RUSTUP_TOOLCHAIN=nightly-2026-05-01
mkdir -p "$B"
rustc --version --verbose
for p in "$A"/loops-extra/*.rs rustviz-plugin/tests/{for_head_moved_1129_1164,approx_loop_nested_853,alias_d_other,d2_projected_drop_outcomes,rv3_review_copy_try,rv3_review_value_results,shapes/cr_p28_assert_leg}.rs "$RUNDIR"/dirs/task/ref/combos/programs/break_outer_labeled_loop_drops_two_nested_scopes.rs;do
    rustc --edition 2024 --crate-type lib --emit metadata --out-dir "$B" -Awarnings \
      -Zdump-mir-dir="$B" -Zdump-mir=renumber -Zdump-mir-exclude-pass-number -Zmir-include-spans=yes "$p"
    echo "accepted ${p##*/}"
done
