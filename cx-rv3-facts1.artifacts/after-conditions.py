"""Same case and same wrong case, for operations conditional on a
match but not inside the selected arm. See condition-controls.tsv.
Keep both suites intact. Abort if the original mutation ever changes.
"""
from pathlib import Path
import re,sys
rows="""branch-ends 66 11 None Some holder_tuple_literal_1459 6 15 0
call-refs 69 9 None Some combos/nll_conditional_return_of_borrow_works_via_re_index 3 87 0
call-refs 74 14 Some None edition2024/chain_assigns_call_ref_1068 4 47 0
caller-edges 0 11 None Some edition2024/rv3_1969_00272 7 348 0
copies 70 12 Some None arm_join_boundaries_1966 12 12 0
copies 72 14 Ok Err edition2024/scrutinee_temp_split_chain_1386 5 6 0
copies 73 15 Split Empty combos/btree_prune_one_child_drop_flag 16 22 0
copies 75 17 None Some arm_binding_value_1327 7 27 0
exits 59 9 None Some branch_destructure_lenders_1405 6 439 1
guards 74 9 Sub Add combos/ast_fold_or_pat_guard_and_unwind_drop 15 10 0
issuance 56 10 Some None fubatch2_guard_copies_ref_1068 3 43 0
issuance 58 11 Some None edition2024/chain_stores_borrow_1769 5 20 0
replacements 56 11 None Some combos/at_bind_ref_in_let_else_keeps_whole_and_field_borrowed 3 12 0
phases 98 14 Some None edition2024/chain_last_use_borrow_end_1279 5 12 0
possible 77 15 None Some rv3_issues/1750_if_arms_mixed_kinds 3 30 0
try 88 10 None Some combos/let_else_with_try_op_inside_else_block 3 7 1
move-calls 50 6 Some None edition2024/chain_move_then_reassign_247 4 4 0
move-calls 57 10 Some None match_guard_move_then_reassign_247 4 7 1
variants 80 20 Tagged Small combos/enum_or_pat_drops_unbound_sibling 16 3 0""".splitlines()

def update(stem,*,source=False):
    group,kind=stem.rsplit("-",1)
    f=Path(__file__).parent/"links"/(stem+".py")
    code=f.read_text().splitlines(keepends=True)
    changed=0
    for row in rows:
        name,control,svg,matches,wrong,*_=row.split()
        n=int(control if kind=="controls" else svg)
        if group!=name or not n:
            continue
        for variant in (matches,wrong):
            code[n-1],count=re.subn('"(?:(?:In the )?)'+variant+' arm"',
                          '"When Rust matches '+variant+'"',code[n-1])
            assert count==1,(f.name,n,variant)
        changed+=1
    assert changed
    result="".join(code)
    return result if source else compile(result,str(f),"exec")

if __name__=="__main__":
    exec(update(sys.argv.pop()),globals())
