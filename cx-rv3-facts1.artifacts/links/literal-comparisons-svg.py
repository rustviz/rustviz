"""Change the literal, path, function or comparison effect on the scrutinee."""
from svg_replays import run

a = "crfix2_strlit_arm"
b = "geometry_1907/rv3_1907_2711_11_line_through_fork"
c = "known_bugs/1578_match_scrutinee_ref_repointed"
d = "edition2024/progen_1906_1127_46_invalid_state"
e = "edition2024/rv3_1969_00283"
f = "combos/nested_match_inside_guard_expr"
run([
    (a, 4, 3, 0, [("eq", "ne"), "row", "role"]),
    (a, 4, 9, 0, [("immutably", "mutably", "Immutable", "Mutable"), "lane", "hidden"]),
    (a, 4, 11, 0, [("as_str", "get"), "role"]),
    ("crfix2_strlit_arm_ref", 3, 11, 0, [("reborrows", "moves"), "lane", "row"]),
    (b, 9, 3, 0, [("hi", "ab"), "hidden", "role"]),
    (b, 9, 11, 0, [("hi", "he"), "row", "lane"]),
    (b, 9, 17, 0, [("ab", "aa"), "role"]),
    (b, 9, 19, 0, [("ab", "hi"), "hidden"]),
    (c, 6, 40, 0, [("if reached", "always", "test against", "test for"), "role", "row"]),
    ("known_bugs/1686_match_unused_ref", 3, 10, 0, [("as_str", "get"), "row", "lane"]),
    (d, 6, 105, 0, [("matches Some", "matches None"), "row", "hidden"]),
    (d, 6, 127, 0, [("ab", "hi"), "lane", "role"]),
    (e, 15, 159, 0, [("flag is true", "flag is false"), "row", "role"]),
    (e, 15, 174, 0, [("ab", "hi"), "lane", "hidden"]),
    (f, 3, 44, 0, [("both tests", "other tests"), ("skip", "stop"), "row", "role"]),
])
