#!/bin/bash
set -euo pipefail
export TMPDIR="$RUNDIR/tmp" RUSTUP_TOOLCHAIN=nightly-2026-05-01
B="$RUNDIR/big"
out="$B/phase63-mir"
mkdir -p "$out"
rustc -Vv >"$out/toolchain"
cat > "$out/receiver_option.rs" <<'RS'
fn write(mut o: Option<String>) -> Option<String> {
    o.as_mut()?.push('!');
    o
}
RS
cat > "$out/receiver_option_if.rs" <<'RS'
fn write(mut o: Option<String>, flag: bool) -> Option<String> {
    if flag {
        o.as_mut()?.push('!');
    }
    o
}
RS
for file in "$out"/{receiver_option_if,receiver_option}.rs rustviz-plugin/tests/ref_move_copy_wording.rs "$B/generated"/seed97001_{000023,000986,002140,002474,000359,000483,001034,001113,001163,002840,002842,003041,003266,002984}.rs rustviz-plugin/tests/{tuple_struct_ref_field_1197,closure_call_mutref_var,p4_note_review,rv3_issues/1597_letchain_call_read_order,cursor_nested_option_box_2023,cursor_loop_match_2023,cursor_as_mut_2023,proof_loop_exit,rv3_issues/1747_holder_overwritten_loop,shapes/cr_o18_loop_later,call_arg_before_try_1195,vfix1_closure_two_questions,struct_update_after_return_1530,crfix2_twophase_push_len,crfix2_twophase_index,call_arg_element_copy_1170,known_bugs/1621_two_phase_reborrow,nrfix2_twophase_repoint,nfix1_neon_p11_shadow_mut,shapes/v13_s40_two_phase_hashmap,nfix1_neon_p40_argument_owner,identity_phase,shapes/cr_p04_twophase,rv3_facts_constructs,rv3_issues/1621_two_phase_push_len,shapes/v13_s05_twophase_vec,shapes/v13_s06_twophase_string,aggregate_iterator_controls_agg7,self_assign_mut_ref_1556,dead_loan_note_row_1443,nfix1_neon_p03_callee_name}.rs "$RUNDIR/dirs/task/ref/combos/programs"/{custom_drop_allows_disjoint_borrows_and_two_phase,two_phase_through_mut_ref_param_reborrow,fsm_two_phase_vec_push_enum,temp_stmt_arg_drops_after_two_phase_call,two_phase_vs_explicit_struct_method_conflict,try_op_inside_two_phase_method_arg_cancels_reservation}.rs; do
    rustc --crate-type lib --edition 2024 --emit mir -Awarnings --out-dir "$out" \
        -Zdump-mir-dir="$out" '-Zdump-mir=renumber|nll' -Zdump-mir-exclude-pass-number \
        -Zmir-include-spans=yes "$file"
done
tar -C "$out" -czf "$B/phase63-mir.tar.gz" --exclude='*.dot' .
