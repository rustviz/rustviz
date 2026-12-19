from svg_replays import run

run([
    ("block_break_local_1288", 12, 8, 0,
     [("c is true", "c is false"), ("dropped", "retained"), "lane", "row", "hidden", "role", "column"]),
    ("block_break_local_1288", 12, 16, 1, [("c is false", "c is true")]),
    ("combos/break_outer_labeled_loop_drops_two_nested_scopes", 8, 87, 0,
     [("_g_inner", "_g_outer"), "no-lane", "lane"]),
    ("branch_destructure_lenders_1405", 6, 439, 1, [("None arm", "Some arm")]),
    ("combos/try_op_inside_labeled_block_targets_fn_not_block", 8, 34, 2, [("? fails", "? succeeds")]),
    ("combos/closure_created_inside_let_chain_borrows_first_binding", 3, 36, 0, [("scope", "storage"), "row"]),
    ("assign_branch_struct_fields_1483", 9, 74, 0, [("c is true", "c is false")]),
    ("loop_body", 4, 21, 0, [("n &amp;gt;= 3", "n &amp;gt; 3")]),
])
