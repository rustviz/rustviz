from svg_replays import run

case = "combos/fsm_loop_consume_and_reinit_state"
swap = "rv3_1957_shared_payload_swap"
run([
    (case, 13, 12, 0, [("Middle arm", "Start arm"), ("push_str", "clear"), "row", "column", "lane", "hidden", "role"]),
    (case, 13, 34, 0, [("until the call returns", "after return", "until return", "after return")]),
    ("rtfix1_rt29_shadow_while_borrowed", 3, 84, 0, [("label₃", "label₂"), "column"]),
    ("nfix1_mixed_mut_header", 6, 1, 0, [("else branch", "then branch"), "hidden"]),
    ("edition2024/else_if_ended_borrow_join_1326", 10, 20, 0, [("go is false", "go is true"), ("bump", "pop")]),
    (swap, 4, 48, 0, [("second", "first"), ("swap", "drop"), "role"]),
    (swap, 4, 1, 0, [("first", "second"), ("match Some", "match None"), "row"]),
    ("known_bugs/1581_nested_shared_ends", 4, 13, 0, [("k == 0", "k == 1"), ("replace", "swap"), "hidden"]),
    ("ref_move_copy_wording", 4, 12, 0, [("*r2", "r2"), "column", "row"]),
    ("call_reborrow_kinds", 8, 13, 0, [("*y", "*x"), "lane", "role"]),
    ("rv3_issues/1706_reborrow_stored_in_holder", 8, 1, 0, [("*r", "r"), "hidden"]),
    # Both coincident nodes supply the exact named activation clause.
    ("identity_insert", 3, 0, 1, [("insert", "remove"), ("blocks direct access", "allows direct access", "Direct access blocked", "Direct access allowed"), "role"], 35),
    ("deref_method_result_assign", 4, 31, 0, [("requires mut on map", "requires mut on k"), "row"]),
    ("dead_loan_note_row_1443", 3, 78, 1, [("as_mut", "as_ref"), "no-lane", "column"]),
    ("shapes/cxrt1_p22_iter_by_ref", 3, 11, 1, [("by_ref", "collect"), "hidden"]),
    ("nfix1_neon_p03_callee_name", 5, 2, 0, [("Occupied arm", "Vacant arm"), ("get_mut", "get")]),
])
