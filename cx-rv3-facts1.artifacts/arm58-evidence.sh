#!/bin/bash
set -euo pipefail
M=$RUNDIR/big/arm58-mir
export TMPDIR=$RUNDIR/tmp RUSTUP_TOOLCHAIN=nightly-2026-05-01
mkdir -p "$M"
rustc -Vv
for f in rustviz-plugin/tests/{book/c6_08_let_else,issue_1909_sibling_move,exit_continue_in_match,let_else_exit_drops_906,diverging_call_arm,exit_arm_local_return,break_field_out_1280,exit_loop_body_all_exit,else_if_chain_diverges,exit_maybe_moved_1194,exit_return_borrowed_value,if_else_both_return,scope_drop_edges,vfix2_loop_cursor_insert,if_let_scrutinee_move,holder_scrutinee_1447,scrutinee_literal_temps_954,rv3_1957_shared_payload_swap,rtfix1_rt06_match_or_pattern_move_and_ref,rv3_closure_review,iflet_call_value_borrow_row_1548}.rs "$RUNDIR/big/examples/r2_f2.rs"; do
    rustc --edition 2024 --crate-type lib --emit mir --out-dir "$M" -Awarnings \
        -Zdump-mir-dir="$M" '-Zdump-mir=renumber|ElaborateDrops' -Zdump-mir-exclude-pass-number \
        -Zmir-include-spans=yes "$f"
    echo "accepted $f"
done
tar -C "$M" -czf "$PWD/cx-rv3-facts1.artifacts/arm58-mir.tar.gz" .
