from svg_replays import run

run([
    ("aggregate_alias_1657", 5, 1, 0, [("immutable", "mutable"), "column", "role", "hidden", "lane", "row"]),
    ("aggregate_alias_1657", 13, 6, 0, [("*a", "a")]),
    ("issue_1909_review_exits", 5, 4, 0, [("tests true", "tests false")]),
    ("adapter_loops_on_mut_1066", 14, 72, 0, [("requires mut on p", "requires mut on q")]),
    ("combos/custom_drop_forbids_destr_assign_struct_unpack", 9, 3, 0, [("p.a", "p.b")]),
    ("rv3_issues/1662_cond_tuple_element_lenders", 3, 22, 0, [("flag is true", "flag is false")]),
    ("fubatch2_guard_copies_ref_1068", 3, 43, 0, [("Some arm", "None arm")]),
    ("edition2024/chain_stores_borrow_1769", 5, 20, 0, [("Some arm", "None arm")]),
    ("field_arms_lenders_assign_1402", 15, 12, 0, [("c is true", "c is false"), ("*t", "t")]),
])
