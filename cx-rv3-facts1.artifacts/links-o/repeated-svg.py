"""Mutate actual pointer targets for repeated starts and call ends."""
from svg_replays import run

start = ("starts here", "stops here", "borrowed", "moved")
run([
    ("literal_holds_refs_1433", 3, 79, 0, [start, "row", "lane", "role", "column"]),
    ("two_refs_tuple", 4, 3, 1, [("immutable", "mutable"), "hidden", "lane", "role"]),
    ("field_lenders_1354", 13, 31, 1, [("s1", "other"), "column", "row", "hidden"]),
    ("nrfix2_operator_calls", 6, 96, 0, [start, "role", "lane", "column"]),
    ("one_line_nested_if_return_1534", 11, 28, 0, [("else branch", "then branch"), start, "row", "hidden"]),
    ("repoint_occurrences", 4, 38, 1, [start, "lane", "row", "role"]),
    ("repoint_review", 7, 34, 0, [("read", "write"), ("ends", "starts"), "column", "role", "hidden"]),
    ("repoint_review", 9, 73, 1, [("ends", "starts"), "row", "hidden", "lane"]),
    ("rc_inside", 14, 53, 0, [("clone", "other"), "hidden", "role", "row"]),
    ("combos/closure_captures_ref_to_extended_temporary", 3, 27, 1, [
        ("get_len", "get_x"), "column", "lane", "hidden"]),
])
