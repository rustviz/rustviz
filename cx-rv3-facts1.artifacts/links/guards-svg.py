from svg_replays import run

arms = "arm_join_boundaries_1966"
run([
    (arms, 12, 9, 0, [("Some arm", "None arm"), ("for binding", "for next"), "row", "role", "column", "hidden"]),
    (arms, 12, 19, 1, [("flag is true", "flag is false"), "lane", "row"]),
    (arms, 12, 15, 1, [("continues when flag is true", "continues when flag is false"), "lane", "role"]),
    ("branch_extended_temp_1397", 12, 22, 1, [("n &amp;gt; 0", "n &amp;lt; 0")]),
    ("combos/ast_fold_or_pat_guard_and_unwind_drop", 15, 10, 0, [("Sub arm", "Add arm"), "lane"]),
    ("combos/generic_at_bind_with_guard_copies_only_if_copy", 3, 16, 0, [("pair.0", "pair.1"), "lane"]),
    ("combos/guard_with_rest_pat_partial_move", 7, 4, 0, [("job.name", "job.priority"), "column"]),
    ("combos/guard_borrows_one_field_body_mutates_disjoint", 6, 7, 0, [("key", "val"), "row"]),
    ("combos/enum_ref_mut_forbidden_in_guard_allowed_in_body", 9, 9, 0, [("Text arm", "Empty arm")]),
    ("combos/continue_inside_guarded_match_arm_in_loop", 3, 35, 0, [("matching Some", "matching None")]),
    ("combos/nested_match_guard_before_range_inner", 3, 42, 1, [("boost is false", "boost is true"), "hidden"]),
])
