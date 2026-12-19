"""The lender dot must expose the end of both borrows in both styles."""
from svg_replays import run

fork = "edition2024/fork_edge_places_1884"
both = ("and its immutable reborrow", "and a different loan")
effect = ("reborrow end ", "reborrow continue ")
other = ("borrow of ", "borrow of another ")
start = ("starts here", "continues", "borrowed (immutable)", "moved")
run([
    ("field_reborrow_param_1538", 6, 61, 0, [both, effect, other, ("println!", "eprintln!"), "row", "lane", "column", "role", "hidden"]),
    ("reborrow_explicit_deref_into_call_1332", 14, 59, 0, [("r.name", "r.other"), both, effect, "row", "hidden"]),
    ("two_field_borrow_through_ref_1080", 14, 42, 0, [("self.items", "self.other"), both, "row", "column"]),
    ("combos/reborrow_chain_through_nested_box_deref", 3, 32, 0, [("**bb", "*bb"), effect, "row", "role", "column"]),
    ("combos/reborrow_two_phase_disjoint_vec_push", 7, 25, 0, [("push_str", "push"), both, "row", "column"]),
    ("combos/reborrow_in_one_branch_restores_mut_after", 3, 20, 0, [("true", "false"), other, "lane", "no-lane", "row"]),
    (fork, 9, 42, 0, [("choose", "other"), ("true", "false"), both, "lane", "no-lane", "hidden"]),
    (fork, 9, 52, 0, [("else", "then"), effect, "lane", "no-lane", "row"]),
    ("same_dot_reborrow_1888", 6, 92, 0, [("else", "then"), both, effect, "lane", "no-lane"]),
    ("reference_loan_holders_1862", 8, 29, 0, [("read", "other"), effect, other, "row", "column", "role"]),
    ("crfix2_rawptr_len", 3, 5, 0, [start, ("*p", "p"), both, effect, "row", "column", "hidden"]),
    ("shapes/cr_p13_unsafe", 3, 13, 1, [start, ("len", "get"), effect, "row", "lane", "role"]),
])
