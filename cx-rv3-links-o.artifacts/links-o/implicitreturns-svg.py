"""Misstate the comparison, the selected branch or the activated writer."""
from svg_replays import run

ref = "known_bugs/1578_match_scrutinee_ref_repointed"
fmt = "fmt_macro_args_824"
eq = ("eq returns", "ne returns", "return from eq", "return from ne")
ret = ("when the call returns", "before the call", "on return", "before the call")
effect = (" ends", " starts")
other = ("borrow of ", "borrow of another ")
past = ("comparison is false", "comparison is true")
run([
    ("crfix2_strlit_arm", 4, 12, 0, [eq, effect, other, "role", "column", "lane", "row", "hidden"]),
    (ref, 3, 22, 0, [eq, effect, ("mutable", "immutable"), "row", "column"]),
    (ref, 4, 19, 0, [eq, ("created for r", "created for q"), effect, "lane", "row"]),
    (ref, 6, 43, 0, [eq, past, other, "row", "hidden"]),
    ("edition2024/progen_1906_1127_46_invalid_state", 6, 128, 0, [past, ("matching Some", "matching None"), effect, "row", "column", "lane"]),
    ("edition2024/rv3_1969_00283", 15, 175, 0, [past, ("flag is true", "flag is false"), eq, "lane", "no-lane", "column", "row"]),
    ("known_bugs/1686_match_unused_ref", 3, 20, 0, [eq, ("*b", "b"), "column", "role"]),
    ("derive_debug", 7, 69, 0, [ret, effect, ("*out", "out"), "column", "row", "lane", "hidden"]),
    (fmt, 4, 348, 0, [ret, effect, ("mutable", "immutable"), "column", "row"]),
    (fmt, 4, 407, 0, [ret, effect, ("created for r2", "created for q"), "column", "row", "lane", "role"]),
    (fmt, 4, 408, 0, [ret, effect, other, "column", "row"]),
])
