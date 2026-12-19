from svg_replays import run

branch = "conditional_literal_part_1256"
run([
    (branch, 11, 14, 0, [("c is true", "c is false"), ("into a temporary", "into a field"),
                         "hidden", "role", "row", "column", "lane"]),
    (branch, 11, 14, 2, [("value moved from e", "value moved from d"), ("first field", "second field"),
                         "hidden", "role", "row", "column", "lane"]),
    (branch, 14, 17, 5, [("0 arm", "1 arm")]),
    ("labeled_block_pattern_1226", 6, 18, 0, ["lane", "row"]),
    ("labeled_block_pattern_1226", 6, 18, 5, [("L19", "L18"), ("c is false", "c is true")]),
    ("loop_break_several_tuple", 3, 21, 2, [("L10", "L11")]),
    ("let_tuple_wild_branch_1011", 3, 27, 6, [("first field", "second field"), "hidden"]),
    ("rv3_mf2_staging_occurrences", 14, 27, 2, [("value moved from k", "value moved from h")]),
    ("one_line_arm_rows_1187", 3, 12, 7, [("second field", "first field"), "hidden"]),
    ("rv3_mf2_staging_occurrences", 14, 18, 6, [("value moved from g", "value moved from f")]),
])
