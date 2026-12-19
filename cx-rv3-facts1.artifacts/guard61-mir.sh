#!/bin/bash
set -euo pipefail
export TMPDIR=$RUNDIR/tmp RUSTUP_TOOLCHAIN=nightly-2026-05-01
B="$RUNDIR/big"
out="$B/guard61-mir"
mkdir -p "$out"
rustc -Vv >"$out/toolchain"
for file in rustviz-plugin/tests/{shadow_match_arm,match_guard_borrow,box_payload_whole_move_898,match_guard_let_chain,vfix5_chain_operand_conditions,match_guard_lends_mut_248,p4_arm_identity,p4_arm_review,rv3_call_holder_review}.rs "$RUNDIR/dirs/task/ref/combos/programs"/{list_continue_after_reinit,closure_inside_match_guard_borrows_pattern_binding,btree_prune_one_child_drop_flag,guard_on_or_pattern_runs_per_alt,enum_guard_before_range_arm,option_box_or_pat_with_guard_on_pair}.rs "$B/examples/variant_arms.rs" "$B/generated/seed97001_000701.rs";do
    rustc --crate-type lib --edition 2024 --emit mir -Awarnings --out-dir "$out" \
        -Zdump-mir-dir="$out" '-Zdump-mir=renumber|nll' -Zdump-mir-exclude-pass-number \
        -Zmir-include-spans=yes "$file"
done
tar -C "$out" -czf "$B/guard61-mir.tar.gz" --exclude='*.dot' .
