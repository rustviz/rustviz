from svg_replays import run

pair = "combos/generic_mem_swap_vs_destr_assign_swap"
scrutinee = "combos/match_scrutinee_temp_drops_on_arm_panic"
array = "temporary_let_else_update_matched_field"
run([
    (pair, 8, 7, 0, [("first field", "second field"), ("swap_owned", "swap"), "column", "hidden"]),
    (pair, 8, 9, 1, [("second field", "first field"), "lane", "destination", "source", "row"]),
    (scrutinee, 9, 2, 0, [("make", "other"), "role", "column"]),
    (scrutinee, 9, 2, 1, [("second field", "first field"), "hidden", "source"]),
    (scrutinee, 9, 3, 2, [("can’t use", "can use"), "role", "column"]),
    ("combos/split_mut_method_returns_disjoint_refs_from_one_self", 8, 15, 1,
     [("split_mut", "split"), ("first field", "second field")]),
    ("rv3_temporary_places", 10, 5, 2, [("second field", "first field"), "hidden", "lane"]),
    ("code_panel_colours_1189_1190", 9, 79, 0, [("element 0", "element 1"), "row"]),
    ("p4_result_loans", 7, 32, 1, [("two", "other"), "destination", "hidden"]),
    ("aggregate_reborrow_1657", 11, 16, 1, [("unwrap", "expect"), "row"]),
    ("temporary_field_moved_out", 13, 1, 2, [("make_q", "make_p"), "hidden"]),
    ("temporary_field_moved_out", 13, 15, 0, [("field name", "field tag"), "lane"]),
    (array, 28, 159, 1, [("element 1", "element 2"), "destination"]),
    (array, 28, 44, 0, [("matching Ok", "matching Err"), "row"]),
    (array, 28, 44, 1, [("matching Ok", "matching Err")]),
    (array, 28, 44, 2, [("matching Ok", "matching Err"), "column"]),
])
