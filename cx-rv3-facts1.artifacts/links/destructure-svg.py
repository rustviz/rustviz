from svg_replays import run

swap = "combos/destr_assign_swap_no_drop_vs_overwrite_drops"
run([
    (swap, 8, 3, 0, [("until this assignment", "until another assignment"),
                     ("into a temporary", "into a field"), "hidden", "role", "row", "column"]),
    (swap, 8, 3, 2, [("value moved from b", "value moved from c"), "hidden", "row", "lane", "column"]),
    ("edition2024/assignment_review_p4", 9, 7, 2, [("second reassignment", "third reassignment")]),
    ("combos/destr_assign_into_moved_struct_fields", 6, 3, 0, [("p.a", "p.b"), ("String::from", "String::new")]),
    ("destructure_assign_literal_temp_1387", 7, 0, 1, [("result of make", "result of take")]),
    ("destructuring_assign_branches_1253", 3, 26, 5, [("else branch", "then branch")]),
    ("destructuring_assign_loop_1253", 3, 19, 3, [("c is false", "c is true"), "hidden"]),
    ("destructuring_assign_loop_1253", 3, 19, 0, ["lane", "row"]),
    ("destructuring_assign_block_1253", 6, 38, 5, [("d is true", "d is false")]),
])
