"""A changed call token, recipient, qualifier or binding time must break the link."""
from svg_replays import run

both = ["role", "lane", "row", "source", "destination", "hidden"]
run([
    ("rv3_return_provenance", 9, 7, 0, [("identity", "other"), ("reborrow", "move"), *both]),
    ("identity_by_mir_local", 4, 17, 0, [("return value", "argument"), "source"]),
    ("combos/nll_conditional_return_of_borrow_works_via_re_index", 3, 87, 0,
        [("None arm", "Some arm"), ("unwrap", "push"), *both]),
    ("combos/enum_method_downgrade_keeps_mut_borrow", 10, 38, 0, [("Text arm", "Empty arm"), "lane"]),
    ("alias_d_capture", 8, 74, 0, [("h.r", "h.s"), ("longest", "other"), *both]),
    ("known_bugs/1625_repoint_live_reborrow", 5, 21, 0, [("cursor", "other"), *both]),
    ("rv3_1969_review", 12, 44, 0, [("h.1", "h.0"), "destination"]),
    ("edition2024/chain_assigns_call_ref_1068", 4, 47, 0, [("Some arm", "None arm"), "hidden", "lane"]),
    ("borrow_through_chain_1266", 3, 25, 0, [("xw", "rw"), ("unwrap", "pop"), *both]),
    ("branch_call_ref_match", 4, 13, 0, [("L10", "L9"), ("other than 1", "other than 2"), *both]),
    ("combos/ret_ref_extracted_from_struct_borrows_original_lender", 9, 26, 0, [("L17", "L19"), "hidden"]),
    ("known_bugs/1627_closure_captures_review", 10, 6, 0, [("Box::leak", "drop"), "source"]),
])
