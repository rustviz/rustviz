from svg_replays import run

save = "known_bugs/1689_kept_field_loans"
shapes = "shapes/cxrt1_"
run([
    (save, 17, 8, 0, [("argument 1", "argument 2"), ("element 0", "element 1"), "row", "lane", "column", "hidden", "role"]),
    (save, 17, 10, 0, [("Argument 2", "Argument 3", "argument 2", "argument 3")], 358, 646),
    (save, 17, 10, 0, ["role", "column"]),
    ("known_bugs/1732_stored_loan_kinds", 17, 12, 0, [("Argument 2", "Argument 1", "argument 2", "argument 1")], 194, 361),
    ("downgraded_ref_into_holder_1570", 7, 15, (0, [169]), [("Argument 2", "Argument 3", "argument 2", "argument 3")], 169),
    ("downgraded_ref_into_holder_1570", 7, 15, 0, ["row", "hidden", "lane"]),
    (shapes + "p21_scan_state", 3, 12, 0, [("argument 1", "argument 2"), "row", "role", "hidden"]),
    (shapes + "p23_vec_splice", 3, 29, 0, [("argument 2", "argument 3"), "lane"]),
    (shapes + "p25_btree_split_append", 4, 10, 0, [("argument 2", "argument 3"), "role", "row", "hidden"]),
    (shapes + "p25_btree_split_append", 4, 20, 0, [("argument 2", "argument 1"), "lane"]),
    # The separate receipt still establishes the outer Index after
    # changing a field ordinal. Test that edit on the inner move too.
    ("combos/fsm_two_phase_vec_push_enum", 10, 14, 0, [("receives Index(…)", "receives Index(…) as argument 2"),
                                                      ("Index(…)", "Other(…)"), "lane", "role", "hidden"]),
    ("combos/fsm_two_phase_vec_push_enum", 10, 16, 1, [("second field", "first field")]),
])
