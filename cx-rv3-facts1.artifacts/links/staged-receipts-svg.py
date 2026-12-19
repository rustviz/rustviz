from svg_replays import run

nested = "rv3_issues/1739_repoint_both_nested_arms_mut"
shared = ("an immutable reference", "a mutable reference")
mutable = ("a mutable reference", "an immutable reference")
wrong = ("now holds", "might hold", "gets", "might get")
run([
    # A generic final dot must not rescue a damaged call-result arrow.
    ("known_bugs/1625_repoint_live_reborrow", 5, 21, 0, [("cursor", "other"), "hidden"]),
    ("assign_arm_ref_binding_1327", 3, 89, 0, [shared, wrong, "role"]),
    ("assign_branch_mut_ref_arms_1393", 3, 42, 0, [mutable, "row"]),
    ("basic_match", 9, 5, 0, [("Banana", "Apple"), "no-lane"]),
    ("basic_match3", 17, 9, 0, [("Guava", "Bean"), ("Fruit", "Berry"), "role"]),
    ("basic_match4", 17, 20, 0, [("x now", "y now", "x holds", "y holds"), "lane"]),
    ("borrow_end_nll", 10, 25, 0, [("m1 now", "m2 now", "m1 gets", "m2 gets"), "hidden"]),
    ("coerced_reborrow_end_1369", 8, 14, 0, [shared, "column"]),
    ("combos/borrow_of_conditionally_initialized_var", 3, 29, 0, [("true", "false"), "no-lane"]),
    ("combos/destr_assign_unpacks_ref_field_from_struct_in_loop", 6, 115, 0, [("i == 0", "i == 1"), "row"]),
    ("cursor_loop_match_2023", 6, 35, 0, [("Some", "None"), "no-lane"]),
    ("p4_reference_segments", 38, 25, 0, [("else branch", "then branch"), ("Option", "Result"), "column"]),
    ("ref_swap_keeps_borrow", 3, 38, 0, [shared, "hidden"]),
    ("reference_loan_holders_1862", 6, 25, 0, [wrong, "no-lane"]),
    ("reslice_in_place_1123", 6, 8, 0, [mutable, "row"]),
    ("rv3_issues/1572_oneline_else_end_order", 3, 19, 0, [("else branch", "then branch"), "lane"]),
    (nested, 3, 33, 0, [("true", "false"), "no-lane"]),
    (nested, 3, 44, 0, [("false", "true"), "role"]),
    ("rv3_issues/1784_try_before_loop_assign", 3, 41, 0, [("Option", "String"), "hidden"]),
    ("self_assign_mut_ref_1556", 6, 8, 0, [mutable, "column"]),
    ("shared_ref_line_from_literal_1150", 8, 57, 0, [shared, "lane"]),
    ("while_let_binding_kinds", 6, 37, 0, [("each pass", "the last pass"), "hidden"]),
])
