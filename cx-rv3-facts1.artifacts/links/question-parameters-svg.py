"""Two independent faults in ordering and placement.

Check the loop dot with its actual stroke. For question statements,
edit operands and exits, including consecutive operators on one row.
"""
from loop_lane_check import exhaustion
from svg_replays import run

exhaustion()
a = "box_zst_drop_1608"
b = "checked_only_join_1929"
c = "drop_exit_sites_1904"
d = "known_bugs/1736_try_call_arguments"
e = "p4_conditional_joins"
f = "p4_join_review"
run([
    (a, 9, 22, 0, [("input", "other"), ("? operator", "call"), "role"]),
    (a, 9, 23, 2, [("success value", "error value"), ("returns None", "returns Err"), "row"]),
    (b, 6, 29, 0, [("tail", "tall"), ("tests false", "tests true"), "no-lane"]),
    (b, 6, 30, 1, [("succeeds", "fails"), "column"]),
    (c, 14, 25, 1, [("first", "second"), "role"]),
    (c, 14, 26, 2, [("success value", "residual"), "hidden"]),
    (c, 14, 52, 1, [("second", "first"), ("two ? operations", "three ? operations"), "lane"]),
    (c, 14, 53, 3, [("the next fails", "the next succeeds"), "row"]),
    (d, 5, 103, 2, [("three ? operations", "two ? operations"), ("copy of c", "copy of a"), "hidden"]),
    (d, 5, 104, 1, [("operator", "operand"), "column"]),
    (d, 7, 49, 2, [("On each pass", "On every exit"), ("success value", "other value"), "role"]),
    (d, 7, 50, 3, [("where ? fails", "where ? succeeds"), "row"]),
    (e, 12, 19, 1, [("else branch", "other branch"), ("c is false", "c is true"), "no-lane"]),
    (e, 12, 20, 3, [("an error", "None", "Err", "None"), "hidden"]),
    (f, 15, 15, 1, [("copy of a", "copy of b"), ("c is true", "c is false"), "column"]),
    (f, 15, 34, 2, [("copy of b", "copy of a"), ("c is false", "c is true"), "role"]),
    (f, 16, 39, 3, [("two ? operations", "three ? operations"), "lane"]),
])
