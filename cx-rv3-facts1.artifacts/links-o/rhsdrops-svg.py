"""Damage the right-side boundary, target or old-value statement in either style."""
from svg_replays import run

run([
    ("assign_block_reborrow_1486", 3, 52, 0, [("value in v", "value in w"), "hidden", "role", "column", "row"]),
    ("assign_branch_struct_fields_1483", 9, 182, 0, [("value in h", "value in v"), "row", "column", "lane"]),
    ("edition2024/assignment_replacements_p4", 12, 2, 0, [("value in value", "value in other"), "row", "hidden"]),
    ("edition2024/assignment_replacements_p4", 14, 74, 0, [("exit is false", "exit is true"), "hidden", "row", "role"]),
    ("rv3_1916_drop_holder_short_circuit_release", 9, 63, 0, [("value in h", "value in w"), "role", "hidden", "row"]),
    ("move_evaluation_review", 10, 52, 0, [("value in v", "value in z"), "row", "hidden", "column"]),
    ("loop_break_reassign_drop", 3, 58, 0, [("i ==", "i !="), "lane", "row", "role"]),
    ("reassign_branch_value_1010", 4, 29, 0, [("value in w", "value in h"), "column", "row", "role"]),
    ("destructuring_assign_block_1253", 3, 114, 0, [("value in x", "value in y"), "column", "role", "lane"]),
    ("destructuring_assign_branches_1253", 4, 29, 0, [("value in x", "value in z"), "hidden", "lane", "row"]),
    ("destructuring_assign_loop_1253", 4, 99, 0, [("value in y", "value in x"), "column", "row", "role"]),
])
