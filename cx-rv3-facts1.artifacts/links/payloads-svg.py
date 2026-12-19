from svg_replays import run

temp = "scrutinee_temp_split_1386"
run([
    ("arm_one_line_borrow_return_710", 3, 32, 0, [("immutable reference copied", "mutable reference moved"),
                                                "row", "hidden", "role", "column"]),
    ("arm_one_line_borrow_return_710", 3, 31, 1, [("Some arm", "None arm"), "lane", "row", "hidden"]),
    ("approx_loop_nested_853", 3, 170, 0, [("value moved", "value copied"), "lane"]),
    ("cursor_as_mut_2023", 5, 16, 1, [("as_mut", "as_ref"), "role", "lane"]),
    ("box_deref_call_lender_1505", 15, 57, 0, [("x3", "x2"), "row"]),
    ("combos/let_else_drops_refcell_temp_before_else", 4, 68, 0, [("a copy from", "a reference to")]),
    (temp, 13, 25, 0, [("String in", "String beside"), "column"]),
    (temp, 13, 26, 1, [("make_opt", "make_res"), "role", "row"]),
    (temp, 15, 3, 0, [("Ok arm", "Err arm"), ("Ok payload", "Err payload")]),
    ("let_else_repoint_unused_1579", 3, 20, 1, [("first", "last"), "lane"]),
    ("nfix1_neon_p03_callee_name", 5, 23, 0, [("Vacant payload", "Occupied payload"), "hidden"]),
    ("known_bugs/1642_projected_branch_writes", 5, 95, 1, [("black_box", "black_box2")]),
    ("rv3_issues/1782_iflet_else_same_name_b", 3, 34, 0, [("Some part", "None part"), "column"]),
])
