from svg_replays import run

arms = "closure_capture_arm_tail_1523"
one = "closure_in_one_line_arm_1420"
run([
    (arms, 4, 3, 0, [("captured s", "captured t"), ("push", "clear"), "no-lane", "column"]),
    (arms, 6, 4, 0, [("Inside the closure", "Outside the closure"), "no-lane", "hidden"]),
    (one, 10, 4, 0, [("captured v", "captured s"), "role", "column"]),
    (one, 10, 11, 0, [("captured s", "captured v"), "row", "lane"]),
    ("closure_disjoint_field_capture", 7, 4, 0, [("p.name", "p.nick"), "role", "column", "row"]),
    ("closure_tuple_element_capture", 4, 7, 0, [("t.0", "t.1"), "hidden", "lane"]),
    ("combos/ed2024_two_closures_mut_borrow_disjoint_fields", 7, 0, 0,
     [("p.a", "p.b"), ("until the call returns", "after the call returns", "until return", "after return"), "row"]),
    ("rv3_issues/1758_closure_two_field_captures", 7, 6, 0, [("p.b", "p.a"), "hidden", "column"]),
    ("rv3_part_loan_titles", 22, 13, 0, [("s.x", "s.r"), "role", "lane"]),
])
