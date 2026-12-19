"""Independently damage an incoming source or the common recipient."""
from svg_replays import run

run([
    ("assign_branch_value_1006", 3, 6, 0, [("value moved from f", "value moved from g"),
                                           ("You can’t use f", "You can use f", "Unusable", "Usable"),
                                           "row", "column", "lane", "role", "hidden"]),
    ("assign_branch_value_1006", 3, 11, 2, [("When c is true", "When c is false"),
                                            ("value moved from g", "value moved from f"), "hidden"]),
    ("assign_branch_value_1006", 4, 7, 0, [("other than 0", "other than 1"), "column"]),
    ("assign_branch_value_1006", 4, 10, 5, [("0 arm", "1 arm"), "row"]),
    ("one_line_arm_overlap_1264", 9, 50, 5, [("value moved from h", "value moved from f"), "lane"]),
    ("reassign_branch_value_1010", 7, 11, 2, [("restores y", "restores m", "back into y", "back into m"),
                                               ("value moved from y", "value moved from m"), "role"]),
    ("edition2024/assignment_review_p4", 11, 20, 2, [("choose is true", "choose is false"), "hidden"]),
    ("assign_branch_holder_1455", 3, 193, 0, [("result of vec!", "result of drop"),
                                               ("else branch", "then branch"), "column", "row"]),
    ("assign_branch_reborrow_holder_1482", 5, 73, 1, [("other than 0", "other than 1"),
                                                       ("0 arm", "1 arm"), "role", "hidden", "lane"]),
])
