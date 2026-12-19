#!/bin/bash
set -eu
A=$PWD/cx-rv3-facts1.artifacts
B=$RUNDIR/big
export TMPDIR=$RUNDIR/tmp RUSTUP_TOOLCHAIN=nightly-2026-05-01
dir=$B/phase65-mir
mkdir -p "$dir"
rustc -vV >"$dir/compiler"
: >"$dir/sources"
for f in rustviz-plugin/tests/{book/m_04_loop_break_string,rv3_closure_return_join,p4_indexed_review,borrow_elem_vec_of_refs_894,struct_literal_moves_1143,rv3_issues/1773_fn_starts_on_previous_fn_end,ref_cast_borrow_1175,shapes/v13b_f01_dyn_box_largest,dyn_unsize_ref_var_947,shapes/cr_n17b_slice_letelse,aggregate_iterator_controls_agg7}.rs "$B/generated/seed97001_000362.rs" rustviz-plugin/tests/advanced_deref2.rs rustviz-plugin/tests/aggregate_hold_end_1941.rs rustviz-plugin/tests/bk1_book_pass.rs rustviz-plugin/tests/alias_d_capture.rs rustviz-plugin/tests/alias_d_tie.rs rustviz-plugin/tests/arrow_tracks_1300.rs rustviz-plugin/tests/arm_one_line_borrow_return_710.rs rustviz-plugin/tests/cell_through_ref_1149.rs rustviz-plugin/tests/closure_in_one_line_arm_1420.rs rustviz-plugin/tests/borrow_end_nll_loop.rs rustviz-plugin/tests/call_in_iter_loop.rs rustviz-plugin/tests/match_guard_let_chain.rs rustviz-plugin/tests/vfix5_chain_operand_conditions.rs rustviz-plugin/tests/book/c8_09_string_add.rs rustviz-plugin/tests/book/c8_12_hashmap_insert_get.rs rustviz-plugin/tests/book/c10_05_impl_trait_param.rs rustviz-plugin/tests/book/c8_08_string_push_char.rs rustviz-plugin/tests/book/c13_10_iter_next.rs rustviz-plugin/tests/book/c8_01_vec_new_push.rs rustviz-plugin/tests/book/m_05_while_let_pop.rs rustviz-plugin/tests/field_compound_assign_through_ref.rs rustviz-plugin/tests/book/c6_05_match_on_ref.rs rustviz-plugin/tests/iflet_one_line_ref_binding.rs rustviz-plugin/tests/match_arm_macro_ref_binding.rs rustviz-plugin/tests/assign_branch_keeps_ref_1430.rs rustviz-plugin/tests/nrfix2_twophase_repoint.rs rustviz-plugin/tests/for_iterator_drop.rs rustviz-plugin/tests/rv3_issues/1704_fnonce_field_and_arg_reassign.rs rustviz-plugin/tests/{crfix2_repeat_array_slot,geometry_1907/rv3_1907_1127_25_arrow_along_leg}.rs "$RUNDIR/dirs/task/ref/combos/programs/closure_captures_ref_to_extended_temporary.rs";do
    sha256sum "$f" >>"$dir/sources"
    rustc --edition 2024 --crate-type lib -Awarnings -Zmir-include-spans=yes --emit=mir -Zdump-mir-dir="$dir" -Zdump-mir=nll -Zdump-mir-exclude-pass-number --out-dir "$dir" "$f"
done
wc -l "$dir/sources"
tar --exclude='*.dot' -C "$dir" -czf "$B/phase65-mir.tar.gz" .
