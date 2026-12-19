"""Hover inside a matched arm and change the tag, holder, dot and branch."""
from svg_replays import run

zero = ("0 arm", "1 arm")
some = ("Some arm", "None arm")
effect = (" ends", " starts")
other = ("borrow of ", "borrow of another ")
run([
    ("borrow_made_in_arm_match", 3, 22, 0, [zero, ("created for c", "created for m"), other, effect, "lane", "no-lane", "role", "column", "hidden", "row"]),
    ("repoint_match_arms_806", 3, 24, 0, [("1 arm", "2 arm"), effect, "lane", "row", "no-lane"]),
    ("repoint_match_arms_806", 3, 25, 0, [("2 arm", "0 arm"), other, "row", "column"]),
    ("dead_loan_call_write_1452", 4, 197, 0, [zero, ("created for ra", "created for t"), effect, "lane", "row"]),
    ("ref_end_on_other_path_1425", 4, 9, 0, [some, ("created for x2", "created for x3"), other, effect, "no-lane", "lane", "row", "column"]),
    ("rv3_issues/1865_match_arm_head", 3, 9, 0, [some, effect, "lane", "hidden"]),
    ("unused_arm_binding_move_1503", 3, 6, 0, [("None arm", "Some arm"), other, effect, "no-lane", "lane", "row", "role"]),
    ("ref_reassigned_other_ref_dead_1439", 6, 31, 0, [zero, ("created for r4", "created for x4"), other, "row", "no-lane"]),
    ("rv3_issues/1865_match_arm_assignment", 3, 30, 0, [zero, ("created for x", "created for z"), effect, "role", "column"]),
])
